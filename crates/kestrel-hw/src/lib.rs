// SPDX-License-Identifier: GPL-3.0-or-later
//! Where Kestrel's sysfs files live, and plain reads and writes of them.
//!
//! Every path is relative to a root directory, so tests can point the same
//! code at a fake tree instead of `/`.

mod access;
use access::Access;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[cfg(any(test, feature = "fake"))]
pub mod fake;

pub const PLATFORM_PROFILE: &str = "sys/firmware/acpi/platform_profile";
pub const PLATFORM_PROFILE_CHOICES: &str = "sys/firmware/acpi/platform_profile_choices";
pub const KESTREL_DEV: &str = "sys/devices/platform/kestrel-wmi";
pub const LEDS: &str = "sys/class/leds";
const HWMON: &str = "sys/class/hwmon";
const POWER_SUPPLY: &str = "sys/class/power_supply";
const CPUS: &str = "sys/devices/system/cpu";

#[derive(Clone, Debug)]
pub struct Hw {
    root: PathBuf,
    access: Access,
}

impl Hw {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self { access: Access::detect(&root), root }
    }

    /// The real machine.
    pub fn system() -> Self {
        Self::new("/")
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel.trim_start_matches('/'))
    }

    pub fn exists(&self, rel: &str) -> bool {
        self.path(rel).exists()
    }

    /// File contents without surrounding whitespace.
    pub fn read(&self, rel: &str) -> io::Result<String> {
        Ok(fs::read_to_string(self.path(rel))?.trim().to_string())
    }

    /// Writes the whole value in one `write()`, as sysfs requires.
    pub fn write(&self, rel: &str, value: &str) -> io::Result<()> {
        fs::write(self.path(rel), value)
    }

    /// Sorted entry names of a directory; empty if it does not exist.
    pub fn list(&self, rel: &str) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.path(rel))
            .map(|it| {
                it.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    /// The hwmon directory whose `name` file equals `name`.
    pub fn hwmon(&self, name: &str) -> Option<String> {
        self.list(HWMON)
            .into_iter()
            .map(|d| format!("{HWMON}/{d}"))
            .find(|d| self.read(&format!("{d}/name")).is_ok_and(|n| n == name))
    }

    /// The first power supply of the given type ("Mains", "Battery").
    fn supply(&self, kind: &str) -> Option<String> {
        self.list(POWER_SUPPLY)
            .into_iter()
            .map(|d| format!("{POWER_SUPPLY}/{d}"))
            .find(|d| self.read(&format!("{d}/type")).is_ok_and(|t| t == kind))
    }

    /// The battery directory, if any.
    pub fn battery(&self) -> Option<String> {
        self.supply("Battery")
    }

    /// Whether the charger is connected; `None` if there is no mains supply.
    pub fn on_ac(&self) -> Option<bool> {
        let mains = self.supply("Mains")?;
        self.read(&format!("{mains}/online")).ok().map(|v| v == "1")
    }

    /// `energy_performance_preference` files of all CPUs that have one.
    pub fn epp_files(&self) -> Vec<String> {
        self.list(CPUS)
            .into_iter()
            .filter(|d| d.starts_with("cpu") && d[3..].chars().all(|c| c.is_ascii_digit()) && d.len() > 3)
            .map(|d| format!("{CPUS}/{d}/cpufreq/energy_performance_preference"))
            .filter(|f| self.exists(f))
            .collect()
    }

    /// The CPU frequency driver name, e.g. `intel_pstate`.
    pub fn cpu_driver(&self) -> Option<String> {
        self.read(&format!("{CPUS}/cpu0/cpufreq/scaling_driver")).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::FakeSysfs;

    #[test]
    fn finds_acer_hwmon() {
        let f = FakeSysfs::new();
        assert_eq!(f.hw().hwmon("acer").as_deref(), Some("sys/class/hwmon/hwmon4"));
        assert_eq!(f.hw().hwmon("nope"), None);
    }

    #[test]
    fn finds_battery_and_ac() {
        let f = FakeSysfs::new();
        let hw = f.hw();
        assert_eq!(hw.battery().as_deref(), Some("sys/class/power_supply/BAT1"));
        assert_eq!(hw.on_ac(), Some(true));
        hw.write("sys/class/power_supply/ACAD/online", "0").unwrap();
        assert_eq!(hw.on_ac(), Some(false));
    }

    #[test]
    fn lists_epp_files_for_numbered_cpus_only() {
        let f = FakeSysfs::new();
        let files = f.hw().epp_files();
        assert_eq!(files.len(), 2);
        assert!(files[0].ends_with("cpu0/cpufreq/energy_performance_preference"));
        assert_eq!(f.hw().cpu_driver().as_deref(), Some("intel_pstate"));
    }

    #[test]
    fn read_trims_and_write_replaces() {
        let f = FakeSysfs::new();
        let hw = f.hw();
        assert_eq!(hw.read(PLATFORM_PROFILE).unwrap(), "balanced");
        hw.write(PLATFORM_PROFILE, "quiet").unwrap();
        assert_eq!(hw.read(PLATFORM_PROFILE).unwrap(), "quiet");
        assert!(hw.read("sys/missing").is_err());
    }
}
