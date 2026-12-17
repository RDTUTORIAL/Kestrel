// SPDX-License-Identifier: GPL-3.0-or-later
//! The setting keys, their allowed values and validation.

use crate::value::{Mode, Rgb, Settings, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Stored in profiles.
    Profile,
    /// Machine-wide, stored in the `[battery]` table.
    Global,
}

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Mode,
    /// `auto`, `max` or a percentage.
    Fan,
    Range(i64, i64),
    OneOf(&'static [i64]),
    Choice(&'static [&'static str]),
    Color,
}

#[derive(Debug)]
pub struct KeyDef {
    pub name: &'static str,
    pub kind: Kind,
    pub scope: Scope,
}

pub const FAN_KEYS: [&str; 2] = ["fan.cpu", "fan.gpu"];
pub const KBD_EFFECTS: &[&str] =
    &["static", "breathing", "neon", "wave", "shifting", "zoom", "meteor", "twinkling"];
pub const DIRECTIONS: &[&str] = &["right", "left", "up", "down"];
pub const LOGO_EFFECTS: &[&str] = &["static", "breathing", "neon"];

const fn key(name: &'static str, kind: Kind, scope: Scope) -> KeyDef {
    KeyDef { name, kind, scope }
}

/// Every key, in the order a profile is applied.
pub const KEYS: &[KeyDef] = &[
    key("mode", Kind::Mode, Scope::Profile),
    key("fan.cpu", Kind::Fan, Scope::Profile),
    key("fan.gpu", Kind::Fan, Scope::Profile),
    key("kbd.brightness", Kind::Range(0, 100), Scope::Profile),
    key("kbd.speed", Kind::Range(1, 9), Scope::Profile),
    key("kbd.direction", Kind::Choice(DIRECTIONS), Scope::Profile),
    key("kbd.color", Kind::Color, Scope::Profile),
    key("kbd.zone1", Kind::Color, Scope::Profile),
    key("kbd.zone2", Kind::Color, Scope::Profile),
    key("kbd.zone3", Kind::Color, Scope::Profile),
    key("kbd.zone4", Kind::Color, Scope::Profile),
    // Zone writes switch the driver to Static. Restore the selected effect last.
    key("kbd.effect", Kind::Choice(KBD_EFFECTS), Scope::Profile),
    key("kbd.timeout", Kind::OneOf(&[0, 30]), Scope::Profile),
    key("logo.color", Kind::Color, Scope::Profile),
    key("logo.brightness", Kind::Range(0, 100), Scope::Profile),
    key("logo.effect", Kind::Choice(LOGO_EFFECTS), Scope::Profile),
    key("logo.speed", Kind::Range(1, 5), Scope::Profile),
    key("battery.charge_limit", Kind::OneOf(&[80, 100]), Scope::Global),
    key("battery.usb_floor", Kind::OneOf(&[10, 20, 30]), Scope::Global),
];

pub fn def(name: &str) -> Option<&'static KeyDef> {
    KEYS.iter().find(|k| k.name == name)
}

/// Checks a value and returns it in canonical form (numbers as `Int`,
/// colours lower-case).
pub fn validate(name: &str, value: &Value) -> Result<Value, String> {
    let def = def(name).ok_or_else(|| format!("unknown key `{name}`"))?;
    let bad = |allowed: String| Err(format!("`{name}` must be {allowed}, got `{value}`"));
    match def.kind {
        Kind::Mode => match value.as_str().and_then(Mode::from_name) {
            Some(m) => Ok(Value::str(m.name())),
            None => bad("one of eco, quiet, balanced, performance, turbo".into()),
        },
        Kind::Fan => match (value.as_str(), value.as_int()) {
            (Some(s @ ("auto" | "max")), _) => Ok(Value::str(s)),
            (_, Some(p)) if (0..=100).contains(&p) => Ok(Value::Int(p)),
            _ => bad("auto, max or 0-100".into()),
        },
        Kind::Range(lo, hi) => match value.as_int() {
            Some(n) if (lo..=hi).contains(&n) => Ok(Value::Int(n)),
            _ => bad(format!("{lo}-{hi}")),
        },
        Kind::OneOf(list) => match value.as_int() {
            Some(n) if list.contains(&n) => Ok(Value::Int(n)),
            _ => bad(format!("one of {}", list.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", "))),
        },
        Kind::Choice(list) => match value.as_str() {
            Some(s) if list.contains(&s) => Ok(Value::str(s)),
            _ => bad(format!("one of {}", list.join(", "))),
        },
        Kind::Color => match value.as_str().and_then(Rgb::parse_hex) {
            Some(c) => Ok(Value::str(c.to_hex())),
            None => bad("a colour like #ff8000".into()),
        },
    }
}

