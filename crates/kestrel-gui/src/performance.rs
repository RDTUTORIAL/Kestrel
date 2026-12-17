// SPDX-License-Identifier: GPL-3.0-or-later
//! Local performance edits, scoped to the active profile and running mode.

use kestrel_core::{Mode, Settings, Value, keys::FAN_KEYS};

use crate::snapshot::{FanMode, Snapshot, fan_value, fan_view};

#[derive(Debug, Default)]
pub struct Performance {
    profile: String,
    live: Settings,
    edits: Settings,
    pub applying: bool,
}

#[derive(Debug, PartialEq, Clone)]
pub struct Apply {
    pub profile: String,
    pub mode: String,
    pub settings: Settings,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Refresh {
    #[default]
    Poll,
    Applied,
    Stale,
}

impl Performance {
    pub fn live_mode(&self) -> &str {
        self.live.get("mode").and_then(Value::as_str).unwrap_or_default()
    }

    pub fn mode(&self) -> &str {
        self.edits.get("mode").and_then(Value::as_str).unwrap_or_else(|| self.live_mode())
    }

    pub fn locked(&self) -> bool {
        Mode::from_name(self.mode()).is_some_and(Mode::automatic_fans_only)
    }

    pub fn fan(&self, key: &str) -> (FanMode, i64) {
        // Preview automatic cooling while selecting a restricted mode. A
        // confirmed reading from older firmware can still be Manual or Max.
        if self.locked() && self.edits.contains_key("mode") {
            return fan_view(None);
        }
        fan_view(self.edits.get(key).or_else(|| self.live.get(key)))
    }

    pub fn pending(&self) -> bool {
        !self.edits.is_empty()
    }

    fn edit(&mut self, key: &str, value: Value) {
        if self.applying || !self.live.contains_key(key) {
            return;
        }
        if self.live.get(key) == Some(&value) {
            self.edits.remove(key);
        } else {
            self.edits.insert(key.into(), value);
        }
    }

    pub fn set_mode(&mut self, name: &str) {
        if let Some(mode) = Mode::from_name(name) {
            self.edit("mode", Value::str(mode.name()));
            if mode.automatic_fans_only() && name == self.live_mode() {
                self.stage_auto();
            }
        }
    }

    pub fn set_fan(&mut self, fan: &str, mode: FanMode, percent: i64) {
        if !self.locked() {
            self.edit(&format!("fan.{fan}"), fan_value(mode, percent));
        }
    }

    fn stage_auto(&mut self) {
        for key in FAN_KEYS {
            self.edit(key, Value::str("auto"));
        }
    }

    pub fn cancel(&mut self) {
        if !self.applying {
            self.edits.clear();
        }
    }

    pub fn apply(&mut self) -> Option<Apply> {
        if self.applying || !self.pending() {
            return None;
        }
        if self.locked() {
            self.stage_auto();
        }
        self.applying = true;
        Some(Apply {
            profile: self.profile.clone(),
            mode: self.live_mode().into(),
            settings: self.edits.clone(),
        })
    }

