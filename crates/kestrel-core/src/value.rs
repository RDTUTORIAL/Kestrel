// SPDX-License-Identifier: GPL-3.0-or-later
//! Setting values, modes and colours.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

/// A setting value as stored in the configuration and sent over D-Bus.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Int(i64),
    Str(String),
}

impl Value {
    pub fn str(s: impl Into<String>) -> Self {
        Value::Str(s.into())
    }

    pub fn as_int(&self) -> Option<i64> {
        match self {
            Value::Int(i) => Some(*i),
            Value::Str(s) => s.parse().ok(),
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            Value::Int(_) => None,
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Int(i) => write!(f, "{i}"),
            Value::Str(s) => f.write_str(s),
        }
    }
}

/// Setting key to value. Absent keys mean "leave as is".
pub type Settings = BTreeMap<String, Value>;

/// Performance modes, named as in the vendor app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Eco,
    Quiet,
    Balanced,
    Performance,
    Turbo,
}

impl Mode {
    pub const ALL: [Mode; 5] = [Mode::Eco, Mode::Quiet, Mode::Balanced, Mode::Performance, Mode::Turbo];

    /// Whether this mode requires firmware control of both fans.
    pub fn automatic_fans_only(self) -> bool {
        matches!(self, Mode::Eco | Mode::Quiet)
    }

    pub fn name(self) -> &'static str {
        match self {
            Mode::Eco => "eco",
            Mode::Quiet => "quiet",
            Mode::Balanced => "balanced",
            Mode::Performance => "performance",
            Mode::Turbo => "turbo",
        }
    }

    pub fn from_name(s: &str) -> Option<Mode> {
        Mode::ALL.into_iter().find(|m| m.name() == s)
    }

    /// The `platform_profile` value.
    pub fn platform(self) -> &'static str {
        match self {
            Mode::Eco => "low-power",
            Mode::Quiet => "quiet",
            Mode::Balanced => "balanced",
            Mode::Performance => "balanced-performance",
            Mode::Turbo => "performance",
        }
    }

    pub fn from_platform(s: &str) -> Option<Mode> {
        Mode::ALL.into_iter().find(|m| m.platform() == s)
    }

    /// The power-profiles-daemon profile this mode is reported as.
    pub fn ppd(self) -> &'static str {
        match self {
            Mode::Eco | Mode::Quiet => "power-saver",
            Mode::Balanced => "balanced",
            Mode::Performance | Mode::Turbo => "performance",
        }
    }

    /// The mode a power-profiles-daemon profile selects.
    pub fn from_ppd(s: &str) -> Option<Mode> {
        match s {
            "power-saver" => Some(Mode::Quiet),
            "balanced" => Some(Mode::Balanced),
            "performance" => Some(Mode::Turbo),
            _ => None,
        }
    }

    /// The CPU energy-performance preference written with this mode.
    pub fn epp(self) -> &'static str {
        match self {
            Mode::Eco => "power",
            Mode::Quiet => "balance_power",
            Mode::Balanced | Mode::Performance => "balance_performance",
            Mode::Turbo => "performance",
        }
    }
}

/// An RGB colour, written as `#rrggbb` in settings and `r g b` in sysfs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn parse_hex(s: &str) -> Option<Rgb> {
        let h = s.strip_prefix('#')?;
        if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let byte = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
        Some(Rgb(byte(0)?, byte(2)?, byte(4)?))
    }

    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }

    pub fn parse_sysfs(s: &str) -> Option<Rgb> {
        let mut it = s.split_whitespace().map(|p| p.parse::<u8>().ok());
        let rgb = Rgb(it.next()??, it.next()??, it.next()??);
        it.next().is_none().then_some(rgb)
    }

    pub fn to_sysfs(self) -> String {
        format!("{} {} {}", self.0, self.1, self.2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_eco_and_quiet_require_automatic_fans() {
        assert!(Mode::Eco.automatic_fans_only());
        assert!(Mode::Quiet.automatic_fans_only());
        assert!(!Mode::Balanced.automatic_fans_only());
        assert!(!Mode::Performance.automatic_fans_only());
        assert!(!Mode::Turbo.automatic_fans_only());
    }

    #[test]
    fn mode_mappings_round_trip() {
        for m in Mode::ALL {
            assert_eq!(Mode::from_name(m.name()), Some(m));
            assert_eq!(Mode::from_platform(m.platform()), Some(m));
        }
        assert_eq!(Mode::Performance.platform(), "balanced-performance");
        assert_eq!(Mode::Turbo.platform(), "performance");
        assert_eq!(Mode::from_ppd("power-saver"), Some(Mode::Quiet));
        assert_eq!(Mode::from_ppd("performance"), Some(Mode::Turbo));
        assert_eq!(Mode::Eco.ppd(), "power-saver");
        assert_eq!(Mode::Turbo.epp(), "performance");
    }

    #[test]
    fn rgb_parsing() {
        assert_eq!(Rgb::parse_hex("#FF8000"), Some(Rgb(255, 128, 0)));
        assert_eq!(Rgb(255, 128, 0).to_hex(), "#ff8000");
        assert_eq!(Rgb::parse_hex("ff8000"), None);
        assert_eq!(Rgb::parse_hex("#ff80"), None);
        assert_eq!(Rgb::parse_sysfs("255 128 0"), Some(Rgb(255, 128, 0)));
        assert_eq!(Rgb::parse_sysfs("255 128"), None);
        assert_eq!(Rgb::parse_sysfs("255 128 0 1"), None);
        assert_eq!(Rgb(1, 2, 3).to_sysfs(), "1 2 3");
    }

    #[test]
    fn value_conversions() {
        assert_eq!(Value::str("42").as_int(), Some(42));
        assert_eq!(Value::Int(7).as_str(), None);
        assert_eq!(Value::Int(7).to_string(), "7");
    }
}
