// SPDX-License-Identifier: GPL-3.0-or-later
//! A fake sysfs tree with the files and values read from an Acer Predator
//! PHN16-72 running kestrel_wmi. Used by tests only.

use std::fs;
use std::path::Path;

use tempfile::TempDir;

use crate::Hw;

pub struct FakeSysfs {
    dir: TempDir,
}

const FILES: &[(&str, &str)] = &[
    ("sys/class/dmi/id/sys_vendor", "Acer"),
    ("sys/class/dmi/id/product_name", "Predator PHN16-72"),
    ("sys/firmware/acpi/platform_profile", "balanced"),
    (
        "sys/firmware/acpi/platform_profile_choices",
        "low-power quiet balanced balanced-performance performance",
    ),
    ("sys/class/hwmon/hwmon0/name", "acpitz"),
    ("sys/class/hwmon/hwmon4/name", "acer"),
    ("sys/class/hwmon/hwmon4/fan1_input", "3000"),
    ("sys/class/hwmon/hwmon4/fan2_input", "2608"),
    ("sys/class/hwmon/hwmon4/pwm1", "128"),
    ("sys/class/hwmon/hwmon4/pwm1_enable", "2"),
    ("sys/class/hwmon/hwmon4/pwm2", "128"),
    ("sys/class/hwmon/hwmon4/pwm2_enable", "2"),
    ("sys/class/power_supply/ACAD/type", "Mains"),
    ("sys/class/power_supply/ACAD/online", "1"),
    ("sys/class/power_supply/BAT1/type", "Battery"),
    ("sys/class/power_supply/BAT1/capacity", "100"),
    ("sys/class/power_supply/BAT1/status", "Full"),
    ("sys/class/power_supply/BAT1/charge_control_end_threshold", "100"),
    ("sys/devices/system/cpu/cpu0/cpufreq/scaling_driver", "intel_pstate"),
    ("sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference", "balance_performance"),
    (
        "sys/devices/system/cpu/cpu0/cpufreq/energy_performance_available_preferences",
        "default performance balance_performance balance_power power",
    ),
    ("sys/devices/system/cpu/cpu1/cpufreq/energy_performance_preference", "balance_performance"),
    (
        "sys/devices/system/cpu/cpu1/cpufreq/energy_performance_available_preferences",
        "default performance balance_performance balance_power power",
    ),
    ("sys/devices/system/cpu/cpufreq/policy0/scaling_driver", "intel_pstate"),
    (
        "sys/devices/platform/kestrel-wmi/kbd_effect",
        "[static] breathing neon wave shifting zoom meteor twinkling",
    ),
    ("sys/devices/platform/kestrel-wmi/kbd_speed", "5"),
    ("sys/devices/platform/kestrel-wmi/kbd_direction", "[right] left up down"),
    ("sys/devices/platform/kestrel-wmi/kbd_effect_color", "255 255 255"),
    ("sys/devices/platform/kestrel-wmi/kbd_timeout", "0"),
    ("sys/devices/platform/kestrel-wmi/logo_effect", "[static] breathing neon"),
    ("sys/devices/platform/kestrel-wmi/logo_speed", "1"),
    ("sys/devices/platform/kestrel-wmi/usb_charging", "30"),
    ("sys/devices/platform/kestrel-wmi/battery_calibration", "0"),
    ("sys/class/leds/kestrel::kbd_backlight/brightness", "100"),
    ("sys/class/leds/kestrel::kbd_zone1/multi_intensity", "0 0 0"),
    ("sys/class/leds/kestrel::kbd_zone1/brightness", "255"),
    ("sys/class/leds/kestrel::kbd_zone2/multi_intensity", "0 0 0"),
    ("sys/class/leds/kestrel::kbd_zone2/brightness", "255"),
    ("sys/class/leds/kestrel::kbd_zone3/multi_intensity", "0 0 0"),
    ("sys/class/leds/kestrel::kbd_zone3/brightness", "255"),
    ("sys/class/leds/kestrel::kbd_zone4/multi_intensity", "0 0 0"),
    ("sys/class/leds/kestrel::kbd_zone4/brightness", "255"),
    ("sys/class/leds/kestrel::logo/multi_intensity", "255 0 0"),
    ("sys/class/leds/kestrel::logo/brightness", "100"),
];

impl FakeSysfs {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().expect("create temp dir");
        for (rel, value) in FILES {
            let path = dir.path().join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, format!("{value}\n")).unwrap();
        }
        Self { dir }
    }

    /// The same tree without the kestrel_wmi driver loaded.
    pub fn without_driver() -> Self {
        let f = Self::new();
        fs::remove_dir_all(f.root().join("sys/devices/platform/kestrel-wmi")).unwrap();
        for led in f.hw().list("sys/class/leds") {
            fs::remove_dir_all(f.root().join("sys/class/leds").join(led)).unwrap();
        }
        fs::remove_file(f.root().join("sys/class/power_supply/BAT1/charge_control_end_threshold")).unwrap();
        f
    }

    pub fn root(&self) -> &Path {
        self.dir.path()
    }

    pub fn hw(&self) -> Hw {
        Hw::new(self.dir.path())
    }

    /// Current contents of a file in the tree, trimmed.
    pub fn get(&self, rel: &str) -> String {
        self.hw().read(rel).unwrap()
    }

    pub fn set(&self, rel: &str, value: &str) {
        self.hw().write(rel, value).unwrap()
    }
}

impl Default for FakeSysfs {
    fn default() -> Self {
        Self::new()
    }
}