/// Validates every entry. With `scope`, keys of the other scope are rejected.
pub fn validate_settings(settings: &Settings, scope: Option<Scope>) -> Result<Settings, String> {
    let mut out = Settings::new();
    for (k, v) in settings {
        let v = validate(k, v)?;
        if let Some(scope) = scope {
            if def(k).map(|d| d.scope) != Some(scope) {
                return Err(match scope {
                    Scope::Profile => format!("`{k}` is a battery setting and cannot be in a profile"),
                    Scope::Global => format!("`{k}` is not a battery setting"),
                });
            }
        }
        out.insert(k.clone(), v);
    }
    if scope == Some(Scope::Profile) {
        normalize_profile_fans(&mut out);
    }
    Ok(out)
}

/// Preserve older profiles containing manual fan speeds in Quiet or Eco.
/// Leave omitted keys and profiles without an explicit mode untouched.
pub fn normalize_profile_fans(settings: &mut Settings) {
    let mode = settings.get("mode").and_then(Value::as_str).and_then(Mode::from_name);
    if mode.is_some_and(Mode::automatic_fans_only) {
        for key in FAN_KEYS {
            if let Some(value) = settings.get_mut(key) {
                *value = Value::str("auto");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_keyboard_effect_follows_all_zone_writes() {
        // The driver's kbd_zone_set switches back to Static on each zone write.
        let index = |name: &str| KEYS.iter().position(|key| key.name == name).unwrap();
        for zone in ["kbd.zone1", "kbd.zone2", "kbd.zone3", "kbd.zone4"] {
            assert!(index(zone) < index("kbd.effect"), "{zone} resets the selected effect");
        }
    }

    fn ok(k: &str, v: Value) -> Value {
        validate(k, &v).unwrap()
    }

    #[test]
    fn canonicalises_values() {
        assert_eq!(ok("mode", Value::str("turbo")), Value::str("turbo"));
        assert_eq!(ok("fan.cpu", Value::str("50")), Value::Int(50));
        assert_eq!(ok("fan.cpu", Value::str("max")), Value::str("max"));
        assert_eq!(ok("kbd.speed", Value::str("9")), Value::Int(9));
        assert_eq!(ok("kbd.zone1", Value::str("#00FF00")), Value::str("#00ff00"));
        assert_eq!(ok("battery.usb_floor", Value::Int(20)), Value::Int(20));
    }

    #[test]
    fn rejects_bad_values() {
        for (k, v) in [
            ("mode", Value::str("ludicrous")),
            ("fan.gpu", Value::Int(101)),
            ("kbd.speed", Value::Int(0)),
            ("kbd.timeout", Value::Int(15)),
            ("kbd.effect", Value::str("rainbow")),
            ("logo.color", Value::str("red")),
            ("battery.charge_limit", Value::Int(90)),
            ("nope", Value::Int(1)),
        ] {
            assert!(validate(k, &v).is_err(), "{k}={v} should fail");
        }
        let msg = validate("kbd.speed", &Value::Int(12)).unwrap_err();
        assert_eq!(msg, "`kbd.speed` must be 1-9, got `12`");
    }

    #[test]
    fn scope_is_enforced() {
        let mut s = Settings::new();
        s.insert("battery.charge_limit".into(), Value::Int(80));
        assert!(validate_settings(&s, Some(Scope::Profile)).is_err());
        assert!(validate_settings(&s, Some(Scope::Global)).is_ok());
        assert!(validate_settings(&s, None).is_ok());
    }

    #[test]
    fn keys_are_unique() {
        for (i, a) in KEYS.iter().enumerate() {
            assert!(KEYS[i + 1..].iter().all(|b| b.name != a.name), "{}", a.name);
        }
    }
}