    /// Only a read made after the write may acknowledge it. Keep failed edits
    /// for retry, but never carry them to another profile or external mode.
    /// Return true if an external change invalidated a pending edit.
    pub fn refresh(&mut self, s: &Snapshot, refresh: Refresh) -> bool {
        if self.applying && refresh == Refresh::Poll {
            return false;
        }
        self.applying = false;
        let mode = s.text("mode").unwrap_or_default();
        let after_apply = refresh == Refresh::Applied;
        let stale = self.pending()
            && (refresh == Refresh::Stale
                || s.active_profile != self.profile
                || (mode != self.live_mode() && !(after_apply && mode == self.mode())));
        if stale {
            self.edits.clear();
        }
        self.profile.clone_from(&s.active_profile);
        self.live.clear();
        for key in std::iter::once("mode").chain(FAN_KEYS) {
            if s.has(key) {
                self.live.insert(key.into(), s.state.get(key).cloned().unwrap_or_else(|| Value::str("")));
            }
        }
        self.edits.retain(|key, requested| {
            self.live.get(key).is_some_and(|actual| {
                // Manual 100% and Max map to the same PWM value.
                let max = after_apply && *requested == Value::Int(100) && actual.as_str() == Some("max");
                actual != requested && !max
            })
        });
        stale
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running() -> Snapshot {
        Snapshot {
            capabilities: vec!["fan.cpu".into(), "fan.gpu".into(), "mode".into()],
            state: Settings::from([
                ("mode".into(), Value::str("balanced")),
                ("fan.cpu".into(), Value::Int(60)),
                ("fan.gpu".into(), Value::str("auto")),
            ]),
            active_profile: "daily".into(),
            ..Default::default()
        }
    }

    #[test]
    fn refresh_merges_untouched_fans_and_cancel_uses_latest_reading() {
        let mut s = running();
        let mut p = Performance::default();
        p.refresh(&s, Refresh::Poll);
        p.set_fan("cpu", FanMode::Manual, 80);
        s.state.insert("fan.cpu".into(), Value::Int(56));
        s.state.insert("fan.gpu".into(), Value::str("max"));
        p.refresh(&s, Refresh::Poll);
        assert_eq!(p.fan("fan.cpu"), (FanMode::Manual, 80));
        assert_eq!(p.fan("fan.gpu").0, FanMode::Max);
        p.cancel();
        assert_eq!(p.fan("fan.cpu"), (FanMode::Manual, 56));
        assert!(p.apply().is_none());
    }

    #[test]
    fn restricted_modes_lock_fans_and_only_send_supported_changes() {
        for mode in ["quiet", "eco"] {
            let mut s = running();
            s.capabilities.retain(|k| k != "fan.gpu");
            let mut p = Performance::default();
            p.refresh(&s, Refresh::Poll);
            p.set_fan("gpu", FanMode::Manual, 90);
            assert!(!p.pending());
            p.set_fan("cpu", FanMode::Manual, 80);
            p.set_mode(mode);
            p.set_fan("cpu", FanMode::Max, 100);
            assert!(p.locked());
            assert_eq!(p.fan("fan.cpu").0, FanMode::Auto);
            p.set_mode("balanced");
            assert_eq!(p.fan("fan.cpu"), (FanMode::Manual, 80));
            p.set_mode(mode);
            assert_eq!(
                p.apply().unwrap().settings,
                Settings::from([("mode".into(), Value::str(mode)), ("fan.cpu".into(), Value::str("auto")),])
            );
        }
    }

    #[test]
    fn restricted_modes_show_unexpected_live_values_until_auto_is_selected() {
        let mut s = running();
        s.state.insert("mode".into(), Value::str("eco"));
        let mut p = Performance::default();
        p.refresh(&s, Refresh::Poll);
        assert!(p.locked());
        assert_eq!(p.fan("fan.cpu"), (FanMode::Manual, 60));
        p.set_mode("eco");
        assert_eq!(p.fan("fan.cpu").0, FanMode::Auto);
        assert_eq!(p.apply().unwrap().settings, Settings::from([("fan.cpu".into(), Value::str("auto"))]));
        p.refresh(&s, Refresh::Applied);
        assert!(p.pending(), "failed automatic fan write can be retried");
        p.cancel();
        assert_eq!(p.fan("fan.cpu"), (FanMode::Manual, 60));
    }

    #[test]
    fn returning_to_the_running_restricted_mode_discards_hidden_fan_edits() {
        let mut s = running();
        s.state.insert("mode".into(), Value::str("quiet"));
        s.state.insert("fan.cpu".into(), Value::str("auto"));
        let mut p = Performance::default();
        p.refresh(&s, Refresh::Poll);
        p.set_mode("turbo");
        p.set_fan("cpu", FanMode::Manual, 80);
        p.set_mode("quiet");
        assert!(!p.pending());
        assert!(p.apply().is_none());
    }

    #[test]
    fn only_confirmed_keys_clear_after_a_partial_or_refused_write() {
        let mut s = running();
        let mut p = Performance::default();
        p.refresh(&s, Refresh::Poll);
        p.set_mode("turbo");
        p.set_fan("cpu", FanMode::Manual, 100);
        p.set_fan("gpu", FanMode::Manual, 65);
        assert_eq!(p.apply().unwrap().settings.len(), 3);
        assert!(p.apply().is_none(), "no duplicate writes");
        p.refresh(&s, Refresh::Poll);
        assert!(p.applying, "a queued refresh cannot acknowledge Apply");
        s.state.insert("mode".into(), Value::str("turbo"));
        s.state.insert("fan.cpu".into(), Value::str("max"));
        p.refresh(&s, Refresh::Applied);
        assert_eq!(p.fan("fan.cpu").0, FanMode::Max);
        assert_eq!(p.fan("fan.gpu"), (FanMode::Manual, 65));
        let retry = Settings::from([("fan.gpu".into(), Value::Int(65))]);
        assert_eq!(p.apply().unwrap().settings, retry);
        p.refresh(&s, Refresh::Applied);
        assert_eq!(p.apply().unwrap().settings, retry, "refused write retained");
        s.state.insert("fan.gpu".into(), Value::Int(65));
        p.refresh(&s, Refresh::Applied);
        assert!(!p.pending());
    }

    #[test]
    fn profile_or_external_mode_changes_invalidate_the_draft() {
        let mut s = running();
        let mut p = Performance::default();
        p.refresh(&s, Refresh::Poll);
        p.set_mode("performance");
        s.active_profile = "studio".into();
        p.refresh(&s, Refresh::Poll);
        assert_eq!(p.mode(), "balanced");
        assert!(!p.pending());
        p.set_fan("gpu", FanMode::Manual, 95);
        s.state.insert("mode".into(), Value::str("quiet"));
        p.refresh(&s, Refresh::Poll);
        assert!(p.locked());
        assert!(!p.pending());
    }
}
