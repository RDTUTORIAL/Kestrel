// SPDX-License-Identifier: GPL-3.0-or-later
//! Everything the app shows from the daemon, and the pure rules that turn
//! it into what the controls display.

use kestrel_core::{Rgb, Settings, Value};

/// One complete read of the daemon.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub written_zones: [bool; 4],
    /// `GetState`: current value of every supported key, plus fan RPM.
    pub state: Settings,
    pub capabilities: Vec<String>,
    pub active_profile: String,
    pub modified: bool,
    pub on_ac: bool,
    /// Every profile with its stored settings, sorted by name.
    pub profiles: Vec<(String, Settings)>,
    pub config_error: String,
    pub rules: RuleView,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RuleView {
    pub on_ac: String,
    pub on_battery: String,
    pub active: String,
    pub skip_eco_on_ac: bool,
}

impl Snapshot {
    pub fn has(&self, key: &str) -> bool {
        self.capabilities.iter().any(|k| k == key)
    }

    pub fn int(&self, key: &str) -> Option<i64> {
        self.state.get(key).and_then(Value::as_int)
    }

    pub fn text(&self, key: &str) -> Option<&str> {
        self.state.get(key).and_then(Value::as_str)
    }

    /// True if the profile is `active` or used by a rule, so it cannot be deleted.
    pub fn in_use(&self, name: &str) -> bool {
        [&self.rules.active, &self.rules.on_ac, &self.rules.on_battery].iter().any(|r| r.as_str() == name)
    }
}

/// Zone colour keys, left to right.
pub const ZONES: [&str; 4] = ["kbd.zone1", "kbd.zone2", "kbd.zone3", "kbd.zone4"];

/// The colour to show for a zone, or `None` for "unknown". The firmware
/// cannot report zone colours, so a value is trusted only if the zone was
/// set in this session (`set_here`) or the active profile contains it.
pub fn zone_color(s: &Snapshot, zone: usize, set_here: bool) -> Option<Rgb> {
    let key = ZONES[zone];
    let in_profile = s.profiles.iter().any(|(n, p)| *n == s.active_profile && p.contains_key(key));
    if set_here || in_profile { color_of(s.state.get(key)) } else { None }
}

/// Fan control as shown by the Auto | Manual | Max switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FanMode {
    Auto = 0,
    Manual = 1,
    Max = 2,
}

impl FanMode {
    pub fn from_index(i: i32) -> FanMode {
        match i {
            1 => FanMode::Manual,
            2 => FanMode::Max,
            _ => FanMode::Auto,
        }
    }
}

/// Percentage the manual slider shows before the user has set one.
pub const DEFAULT_FAN_PERCENT: i64 = 50;

/// How a `fan.cpu` / `fan.gpu` value is displayed: switch position and slider value.
pub fn fan_view(v: Option<&Value>) -> (FanMode, i64) {
    match v {
        Some(Value::Int(p)) => (FanMode::Manual, *p),
        Some(Value::Str(s)) if s == "max" => (FanMode::Max, DEFAULT_FAN_PERCENT),
        _ => (FanMode::Auto, DEFAULT_FAN_PERCENT),
    }
}

/// The value to send for a switch position and slider value.
pub fn fan_value(mode: FanMode, percent: i64) -> Value {
    match mode {
        FanMode::Auto => Value::str("auto"),
        FanMode::Max => Value::str("max"),
        FanMode::Manual => Value::Int(percent.clamp(0, 100)),
    }
}

pub fn effect_uses_speed(effect: &str) -> bool {
    effect != "static"
}

/// The firmware applies the direction to the wave effect only.
pub fn effect_uses_direction(effect: &str) -> bool {
    effect == "wave"
}

/// Neon and wave cycle through rainbow colours; static uses the zone colours.
pub fn effect_uses_color(effect: &str) -> bool {
    matches!(effect, "breathing" | "shifting" | "zoom" | "meteor" | "twinkling")
}

