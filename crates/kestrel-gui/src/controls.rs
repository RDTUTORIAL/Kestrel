// SPDX-License-Identifier: GPL-3.0-or-later
//! Immediate performance feedback and per-page drafts over the latest daemon reading.
use kestrel_core::{
    Mode, Settings, Value,
    keys::{self, FAN_KEYS},
};

use crate::{
    bridge::{Command, PageResult, PerformanceWrite, Refresh},
    snapshot::{self, FanMode, Snapshot, ZONES, fan_value, fan_view},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Keyboard = 1,
    Logo = 2,
    Battery = 3,
}

impl Page {
    pub fn from_index(index: i32) -> Option<Self> {
        match index {
            1 => Some(Self::Keyboard),
            2 => Some(Self::Logo),
            3 => Some(Self::Battery),
            _ => None,
        }
    }

    fn for_key(key: &str) -> Option<Self> {
        match key.split_once('.')?.0 {
            "kbd" => Some(Self::Keyboard),
            "logo" => Some(Self::Logo),
            "battery" => Some(Self::Battery),
            _ => None,
        }
    }
}

#[derive(Debug, Default)]
pub struct Controls {
    pub live: Snapshot,
    pub applying: Option<Page>,
    revision: u64,
    battery_retry: bool,
    // Mode and fans are optimistic until a matching readback. Drafts survive polls.
    overrides: Settings,
}

fn confirmed(s: &Snapshot, key: &str, value: &Value) -> bool {
    if let Some(i) = ZONES.iter().position(|k| *k == key)
        && snapshot::zone_color(s, i, s.written_zones[i]).is_none()
    {
        return false;
    }
    s.state.get(key) == Some(value)
}

impl Controls {
    pub fn value(&self, key: &str) -> Option<&Value> {
        self.overrides.get(key).or_else(|| self.live.state.get(key))
    }

    pub fn mode(&self) -> &str {
        self.value("mode").and_then(Value::as_str).unwrap_or_default()
    }

    pub fn locked(&self) -> bool {
        Mode::from_name(self.mode()).is_some_and(Mode::automatic_fans_only)
    }

    pub fn fan(&self, key: &str) -> (FanMode, i64) {
        fan_view(self.value(key))
    }

    pub fn performance_pending(&self) -> bool {
        self.overrides.keys().any(|key| Page::for_key(key).is_none())
    }

    fn performance(&mut self, settings: Settings) -> Option<PerformanceWrite> {
        if settings.is_empty() {
            return None;
        }
        self.revision += 1;
        self.overrides.extend(settings.clone());
        Some(PerformanceWrite {
            profile: self.live.active_profile.clone(),
            revision: self.revision,
            settings,
        })
    }

    pub fn set_mode(&mut self, name: &str) -> Option<PerformanceWrite> {
        let mode = Mode::from_name(name)?;
        if !self.live.has("mode")
            || (self.live.has("limited") && !matches!(mode, Mode::Balanced | Mode::Turbo))
        {
            return None;
        }
        let mut settings = Settings::new();
        if self.mode() != name {
            settings.insert("mode".into(), Value::str(name));
        }
        if mode.automatic_fans_only() {
            for key in FAN_KEYS {
                if self.live.has(key) && self.fan(key).0 != FanMode::Auto {
                    settings.insert(key.into(), Value::str("auto"));
                }
            }
        }
        self.performance(settings)
    }

    pub fn set_fan(&mut self, fan: &str, mode: FanMode, percent: i64) -> Option<PerformanceWrite> {
        let key = format!("fan.{fan}");
        if self.locked() || !FAN_KEYS.contains(&key.as_str()) || !self.live.has(&key) {
            return None;
        }
        // Always send the final position even when it matches the last drag event.
        self.performance(Settings::from([(key, fan_value(mode, percent))]))
    }

    pub fn zone(&self, i: usize) -> Option<kestrel_core::Rgb> {
        snapshot::color_of(self.overrides.get(ZONES[i]))
            .or_else(|| snapshot::zone_color(&self.live, i, self.live.written_zones[i]))
    }

    pub fn pending(&self, page: Page) -> bool {
        self.overrides.keys().any(|key| Page::for_key(key) == Some(page))
    }

    pub fn edit(&mut self, key: &str, value: Value) {
        let Some(page) = Page::for_key(key) else { return };
        if self.applying == Some(page) || !self.live.has(key) {
            return;
        }
        let Ok(value) = keys::validate(key, &value) else { return };
        if confirmed(&self.live, key, &value)
            && !(page == Page::Battery && self.battery_retry && self.overrides.contains_key(key))
        {
            self.overrides.remove(key);
        } else {
            self.overrides.insert(key.into(), value);
        }
    }

