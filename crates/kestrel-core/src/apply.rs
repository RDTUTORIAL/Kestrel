// SPDX-License-Identifier: GPL-3.0-or-later
//! Applying a set of settings to the hardware, key by key.

use std::collections::BTreeMap;

use kestrel_hw::Hw;

use crate::hwmap::{self, WriteError};
use crate::keys::KEYS;
use crate::value::{Mode, Settings};

/// Key to outcome: `ok`, `unsupported` or `failed: <reason>`.
pub type Report = BTreeMap<String, String>;

pub fn outcome(r: &Result<(), WriteError>) -> String {
    match r {
        Ok(()) => "ok".into(),
        Err(WriteError::Unsupported) => "unsupported".into(),
        Err(WriteError::Io(e)) => format!("failed: {e}"),
    }
}

/// Writes validated settings in the fixed key order. Every key is attempted;
/// one failure does not stop the rest. A successful mode write also sets the
/// CPU energy preference, reported as `cpu.epp`.
pub fn apply(hw: &Hw, settings: &Settings) -> Report {
    let mut report = Report::new();
    for def in KEYS {
        let Some(value) = settings.get(def.name) else { continue };
        let result = hwmap::write(hw, def.name, value);
        let ok = result.is_ok();
        report.insert(def.name.to_string(), outcome(&result));
        if def.name == "mode" && ok {
            if let Some(mode) = value.as_str().and_then(Mode::from_name) {
                if let Some(r) = hwmap::write_epp(hw, mode) {
                    report.insert("cpu.epp".into(), outcome(&r));
                }
            }
        }
    }
    report
}

/// True if every entry of the report is `ok`.
pub fn all_ok(report: &Report) -> bool {
    report.values().all(|v| v == "ok")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::Value;
    use kestrel_hw::fake::FakeSysfs;

    fn settings(pairs: &[(&str, Value)]) -> Settings {
        pairs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
    }

    #[test]
    fn applies_every_key_and_reports() {
        let f = FakeSysfs::new();
        let r = apply(
            &f.hw(),
            &settings(&[
                ("mode", Value::str("turbo")),
                ("fan.cpu", Value::str("max")),
                ("kbd.zone1", Value::str("#ff0000")),
                ("logo.brightness", Value::Int(0)),
            ]),
        );
        assert_eq!(r.get("mode").map(String::as_str), Some("ok"));
        assert_eq!(r.get("cpu.epp").map(String::as_str), Some("ok"));
        assert!(all_ok(&r));
        assert_eq!(f.get("sys/firmware/acpi/platform_profile"), "performance");
        assert_eq!(f.get("sys/class/leds/kestrel::logo/brightness"), "0");
    }

    #[test]
    fn partial_failure_keeps_going() {
        let f = FakeSysfs::without_driver();
        let r =
            apply(&f.hw(), &settings(&[("kbd.zone1", Value::str("#ff0000")), ("mode", Value::str("quiet"))]));
        assert_eq!(r.get("kbd.zone1").map(String::as_str), Some("unsupported"));
        assert_eq!(r.get("mode").map(String::as_str), Some("ok"));
        assert!(!all_ok(&r));
        assert_eq!(f.get("sys/firmware/acpi/platform_profile"), "quiet");
    }

    #[test]
    fn write_errors_are_reported() {
        let f = FakeSysfs::new();
        // A directory where a file is expected makes the write fail.
        let p = f.root().join("sys/devices/platform/kestrel-wmi/kbd_speed");
        std::fs::remove_file(&p).unwrap();
        std::fs::create_dir(&p).unwrap();
        let r = apply(&f.hw(), &settings(&[("kbd.speed", Value::Int(3))]));
        assert!(r["kbd.speed"].starts_with("failed: "), "{r:?}");
    }
}
