// SPDX-License-Identifier: GPL-3.0-or-later
//! Which sysfs file each key lives in, and how its value is written there.

use kestrel_hw::{Hw, KESTREL_DEV, LEDS, PLATFORM_PROFILE, PLATFORM_PROFILE_CHOICES};

use crate::keys::{KEYS, Scope};
use crate::value::{Mode, Rgb, Settings, Value};

#[derive(Debug, PartialEq, Eq)]
pub enum WriteError {
    /// The hardware or driver behind this key is not present.
    Unsupported,
    Io(String),
}

enum Target {
    Mode,
    /// hwmon `pwmN`
    Fan(u8),
    /// kestrel-wmi attribute holding a number
    Number(&'static str),
    /// kestrel-wmi attribute listing choices with the active one in brackets
    Choice(&'static str),
    /// kestrel-wmi attribute holding `r g b`
    Color(&'static str),
    LedBrightness(&'static str),
    LedColor(&'static str),
    ChargeLimit,
}

fn target(key: &str) -> Option<Target> {
    Some(match key {
        "mode" => Target::Mode,
        "fan.cpu" => Target::Fan(1),
        "fan.gpu" => Target::Fan(2),
        "kbd.brightness" => Target::LedBrightness("kestrel::kbd_backlight"),
        "kbd.effect" => Target::Choice("kbd_effect"),
        "kbd.speed" => Target::Number("kbd_speed"),
        "kbd.direction" => Target::Choice("kbd_direction"),
        "kbd.color" => Target::Color("kbd_effect_color"),
        "kbd.zone1" => Target::LedColor("kestrel::kbd_zone1"),
        "kbd.zone2" => Target::LedColor("kestrel::kbd_zone2"),
        "kbd.zone3" => Target::LedColor("kestrel::kbd_zone3"),
        "kbd.zone4" => Target::LedColor("kestrel::kbd_zone4"),
        "kbd.timeout" => Target::Number("kbd_timeout"),
        "logo.color" => Target::LedColor("kestrel::logo"),
        "logo.brightness" => Target::LedBrightness("kestrel::logo"),
        "logo.effect" => Target::Choice("logo_effect"),
        "logo.speed" => Target::Number("logo_speed"),
        "battery.charge_limit" => Target::ChargeLimit,
        "battery.usb_floor" => Target::Number("usb_charging"),
        _ => return None,
    })
}

fn dev(attr: &str) -> String {
    format!("{KESTREL_DEV}/{attr}")
}

fn led(name: &str, file: &str) -> String {
    format!("{LEDS}/{name}/{file}")
}

fn fan_paths(hw: &Hw, n: u8) -> Option<(String, String)> {
    let dir = hw.hwmon("acer")?;
    let pwm = format!("{dir}/pwm{n}");
    hw.exists(&pwm).then(|| (pwm.clone(), format!("{pwm}_enable")))
}

fn charge_limit_path(hw: &Hw) -> Option<String> {
    let f = format!("{}/charge_control_end_threshold", hw.battery()?);
    hw.exists(&f).then_some(f)
}

/// The value inside `[...]`, or the whole string if there are no brackets.
fn active_choice(s: &str) -> &str {
    match (s.find('['), s.find(']')) {
        (Some(a), Some(b)) if a < b => &s[a + 1..b],
        _ => s.trim(),
    }
}

/// The file a key is read from, if the hardware has it.
fn file(hw: &Hw, t: &Target) -> Option<String> {
    if !hw.full_access() {
        let allowed = match t {
            Target::Mode => hw.allows_mode(),
            Target::LedBrightness(l) | Target::LedColor(l) if l.starts_with("kestrel::kbd_") => {
                hw.allows_rgb()
            }
            Target::Number("kbd_speed")
            | Target::Choice("kbd_effect" | "kbd_direction")
            | Target::Color("kbd_effect_color") => hw.allows_rgb(),
            _ => false,
        };
        if !allowed {
            return None;
        }
    }
    let f = match t {
        Target::Mode => PLATFORM_PROFILE.to_string(),
        Target::Fan(n) => return fan_paths(hw, *n).map(|(pwm, _)| pwm),
        Target::Number(a) | Target::Choice(a) | Target::Color(a) => dev(a),
        Target::LedBrightness(l) => led(l, "brightness"),
        Target::LedColor(l) => led(l, "multi_intensity"),
        Target::ChargeLimit => return charge_limit_path(hw),
    };
    hw.exists(&f).then_some(f)
}

pub fn supported(hw: &Hw, key: &str) -> bool {
    target(key).is_some_and(|t| file(hw, &t).is_some())
}

/// Keys this machine supports, in apply order.
pub fn capabilities(hw: &Hw) -> Vec<&'static str> {
    KEYS.iter().map(|k| k.name).filter(|k| supported(hw, k)).collect()
}

/// Current value of a key; `None` if unsupported or unreadable.
pub fn read(hw: &Hw, key: &str) -> Option<Value> {
    let t = target(key)?;
    let f = file(hw, &t)?;
    let raw = hw.read(&f).ok()?;
    match t {
        Target::Mode => Mode::from_platform(&raw).map(|m| Value::str(m.name())),
        Target::Fan(n) => {
            let (_, enable) = fan_paths(hw, n)?;
            // pwmN_enable reads -ENXIO until first written; that is firmware auto.
            match hw.read(&enable).ok().as_deref() {
                Some("1") => {
                    let pwm: i64 = raw.parse().ok()?;
                    Some(if pwm >= 255 { Value::str("max") } else { Value::Int((pwm * 100 + 127) / 255) })
                }
                Some("0") => Some(Value::str("max")),
                _ => Some(Value::str("auto")),
            }
        }
        Target::Number(_) | Target::LedBrightness(_) | Target::ChargeLimit => {
            Some(raw.parse::<i64>().map(Value::Int).unwrap_or(Value::Str(raw)))
        }
        Target::Choice(_) => Some(Value::str(active_choice(&raw))),
        Target::Color(_) | Target::LedColor(_) => Rgb::parse_sysfs(&raw).map(|c| Value::str(c.to_hex())),
    }
}

fn io(e: std::io::Error) -> WriteError {
    WriteError::Io(e.to_string())
}

/// Writes a value that has already passed `keys::validate`.
pub fn write(hw: &Hw, key: &str, value: &Value) -> Result<(), WriteError> {
    let t = target(key).ok_or(WriteError::Unsupported)?;
    let f = file(hw, &t).ok_or(WriteError::Unsupported)?;
    let text = value.to_string();
    match t {
        Target::Mode => {
            let mode = value.as_str().and_then(Mode::from_name).ok_or(WriteError::Unsupported)?;
            if !hw.full_access() && !matches!(mode, Mode::Balanced | Mode::Turbo) {
                return Err(WriteError::Unsupported);
            }
            let choices = hw.read(PLATFORM_PROFILE_CHOICES).unwrap_or_default();
            if !choices.split_whitespace().any(|c| c == mode.platform()) {
                return Err(WriteError::Unsupported);
            }
            hw.write(&f, mode.platform()).map_err(io)
        }
        Target::Fan(n) => {
            let (pwm, enable) = fan_paths(hw, n).ok_or(WriteError::Unsupported)?;
            match value {
                Value::Str(s) if s == "auto" => hw.write(&enable, "2").map_err(io),
                Value::Str(s) if s == "max" => {
                    hw.write(&enable, "1").map_err(io)?;
                    hw.write(&pwm, "255").map_err(io)
                }
                Value::Int(p) => {
                    hw.write(&enable, "1").map_err(io)?;
                    hw.write(&pwm, &((p * 255 + 50) / 100).to_string()).map_err(io)
                }
                Value::Str(_) => Err(WriteError::Unsupported),
            }
        }
        Target::Color(_) | Target::LedColor(_) => {
            let c = value.as_str().and_then(Rgb::parse_hex).ok_or(WriteError::Unsupported)?;
            hw.write(&f, &c.to_sysfs()).map_err(io)
        }
        _ => hw.write(&f, &text).map_err(io),
    }
}

/// Writes the CPU energy preference that goes with a mode. Returns `None`
/// if the CPU has no such control.
pub fn write_epp(hw: &Hw, mode: Mode) -> Option<Result<(), WriteError>> {
    if !hw.full_access() {
        return None;
    }
    let files = hw.epp_files();
    if files.is_empty() {
        return None;
    }
    for f in files {
        let avail = f.replace("energy_performance_preference", "energy_performance_available_preferences");
        let ok = hw.read(&avail).is_ok_and(|a| a.split_whitespace().any(|p| p == mode.epp()));
        if !ok {
            return Some(Err(WriteError::Unsupported));
        }
        if let Err(e) = hw.write(&f, mode.epp()) {
            return Some(Err(io(e)));
        }
    }
    Some(Ok(()))
}

pub fn calibrate(hw: &Hw, start: bool) -> Result<(), WriteError> {
    let f = dev("battery_calibration");
    if !hw.full_access() || !hw.exists(&f) {
        return Err(WriteError::Unsupported);
    }
    hw.write(&f, if start { "1" } else { "0" }).map_err(io)
}

/// Fan speeds in RPM, keyed `fan.cpu.rpm` / `fan.gpu.rpm`.
pub fn fan_rpms(hw: &Hw) -> Settings {
    let mut out = Settings::new();
    if !hw.full_access() {
        return out;
    }
    if let Some(dir) = hw.hwmon("acer") {
        for (n, name) in [(1, "fan.cpu.rpm"), (2, "fan.gpu.rpm")] {
            if let Some(rpm) = hw.read(&format!("{dir}/fan{n}_input")).ok().and_then(|v| v.parse().ok()) {
                out.insert(name.into(), Value::Int(rpm));
            }
        }
    }
    out
}

/// The current hardware state as a profile: every supported profile key
/// except the keyboard zones, whose colours the firmware cannot report.
pub fn capture(hw: &Hw) -> Settings {
    KEYS.iter()
        .filter(|k| k.scope == Scope::Profile && !k.name.starts_with("kbd.zone"))
        .filter_map(|k| read(hw, k.name).map(|v| (k.name.to_string(), v)))
        .filter(|(key, value)| {
            hw.full_access() || key != "mode" || matches!(value.as_str(), Some("balanced" | "turbo"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kestrel_hw::fake::FakeSysfs;

    #[test]
    fn reads_reference_machine() {
        let f = FakeSysfs::new();
        let hw = f.hw();
        assert_eq!(read(&hw, "mode"), Some(Value::str("balanced")));
        assert_eq!(read(&hw, "fan.cpu"), Some(Value::str("auto")));
        assert_eq!(read(&hw, "kbd.effect"), Some(Value::str("static")));
        assert_eq!(read(&hw, "kbd.direction"), Some(Value::str("right")));
        assert_eq!(read(&hw, "kbd.color"), Some(Value::str("#ffffff")));
        assert_eq!(read(&hw, "logo.color"), Some(Value::str("#ff0000")));
        assert_eq!(read(&hw, "kbd.brightness"), Some(Value::Int(100)));
        assert_eq!(read(&hw, "battery.charge_limit"), Some(Value::Int(100)));
        assert_eq!(read(&hw, "battery.usb_floor"), Some(Value::Int(30)));
        assert_eq!(read(&hw, "nope"), None);
    }

    #[test]
    fn writes_mode_and_fans() {
        let f = FakeSysfs::new();
        let hw = f.hw();
        write(&hw, "mode", &Value::str("performance")).unwrap();
        assert_eq!(f.get(PLATFORM_PROFILE), "balanced-performance");

        write(&hw, "fan.cpu", &Value::Int(50)).unwrap();
        assert_eq!(f.get("sys/class/hwmon/hwmon4/pwm1_enable"), "1");
        assert_eq!(f.get("sys/class/hwmon/hwmon4/pwm1"), "128");
        assert_eq!(read(&hw, "fan.cpu"), Some(Value::Int(50)));

        write(&hw, "fan.gpu", &Value::str("max")).unwrap();
        assert_eq!(f.get("sys/class/hwmon/hwmon4/pwm2"), "255");
        assert_eq!(read(&hw, "fan.gpu"), Some(Value::str("max")));

        write(&hw, "fan.gpu", &Value::str("auto")).unwrap();
        assert_eq!(f.get("sys/class/hwmon/hwmon4/pwm2_enable"), "2");
    }

    #[test]
    fn mode_not_in_choices_is_unsupported() {
        let f = FakeSysfs::new();
        f.set(PLATFORM_PROFILE_CHOICES, "quiet balanced performance");
        assert_eq!(write(&f.hw(), "mode", &Value::str("eco")), Err(WriteError::Unsupported));
    }

    #[test]
    fn writes_colours_and_choices() {
        let f = FakeSysfs::new();
        let hw = f.hw();
        write(&hw, "kbd.zone2", &Value::str("#00ff80")).unwrap();
        assert_eq!(f.get("sys/class/leds/kestrel::kbd_zone2/multi_intensity"), "0 255 128");
        write(&hw, "kbd.effect", &Value::str("wave")).unwrap();
        assert_eq!(read(&hw, "kbd.effect"), Some(Value::str("wave")));
        write(&hw, "battery.charge_limit", &Value::Int(80)).unwrap();
        assert_eq!(f.get("sys/class/power_supply/BAT1/charge_control_end_threshold"), "80");
    }

    #[test]
    fn epp_follows_mode() {
        let f = FakeSysfs::new();
        assert_eq!(write_epp(&f.hw(), Mode::Turbo), Some(Ok(())));
        assert_eq!(f.get("sys/devices/system/cpu/cpu1/cpufreq/energy_performance_preference"), "performance");
    }

    #[test]
    fn missing_driver_means_unsupported() {
        let f = FakeSysfs::without_driver();
        let hw = f.hw();
        assert!(!supported(&hw, "kbd.zone1"));
        assert_eq!(write(&hw, "logo.brightness", &Value::Int(0)), Err(WriteError::Unsupported));
        assert_eq!(capabilities(&hw), vec!["mode", "fan.cpu", "fan.gpu"]);
        assert_eq!(calibrate(&hw, true), Err(WriteError::Unsupported));
    }

    #[test]
    fn capture_skips_zones_and_globals() {
        let f = FakeSysfs::new();
        let s = capture(&f.hw());
        assert!(s.contains_key("mode"));
        assert!(s.contains_key("logo.color"));
        assert!(!s.contains_key("kbd.zone1"));
        assert!(!s.contains_key("battery.charge_limit"));
    }

    #[test]
    fn reports_fan_rpm() {
        let f = FakeSysfs::new();
        let r = fan_rpms(&f.hw());
        assert_eq!(r.get("fan.cpu.rpm"), Some(&Value::Int(3000)));
    }
}