    pub fn cancel(&mut self, page: Page) {
        if self.applying != Some(page) {
            if page == Page::Battery {
                self.battery_retry = false;
            }
            self.overrides.retain(|key, _| Page::for_key(key) != Some(page));
        }
    }

    pub fn apply(&mut self, page: Page) -> Option<Command> {
        if self.applying.is_some() || !self.pending(page) {
            return None;
        }
        // Zone writes force Static. Restore a previously selected dynamic effect
        // even when the user switched back to the live effect before Apply.
        if page == Page::Keyboard
            && ZONES.iter().any(|key| self.overrides.contains_key(*key))
            && let Some(effect) = self.live.text("kbd.effect")
            && effect != "static"
        {
            self.overrides.entry("kbd.effect".into()).or_insert_with(|| Value::str(effect));
        }
        let settings = self
            .overrides
            .iter()
            .filter(|(key, _)| Page::for_key(key) == Some(page))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        self.applying = Some(page);
        let profile = (page != Page::Battery).then(|| self.live.active_profile.clone());
        Some(Command::ApplyPage { profile, settings })
    }

    pub fn disconnect(&mut self) {
        self.overrides.retain(|key, _| Page::for_key(key).is_some());
        if self.applying == Some(Page::Battery) {
            self.battery_retry = true;
        }
        self.applying = None;
    }

