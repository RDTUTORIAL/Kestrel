// SPDX-License-Identifier: GPL-3.0-or-later
//! DMI evidence sets the ceiling. Local approval and live interfaces can only narrow it.
use super::{Hw, KESTREL_DEV, PLATFORM_PROFILE, PLATFORM_PROFILE_CHOICES};
use std::{fs, path::Path};

const REGISTRY: &str = include_str!("../../../driver/models.h");
const APPROVAL: &str = "etc/kestrel/hardware-access";

#[derive(Clone, Debug, Default)]
pub(super) enum Access {
    Full,
    Limited {
        code: &'static str,
        rgb: bool,
        mode: bool,
    },
    #[default]
    Denied,
}

fn eligible_kernel(release: &str) -> bool {
    let mut numbers = release.split(['.', '-']).take(2).map(str::parse::<u32>);
    matches!((numbers.next(), numbers.next()), (Some(Ok(major)), Some(Ok(minor))) if (major, minor) >= (6,14))
}

impl Access {
    pub(super) fn detect(root: &Path) -> Self {
        let read = |p: &str| fs::read_to_string(root.join(p)).unwrap_or_default();
        let vendor = read("sys/class/dmi/id/sys_vendor");
        let product = read("sys/class/dmi/id/product_name");
        for line in REGISTRY.lines() {
            let Some(row) = line.strip_prefix("KESTREL_MODEL(").and_then(|s| s.strip_suffix(')')) else {
                continue;
            };
            let mut parts = row.split(", ");
            let Some((maker, name)) = parts.next().zip(parts.next()) else { continue };
            let model = name.trim_matches('"');
            if maker.trim_matches('"') != vendor.trim_end_matches('\n')
                || model != product.trim_end_matches('\n')
            {
                continue;
            }
            let group = parts.next().unwrap_or_default();
            if group == "FULL" {
                return Self::Full;
            }
            let code = model.split_whitespace().last().unwrap_or_default();
            let approved = read(APPROVAL);
            let Some(scope) = approved.trim_end().strip_prefix(code).and_then(|v| v.strip_prefix(' ')) else {
                return Self::Denied;
            };
            let rgb = matches!(scope, "rgb" | "rgb+mode") && matches!(group, "BOTH" | "RGB");
            let mode = matches!(scope, "mode" | "rgb+mode")
                && (matches!(group, "BOTH" | "MODE")
                    || group == "MODE614" && eligible_kernel(read("proc/sys/kernel/osrelease").trim()));
            return if rgb || mode { Self::Limited { code, rgb, mode } } else { Self::Denied };
        }
        Self::Denied
    }
}

impl Hw {
    pub fn full_access(&self) -> bool {
        matches!(self.access, Access::Full)
    }

    pub fn approved(&self) -> bool {
        !matches!(self.access, Access::Denied)
    }

    pub fn allows_rgb(&self) -> bool {
        let Access::Limited { code, rgb: true, .. } = self.access else { return self.full_access() };
        self.read(APPROVAL)
            .is_ok_and(|s| matches!(s.split_once(' '),Some((id,"rgb"|"rgb+mode")) if id == code))
            && self.read("sys/module/kestrel_wmi/parameters/legacy_rgb").is_ok_and(|id| id == code)
            && self.read(&format!("{KESTREL_DEV}/kbd_effect")).is_ok_and(|s| !s.is_empty())
    }

    pub fn allows_mode(&self) -> bool {
        let Access::Limited { code, mode: true, .. } = self.access else { return self.full_access() };
        let base = "sys/class/platform-profile";
        let providers = self.list(base);
        let [provider] = providers.as_slice() else { return false };
        self.read(APPROVAL)
            .is_ok_and(|s| matches!(s.split_once(' '),Some((id,"mode"|"rgb+mode")) if id == code))
            && self.read(&format!("{base}/{provider}/name")).is_ok_and(|s| s == "acer-wmi")
            && self.read(PLATFORM_PROFILE).is_ok_and(|v| !v.is_empty())
            && self.read(PLATFORM_PROFILE_CHOICES).is_ok_and(|v| {
                ["balanced", "performance"].iter().all(|key| v.split_whitespace().any(|k| k == *key))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::FakeSysfs;
    #[test]
    fn model_evidence_limits_even_overbroad_approval() {
        let f = FakeSysfs::new();
        for (name, scope, expected) in [
            ("Nitro AN515-58", "AN515-58 rgb+mode", (true, false)),
            ("Predator PH315-55", "PH315-55 rgb+mode", (false, true)),
            ("Predator PH315-52", "PH315-52 mode", (false, true)),
            ("Predator PH315-52", "PH315-53 rgb+mode", (false, false)),
            ("Predator PH317-54", "PH317-54 rgb+mode", (false, false)),
            ("Predator PH315-520", "PH315-520 rgb+mode", (false, false)),
        ] {
            for (path, value) in [
                ("sys/class/dmi/id/product_name", name),
                (APPROVAL, scope),
                ("sys/class/platform-profile/platform-profile-0/name", "acer-wmi"),
                ("proc/sys/kernel/osrelease", "6.14.0"),
                ("sys/module/kestrel_wmi/parameters/legacy_rgb", name.split_whitespace().last().unwrap()),
            ] {
                let path = f.root().join(path);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, value).unwrap();
            }
            let hw = f.hw();
            assert!(!hw.full_access());
            assert_eq!((hw.allows_rgb(), hw.allows_mode()), expected, "{name}");
        }
        assert!(!eligible_kernel("6.13.11"));
        assert!(eligible_kernel("7.0.0"));
    }
}