/// A `#rrggbb` value as RGB, if valid.
pub fn color_of(v: Option<&Value>) -> Option<Rgb> {
    v.and_then(Value::as_str).and_then(Rgb::parse_hex)
}

/// One-line summary of a profile for its card, e.g. "TURBO · CPU MAX · GPU 60%".
pub fn profile_summary(p: &Settings) -> String {
    let fan = |k: &str| {
        p.get(k).map(|v| match fan_view(Some(v)) {
            (FanMode::Auto, _) => "AUTO".to_string(),
            (FanMode::Max, _) => "MAX".to_string(),
            (FanMode::Manual, n) => format!("{n}%"),
        })
    };
    let mut parts = Vec::new();
    if let Some(m) = p.get("mode").and_then(Value::as_str) {
        parts.push(m.to_uppercase());
    }
    if let Some(f) = fan("fan.cpu") {
        parts.push(format!("CPU {f}"));
    }
    if let Some(f) = fan("fan.gpu") {
        parts.push(format!("GPU {f}"));
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fan_values_map_both_ways() {
        assert_eq!(fan_view(Some(&Value::str("auto"))), (FanMode::Auto, DEFAULT_FAN_PERCENT));
        assert_eq!(fan_view(Some(&Value::str("max"))), (FanMode::Max, DEFAULT_FAN_PERCENT));
        assert_eq!(fan_view(Some(&Value::Int(60))), (FanMode::Manual, 60));
        assert_eq!(fan_view(None), (FanMode::Auto, DEFAULT_FAN_PERCENT));
        assert_eq!(fan_value(FanMode::Manual, 140), Value::Int(100));
        assert_eq!(fan_value(FanMode::Max, 10), Value::str("max"));
        assert_eq!(fan_value(FanMode::from_index(0), 10), Value::str("auto"));
    }

    #[test]
    fn effect_rules() {
        assert!(!effect_uses_speed("static"));
        assert!(effect_uses_speed("wave"));
        assert!(effect_uses_direction("wave"));
        assert!(!effect_uses_direction("zoom"));
        assert!(effect_uses_color("breathing"));
        assert!(!effect_uses_color("neon"));
        assert!(!effect_uses_color("static"));
    }

    #[test]
    fn summaries_and_use() {
        let p = Settings::from([
            ("mode".to_string(), Value::str("turbo")),
            ("fan.cpu".to_string(), Value::str("max")),
            ("fan.gpu".to_string(), Value::Int(60)),
        ]);
        assert_eq!(profile_summary(&p), "TURBO · CPU MAX · GPU 60%");
        assert_eq!(profile_summary(&Settings::new()), "");
        let s = Snapshot {
            rules: RuleView { on_ac: "gaming".into(), active: "daily".into(), ..Default::default() },
            ..Default::default()
        };
        assert!(s.in_use("gaming") && s.in_use("daily") && !s.in_use("other"));
        assert_eq!(color_of(Some(&Value::str("#ff8000"))), Some(Rgb(255, 128, 0)));
    }

    #[test]
    fn zone_colours_are_unknown_until_set_or_profiled() {
        let mut s = Snapshot {
            state: Settings::from([
                ("kbd.zone1".to_string(), Value::str("#ff0000")),
                ("kbd.zone2".to_string(), Value::str("#00ff00")),
            ]),
            active_profile: "daily".into(),
            profiles: vec![(
                "daily".into(),
                Settings::from([("kbd.zone2".to_string(), Value::str("#00ff00"))]),
            )],
            ..Default::default()
        };
        assert_eq!(zone_color(&s, 0, false), None);
        assert_eq!(zone_color(&s, 0, true), Some(Rgb(255, 0, 0)));
        assert_eq!(zone_color(&s, 1, false), Some(Rgb(0, 255, 0)));
        s.active_profile = "other".into();
        assert_eq!(zone_color(&s, 1, false), None);
    }
}
