// SPDX-License-Identifier: GPL-3.0-or-later
//! `/etc/kestrel/kestrel.toml` and `/var/lib/kestrel/state.toml`.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::keys::{Scope, validate, validate_settings};
use crate::value::{Settings, Value};

/// Shared by the New profile form and the daemon. Older names remain loadable.
pub fn valid_new_profile_name(name: &str) -> bool {
    !name.is_empty() && name.trim() == name && !name.chars().any(char::is_control)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_ac: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_battery: Option<String>,
    #[serde(default = "yes")]
    pub skip_eco_on_ac: bool,
}

fn yes() -> bool {
    true
}

impl Default for Rules {
    fn default() -> Self {
        Self { on_ac: None, on_battery: None, skip_eco_on_ac: true }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Profile applied at start when no rule matches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active: Option<String>,
    #[serde(default)]
    pub rules: Rules,
    /// Battery settings without the `battery.` prefix.
    #[serde(default)]
    pub battery: BTreeMap<String, Value>,
    #[serde(default)]
    pub profiles: BTreeMap<String, Settings>,
}

impl Config {
    /// Parses and validates. Errors carry line and column from the TOML parser.
    pub fn parse(text: &str) -> Result<Config, String> {
        let mut c: Config = toml::from_str(text).map_err(|e| e.to_string())?;
        c.validate()?;
        Ok(c)
    }

    /// Checks every value and reference, and canonicalises values.
    pub fn validate(&mut self) -> Result<(), String> {
        for (name, p) in self.profiles.iter_mut() {
            *p = validate_settings(p, Some(Scope::Profile)).map_err(|e| format!("profile `{name}`: {e}"))?;
        }
        let battery = validate_settings(&self.battery_settings(), Some(Scope::Global))?;
        self.battery =
            battery.into_iter().map(|(k, v)| (k.trim_start_matches("battery.").to_string(), v)).collect();
        let refs =
            [("active", &self.active), ("on_ac", &self.rules.on_ac), ("on_battery", &self.rules.on_battery)];
        for (what, name) in refs {
            if let Some(n) = name {
                if !self.profiles.contains_key(n) {
                    return Err(format!("`{what}` names profile `{n}`, which does not exist"));
                }
            }
        }
        Ok(())
    }

    /// Battery settings with their full key names.
    pub fn battery_settings(&self) -> Settings {
        self.battery.iter().map(|(k, v)| (format!("battery.{k}"), v.clone())).collect()
    }

    pub fn set_battery(&mut self, key: &str, value: Value) -> Result<(), String> {
        let v = validate(key, &value)?;
        let short =
            key.strip_prefix("battery.").ok_or_else(|| format!("`{key}` is not a battery setting"))?;
        self.battery.insert(short.to_string(), v);
        Ok(())
    }

    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).expect("config always serialises")
    }

    /// `Ok(None)` if the file does not exist.
    pub fn load(path: &Path) -> Result<Option<Config>, String> {
        match fs::read_to_string(path) {
            Ok(text) => Config::parse(&text).map(Some).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        write_atomic(path, &self.to_toml())
    }
}

/// Runtime state kept across restarts.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct State {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_profile: Option<String>,
    #[serde(default)]
    pub modified: bool,
}

impl State {
    /// A missing or unreadable state file gives the default state.
    pub fn load(path: &Path) -> State {
        fs::read_to_string(path).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        write_atomic(path, &toml::to_string(self).expect("state always serialises"))
    }
}

/// Writes to a temporary file in the same directory, syncs it and renames it
/// over the target, so readers never see a half-written file.
pub fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".{}.tmp", path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()));
    let mut f = fs::File::create(&tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r##"
active = "daily"

[rules]
on_ac = "gaming"
skip_eco_on_ac = true

[battery]
charge_limit = 80
usb_floor = "30"

[profiles.daily]
mode = "balanced"
"kbd.zone1" = "#FF0000"

[profiles.gaming]
mode = "turbo"
"fan.cpu" = "max"
"fan.gpu" = 70
"##;

    #[test]
    fn parses_and_canonicalises() {
        let c = Config::parse(SAMPLE).unwrap();
        assert_eq!(c.active.as_deref(), Some("daily"));
        assert_eq!(c.rules.on_ac.as_deref(), Some("gaming"));
        assert_eq!(c.battery["usb_floor"], Value::Int(30));
        assert_eq!(c.profiles["daily"]["kbd.zone1"], Value::str("#ff0000"));
        assert_eq!(c.battery_settings()["battery.charge_limit"], Value::Int(80));
    }

    #[test]
    fn round_trips_through_toml() {
        let c = Config::parse(SAMPLE).unwrap();
        assert_eq!(Config::parse(&c.to_toml()).unwrap(), c);
    }

    #[test]
    fn defaults_when_empty() {
        let c = Config::parse("").unwrap();
        assert!(c.rules.skip_eco_on_ac);
        assert!(c.profiles.is_empty());
    }

    #[test]
    fn rejects_bad_files() {
        let e = Config::parse("active = \"nope\"").unwrap_err();
        assert!(e.contains("does not exist"), "{e}");
        let e = Config::parse("[profiles.x]\nmode = \"ludicrous\"").unwrap_err();
        assert!(e.contains("profile `x`"), "{e}");
        let e = Config::parse("[profiles.x]\n\"battery.charge_limit\" = 80").unwrap_err();
        assert!(e.contains("battery setting"), "{e}");
        let e = Config::parse("[battery]\ncharge_limit = 90").unwrap_err();
        assert!(e.contains("charge_limit"), "{e}");
        let e = Config::parse("bogus = 1").unwrap_err();
        assert!(e.contains("bogus"), "{e}");
        let e = Config::parse("mode = = 1").unwrap_err();
        assert!(e.contains("line 1"), "{e}");
    }

    #[test]
    fn load_save_and_state() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("etc/kestrel.toml");
        assert_eq!(Config::load(&path), Ok(None));
        let c = Config::parse(SAMPLE).unwrap();
        c.save(&path).unwrap();
        assert_eq!(Config::load(&path).unwrap(), Some(c));

        let sp = dir.path().join("state.toml");
        assert_eq!(State::load(&sp), State::default());
        let s = State { last_profile: Some("gaming".into()), modified: true };
        s.save(&sp).unwrap();
        assert_eq!(State::load(&sp), s);
    }

    #[test]
    fn set_battery_validates() {
        let mut c = Config::default();
        c.set_battery("battery.charge_limit", Value::str("80")).unwrap();
        assert_eq!(c.battery["charge_limit"], Value::Int(80));
        assert!(c.set_battery("battery.charge_limit", Value::Int(90)).is_err());
        assert!(c.set_battery("mode", Value::str("eco")).is_err());
    }
}