    /// Keep previews through queued polls and readbacks of earlier edits.
    /// Return true when a profile switch invalidated a pending change.
    pub fn refresh(&mut self, s: Snapshot, refresh: Refresh) -> bool {
        let changed = s.active_profile != self.live.active_profile;
        let discard_lighting = changed || refresh.page == Some(PageResult::Stale);
        let stale = (discard_lighting && (self.pending(Page::Keyboard) || self.pending(Page::Logo)))
            || ((changed || refresh.stale) && self.performance_pending());
        if let Some(result) = refresh.page {
            // Battery hardware can match the edit even when saving the config failed.
            if self.applying == Some(Page::Battery) {
                self.battery_retry = result == PageResult::BatteryFailed;
            }
            self.applying = None;
        }
        self.overrides.retain(|key, requested| {
            let Some(page) = Page::for_key(key) else {
                return !changed && refresh.performance != Some(self.revision);
            };
            (!discard_lighting || page == Page::Battery)
                && s.has(key)
                && (self.applying == Some(page)
                    || (page == Page::Battery && self.battery_retry)
                    || !confirmed(&s, key, requested))
        });
        self.live = s;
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
    fn poll_cannot_acknowledge_a_manual_drag() {
        let mut controls = Controls::default();
        controls.refresh(running(), Refresh::default());
        controls.set_fan("cpu", FanMode::Manual, 80).unwrap();
        controls.refresh(running(), Refresh::default());
        assert_eq!(controls.fan("fan.cpu"), (FanMode::Manual, 80));
    }

    #[test]
    fn only_the_latest_performance_readback_releases_profile_controls() {
        let mut controls = Controls::default();
        controls.refresh(running(), Refresh::default());
        let first = controls.set_fan("cpu", FanMode::Manual, 75).unwrap();
        let last = controls.set_fan("cpu", FanMode::Manual, 85).unwrap();
        assert_eq!(last.profile, "daily");
        controls.refresh(running(), Refresh { performance: Some(first.revision), ..Default::default() });
        assert!(controls.performance_pending());
        assert_eq!(controls.fan("fan.cpu"), (FanMode::Manual, 85));
        controls.refresh(running(), Refresh { performance: Some(last.revision), ..Default::default() });
        assert!(!controls.performance_pending());
        assert_eq!(controls.fan("fan.cpu"), (FanMode::Manual, 60), "refused write rolls back");
    }

    #[test]
    fn stale_performance_write_warns_and_drops_the_preview() {
        let mut controls = Controls::default();
        controls.refresh(running(), Refresh::default());
        let write = controls.set_mode("turbo").unwrap();
        assert!(controls.refresh(
            running(),
            Refresh { performance: Some(write.revision), stale: true, ..Default::default() }
        ));
        assert!(!controls.performance_pending());
        assert_eq!(controls.mode(), "balanced");
    }

    #[test]
    fn battery_persistence_failure_survives_matching_hardware_and_polls() {
        let mut controls = Controls::default();
        let mut s = running();
        s.capabilities.push("battery.charge_limit".into());
        controls.refresh(s.clone(), Refresh::default());
        controls.edit("battery.charge_limit", Value::Int(80));
        let write = controls.apply(Page::Battery).unwrap();
        s.state.insert("battery.charge_limit".into(), Value::Int(80));
        controls.refresh(s.clone(), Refresh { page: Some(PageResult::BatteryFailed), ..Default::default() });
        controls.refresh(s.clone(), Refresh::default());
        assert_eq!(controls.apply(Page::Battery), Some(write));
        controls.refresh(s, Refresh { page: Some(PageResult::Readback), ..Default::default() });
        assert!(!controls.pending(Page::Battery));
    }

    #[test]
    fn restricted_modes_restore_auto_and_refuse_fan_edits() {
        for name in ["quiet", "eco"] {
            let mut s = running();
            s.capabilities.retain(|k| k != "fan.gpu");
            let mut controls = Controls::default();
            controls.refresh(s.clone(), Refresh::default());
            assert!(controls.set_fan("gpu", FanMode::Max, 100).is_none());
            assert!(controls.set_mode("invalid").is_none());
            assert_eq!(
                controls.set_mode(name).map(|write| write.settings),
                Some(Settings::from([
                    ("mode".into(), Value::str(name)),
                    ("fan.cpu".into(), Value::str("auto")),
                ]))
            );
            assert!(controls.locked());
            assert_eq!(controls.fan("fan.cpu").0, FanMode::Auto);
            assert!(controls.set_fan("cpu", FanMode::Manual, 80).is_none());
            // Older firmware can report a manual value despite the mode.
            s.state.insert("mode".into(), Value::str(name));
            controls.refresh(s, Refresh { performance: Some(1), ..Default::default() });
            assert_eq!(controls.fan("fan.cpu"), (FanMode::Manual, 60));
            assert_eq!(
                controls.set_mode(name).map(|write| write.settings),
                Some(Settings::from([("fan.cpu".into(), Value::str("auto"))]))
            );
        }
    }

    #[test]
    fn poll_preserves_edits_and_cancel_uses_latest_values() {
        let mut s = running();
        s.capabilities.push("logo.brightness".into());
        let mut controls = Controls::default();
        controls.refresh(s.clone(), Refresh::default());
        controls.edit("logo.brightness", Value::Int(30));
        controls.edit("kbd.speed", Value::Int(5));
        controls.edit("logo.brightness", Value::Int(110));
        s.state.insert("logo.brightness".into(), Value::Int(10));
        s.state.insert("mode".into(), Value::str("quiet"));
        assert!(!controls.refresh(s, Refresh::default()));
        assert!(controls.locked());
        assert!(!controls.pending(Page::Keyboard));
        assert_eq!(controls.value("logo.brightness"), Some(&Value::Int(30)));
        controls.cancel(Page::Logo);
        assert_eq!(controls.value("logo.brightness"), Some(&Value::Int(10)));
        assert!(controls.apply(Page::Logo).is_none());
    }

    #[test]
    fn unknown_zone_matching_raw_reading_is_pending_until_confirmed() {
        let mut s = running();
        s.capabilities.push("kbd.zone1".into());
        s.state.insert("kbd.zone1".into(), Value::str("#000000"));
        let mut controls = Controls::default();
        controls.refresh(s.clone(), Refresh::default());
        controls.edit("kbd.zone1", Value::str("#000000"));
        controls.refresh(s.clone(), Refresh::default());
        assert!(controls.apply(Page::Keyboard).is_some());
        controls.refresh(s.clone(), Refresh::default());
        assert_eq!(controls.applying, Some(Page::Keyboard));
        controls.cancel(Page::Keyboard);
        controls.refresh(s.clone(), Refresh { page: Some(PageResult::Readback), ..Default::default() });
        assert!(controls.apply(Page::Keyboard).is_some(), "failed write can be retried");
        s.written_zones[0] = true;
        controls.refresh(s, Refresh { page: Some(PageResult::Readback), ..Default::default() });
        assert!(!controls.pending(Page::Keyboard));
    }

    #[test]
    fn restoring_live_dynamic_effect_after_zone_edits_still_sends_the_effect() {
        let mut s = running();
        s.capabilities.extend(["kbd.zone1".into(), "kbd.effect".into()]);
        s.state.insert("kbd.effect".into(), Value::str("neon"));
        let mut controls = Controls::default();
        controls.refresh(s.clone(), Refresh::default());
        controls.edit("kbd.effect", Value::str("static"));
        controls.edit("kbd.zone1", Value::str("#abc123"));
        controls.edit("kbd.effect", Value::str("neon"));
        assert_eq!(
            controls.apply(Page::Keyboard),
            Some(Command::ApplyPage {
                profile: Some("daily".into()),
                settings: Settings::from([
                    ("kbd.zone1".into(), Value::str("#abc123")),
                    ("kbd.effect".into(), Value::str("neon")),
                ]),
            })
        );
        assert!(controls.refresh(s, Refresh { page: Some(PageResult::Stale), ..Default::default() }));
        assert!(!controls.pending(Page::Keyboard));
    }
}
