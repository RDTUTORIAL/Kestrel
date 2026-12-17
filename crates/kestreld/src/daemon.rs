// SPDX-License-Identifier: GPL-3.0-or-later
//! The daemon's state and behaviour, independent of D-Bus.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use kestrel_core::apply::{self, Report};
use kestrel_core::eco::eco_skip;
use kestrel_core::hwmap;
use kestrel_core::keys::{self, FAN_KEYS, Scope};
use kestrel_core::{Config, Mode, Rules, Settings, State, Value};
use kestrel_hw::Hw;
use tracing::{info, warn};

const OWN_WRITE_WINDOW: Duration = Duration::from_secs(1);

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    InvalidValue(String),
    NotFound(String),
    Failed(String),
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Debug)]
pub struct Hold {
    pub mode: Mode,
    pub reason: String,
    pub app_id: String,
    /// Unique bus name of the holder.
    pub owner: String,
}

struct Inner {
    config: Config,
    config_error: String,
    active_profile: String,
    modified: bool,
    on_ac: bool,
    /// Values the daemon last wrote, re-sent after resume and mode changes.
    live: Settings,
    /// Static colours saved alongside a dynamic effect, awaiting Static.
    deferred_zones: Settings,
    last_mode: Option<Mode>,
    own_write_at: Option<Instant>,
    own_written: Option<Mode>,
    holds: BTreeMap<u32, Hold>,
    next_cookie: u32,
    mode_before_holds: Option<Mode>,
    /// Cookies of holds that ended, waiting for `ProfileReleased` signals.
    pending_released: Vec<u32>,
}

pub struct Daemon {
    pub hw: Hw,
    config_path: PathBuf,
    state_path: PathBuf,
    inner: Mutex<Inner>,
}

/// What a `platform_profile` change led to.
#[derive(Debug, PartialEq, Eq)]
pub enum ModeEvent {
    Unchanged,
    Accepted(Mode),
    Skipped { to: Mode },
}

impl Daemon {
    pub fn new(hw: Hw, config_path: PathBuf, state_path: PathBuf) -> Self {
        Self {
            hw,
            config_path,
            state_path,
            inner: Mutex::new(Inner {
                config: Config::default(),
                config_error: String::new(),
                active_profile: String::new(),
                modified: false,
                on_ac: true,
                live: Settings::new(),
                deferred_zones: Settings::new(),
                last_mode: None,
                own_write_at: None,
                own_written: None,
                holds: BTreeMap::new(),
                next_cookie: 1,
                mode_before_holds: None,
                pending_released: Vec::new(),
            }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Loads the configuration, applies battery settings and the start profile.
    pub fn startup(&self) {
        let mut g = self.lock();
        match Config::load(&self.config_path) {
            Ok(Some(c)) => g.config = c,
            Ok(None) => {
                let mut c = Config::default();
                let mut profile = hwmap::capture(&self.hw);
                keys::normalize_profile_fans(&mut profile);
                c.profiles.insert("default".into(), profile);
                c.active = Some("default".into());
                info!("no configuration found; captured the current state as profile `default`");
                if let Err(e) = c.save(&self.config_path) {
                    warn!("could not write {}: {e}", self.config_path.display());
                }
                g.config = c;
            }
            Err(e) => {
                warn!("{e}");
                g.config_error = e;
            }
        }
        let state = State::load(&self.state_path);
        g.active_profile = state.last_profile.unwrap_or_default();
        g.on_ac = self.hw.on_ac().unwrap_or(true);
        g.last_mode = self.read_mode();

        if !self.hw.full_access() {
            if let Some(name) = g.config.active.clone() {
                let _ = self.apply_locked(&mut g, &name, false);
            }
            return;
        }
        let battery = g.config.battery_settings();
        log_report("battery", &apply::apply(&self.hw, &battery));

        let rule = if g.on_ac { g.config.rules.on_ac.clone() } else { g.config.rules.on_battery.clone() };
        if let Some(name) = rule.or_else(|| g.config.active.clone()) {
            let _ = self.apply_locked(&mut g, &name, false);
        } else if g.last_mode.is_some_and(Mode::automatic_fans_only) {
            self.reapply_fans(&mut g);
        }
    }

    fn read_mode(&self) -> Option<Mode> {
        hwmap::read(&self.hw, "mode").and_then(|v| v.as_str().and_then(Mode::from_name))
    }

    fn save_state(&self, g: &Inner) {
        let s = State {
            last_profile: (!g.active_profile.is_empty()).then(|| g.active_profile.clone()),
            modified: g.modified,
        };
        if let Err(e) = s.save(&self.state_path) {
            warn!("could not write {}: {e}", self.state_path.display());
        }
    }

    fn save_config(&self, g: &Inner) -> Result<()> {
        if !g.config_error.is_empty() {
            return Err(Error::Failed(format!(
                "the configuration file is invalid ({}); fix it and run `kestrelctl reload` first",
                g.config_error
            )));
        }
        g.config
            .save(&self.config_path)
            .map_err(|e| Error::Failed(format!("could not write {}: {e}", self.config_path.display())))
    }

    /// Apply the mode first. If the change fails, the mode still in effect
    /// determines whether a manual speed may be written.
    fn write_locked(&self, g: &mut Inner, mut settings: Settings) -> Report {
        let mut report = Report::new();
        if let Some(mode) = settings.remove("mode") {
            report = self.write_and_record(g, &Settings::from([("mode".into(), mode)]));
        }
        if self.read_mode().or(g.last_mode).is_some_and(Mode::automatic_fans_only) {
            for key in FAN_KEYS {
                // Never replay an old manual speed, even if returning to auto fails.
                g.live.remove(key);
                if settings.contains_key(key) || hwmap::supported(&self.hw, key) {
                    let requested = settings.insert(key.into(), Value::str("auto"));
                    // A fan-only profile or a failed mode switch can leave the
                    // requested speed unavailable in the running mode.
                    if requested.is_some_and(|v| v.as_str() != Some("auto")) {
                        report.insert(key.into(), "failed: current mode requires automatic fans".into());
                    }
                }
            }
        }
        // Keep an actual device error in preference to a policy error.
        for (key, outcome) in self.write_and_record(g, &settings) {
            if outcome != "ok" || !report.contains_key(&key) {
                report.insert(key, outcome);
            }
        }
        report
    }

    /// Writes settings and records what succeeded.
    fn write_and_record(&self, g: &mut Inner, settings: &Settings) -> Report {
        // Multicolour LED writes queue work that can switch the keyboard back
        // to Static *after* a dynamic effect has been sent. Keep inactive zone
        // colours in the daemon until a Static or zone-only edit uses them.
        let effect = settings.get("kbd.effect").and_then(Value::as_str);
        let zones = |key: &str| key.starts_with("kbd.zone");
        let mut writes = settings.clone();
        if effect.is_some_and(|name| name != "static") {
            writes.retain(|k, _| !zones(k));
        } else if effect == Some("static") || settings.keys().any(|k| zones(k)) {
            for (key, value) in &g.deferred_zones {
                writes.entry(key.clone()).or_insert_with(|| value.clone());
            }
        }
        let mut report = apply::apply(&self.hw, &writes);
        for (key, value) in settings.iter().filter(|(k, _)| zones(k) && !writes.contains_key(*k)) {
            let result = if !hwmap::supported(&self.hw, key) {
                "unsupported"
            } else if report.get("kbd.effect").is_some_and(|r| r == "ok") {
                g.deferred_zones.insert(key.clone(), value.clone());
                "ok"
            } else {
                "failed: keyboard effect was not applied"
            };
            report.insert(key.clone(), result.into());
        }
        g.deferred_zones.retain(|k, _| !writes.contains_key(k) || report[k] != "ok");
        for (k, v) in settings {
            if report.get(k).is_some_and(|r| r == "ok") {
                g.live.insert(k.clone(), v.clone());
                if k == "mode" {
                    g.last_mode = v.as_str().and_then(Mode::from_name);
                    g.own_write_at = Some(Instant::now());
                    g.own_written = g.last_mode;
                }
            }
        }
        report
    }

    fn apply_locked(&self, g: &mut Inner, name: &str, make_active: bool) -> Result<Report> {
        let mut profile = g
            .config
            .profiles
            .get(name)
            .cloned()
            .ok_or_else(|| Error::NotFound(format!("no profile named `{name}`")))?;
        if !self.hw.full_access() && !make_active {
            profile.retain(|key, _| key.starts_with("kbd."));
        }
        let report = self.write_locked(g, profile);
        log_report(&format!("profile {name}"), &report);
        g.active_profile = name.to_string();
        g.modified = !apply::all_ok(&report);
        if make_active && g.config.active.as_deref() != Some(name) {
            g.config.active = Some(name.to_string());
            if let Err(e) = self.save_config(g) {
                warn!("{e:?}");
            }
        }
        self.save_state(g);
        Ok(report)
    }

    pub fn apply_profile(&self, name: &str) -> Result<Report> {
        let mut g = self.lock();
        self.apply_locked(&mut g, name, true)
    }

    /// Capture the target without holding the daemon lock across a polkit prompt.
    pub fn write_context(&self) -> (String, Option<Mode>) {
        let g = self.lock();
        (g.active_profile.clone(), self.read_mode())
    }

    /// Live change. Profile keys mark the profile modified; battery keys are
    /// saved to the configuration.
    pub fn set(&self, settings: &Settings) -> Result<Report> {
        self.set_checked(settings, None)
    }

    pub fn set_checked(
        &self,
        settings: &Settings,
        expected: Option<(String, Option<Mode>)>,
    ) -> Result<Report> {
        let valid = keys::validate_settings(settings, None).map_err(Error::InvalidValue)?;
        if !self.hw.full_access() {
            for (key, value) in &valid {
                if !hwmap::supported(&self.hw, key)
                    || (key == "mode" && !matches!(value.as_str(), Some("balanced" | "turbo")))
                {
                    return Err(Error::InvalidValue(format!("unsupported on this model: {key}")));
                }
            }
        }
        let mut g = self.lock();
        let performance = valid.contains_key("mode") || FAN_KEYS.iter().any(|k| valid.contains_key(*k));
        if let Some((profile, mode)) = expected {
            if profile != g.active_profile || (performance && mode != self.read_mode()) {
                return Err(Error::Failed("profile or mode changed during authorization".into()));
            }
        }
        let report = if performance {
            let mode = valid
                .get("mode")
                .and_then(Value::as_str)
                .and_then(Mode::from_name)
                .or_else(|| self.read_mode())
                .or(g.last_mode);
            if mode.is_some_and(Mode::automatic_fans_only) {
                for key in FAN_KEYS {
                    if valid.get(key).is_some_and(|v| v.as_str() != Some("auto")) {
                        return Err(Error::InvalidValue(format!(
                            "`{key}` must be auto in Quiet or Eco mode"
                        )));
                    }
                }
            }
            self.write_locked(&mut g, valid.clone())
        } else {
            self.write_and_record(&mut g, &valid)
        };
        if valid.contains_key("mode") && report.get("mode").is_some_and(|r| r == "ok") {
            self.drop_holds(&mut g);
        }
        let mut config_changed = false;
        for (k, v) in &valid {
            let ok = report.get(k).is_some_and(|r| r == "ok");
            match keys::def(k).map(|d| d.scope) {
                Some(Scope::Global) if ok => {
                    g.config.set_battery(k, v.clone()).map_err(Error::InvalidValue)?;
                    config_changed = true;
                }
                Some(Scope::Profile) if ok => g.modified = true,
                _ => {}
            }
        }
        if config_changed {
            self.save_config(&g)?;
        }
        self.save_state(&g);
        Ok(report)
    }

    /// Current value of every supported key plus fan RPM.
    pub fn state(&self) -> Settings {
        let mut s: Settings = hwmap::capabilities(&self.hw)
            .into_iter()
            .filter_map(|k| hwmap::read(&self.hw, k).map(|v| (k.to_string(), v)))
            .collect();
        // The firmware cannot report the colours of inactive zones.
        for (k, v) in &self.lock().deferred_zones {
            if let Some(colour) = s.get_mut(k) {
                *colour = v.clone();
            }
        }
        s.extend(hwmap::fan_rpms(&self.hw));
        s
    }

    pub fn capabilities(&self) -> Vec<String> {
        let mut caps: Vec<_> = hwmap::capabilities(&self.hw).into_iter().map(String::from).collect();
        if !self.hw.full_access() {
            caps.push("limited".into());
        }
        caps
    }

    pub fn mode(&self) -> Option<Mode> {
        self.read_mode()
    }

    pub fn active_profile(&self) -> String {
        self.lock().active_profile.clone()
    }

    pub fn modified(&self) -> bool {
        self.lock().modified
    }

    pub fn on_ac(&self) -> bool {
        self.lock().on_ac
    }

    pub fn profiles(&self) -> Vec<String> {
        self.lock().config.profiles.keys().cloned().collect()
    }

    pub fn config_error(&self) -> String {
        self.lock().config_error.clone()
    }

    pub fn get_profile(&self, name: &str) -> Result<Settings> {
        self.lock()
            .config
            .profiles
            .get(name)
            .cloned()
            .ok_or_else(|| Error::NotFound(format!("no profile named `{name}`")))
    }

    pub fn put_profile(&self, name: &str, settings: &Settings) -> Result<()> {
        self.store_profile(&mut self.lock(), name, settings)
    }

    fn store_profile(&self, g: &mut Inner, name: &str, settings: &Settings) -> Result<()> {
        if name.is_empty() {
            return Err(Error::InvalidValue("profile name is empty".into()));
        }
        let valid = keys::validate_settings(settings, Some(Scope::Profile)).map_err(Error::InvalidValue)?;
        let previous = g.config.profiles.insert(name.to_string(), valid);
        if let Err(error) = self.save_config(g) {
            if let Some(original) = previous {
                g.config.profiles.insert(name.to_string(), original);
            } else {
                g.config.profiles.remove(name);
            }
            return Err(error);
        }
        Ok(())
    }

    pub fn create_profile(&self, name: &str) -> Result<()> {
        if !kestrel_core::config::valid_new_profile_name(name) {
            return Err(Error::InvalidValue("invalid profile name".into()));
        }
        let mut g = self.lock();
        if g.config.profiles.contains_key(name) {
            return Err(Error::InvalidValue("profile already exists".into()));
        }
        self.capture_profile(&mut g, name)
    }

    pub fn save_profile(&self, name: &str) -> Result<()> {
        self.capture_profile(&mut self.lock(), name)
    }

    /// Capture and publish one consistent snapshot while holding the settings lock.
    fn capture_profile(&self, g: &mut Inner, name: &str) -> Result<()> {
        let mut snapshot = hwmap::capture(&self.hw);
        for (k, v) in &g.live {
            if k.starts_with("kbd.zone") && hwmap::supported(&self.hw, k) {
                snapshot.insert(k.clone(), v.clone());
            }
        }
        // Saving on a limited laptop must not erase fields it cannot capture.
        if !self.hw.full_access() {
            if let Some(stored) = g.config.profiles.get(name) {
                for (key, value) in stored {
                    snapshot.entry(key.clone()).or_insert_with(|| value.clone());
                }
            }
        }
        self.store_profile(g, name, &snapshot)?;
        g.active_profile = name.to_string();
        g.modified = false;
        self.save_state(g);
        Ok(())
    }

    pub fn delete_profile(&self, name: &str) -> Result<()> {
        let mut g = self.lock();
        if !g.config.profiles.contains_key(name) {
            return Err(Error::NotFound(format!("no profile named `{name}`")));
        }
        let r = &g.config.rules;
        if g.config.active.as_deref() == Some(name)
            || r.on_ac.as_deref() == Some(name)
            || r.on_battery.as_deref() == Some(name)
        {
            return Err(Error::InvalidValue(format!(
                "profile `{name}` is in use as the active profile or by a rule"
            )));
        }
        g.config.profiles.remove(name);
        self.save_config(&g)
    }

    pub fn rules(&self) -> (Rules, Option<String>) {
        let g = self.lock();
        (g.config.rules.clone(), g.config.active.clone())
    }

    /// Each argument is `None` to keep, `Some(None)` to clear, `Some(Some(x))` to set.
    pub fn set_rules(
        &self,
        on_ac: Option<Option<String>>,
        on_battery: Option<Option<String>>,
        skip_eco_on_ac: Option<bool>,
        active: Option<String>,
    ) -> Result<()> {
        let mut g = self.lock();
        if !self.hw.full_access() {
            return Err(Error::InvalidValue("power rules unavailable on limited models".into()));
        }
        let mut c = g.config.clone();
        if let Some(v) = on_ac {
            c.rules.on_ac = v;
        }
        if let Some(v) = on_battery {
            c.rules.on_battery = v;
        }
        if let Some(v) = skip_eco_on_ac {
            c.rules.skip_eco_on_ac = v;
        }
        if let Some(v) = active {
            c.active = Some(v);
        }
        c.validate().map_err(Error::InvalidValue)?;
        g.config = c;
        self.save_config(&g)
    }

    pub fn calibrate(&self, start: bool) -> Result<()> {
        let _g = self.lock();
        let r = hwmap::calibrate(&self.hw, start);
        match apply::outcome(&r).as_str() {
            "ok" => Ok(()),
            other => Err(Error::Failed(format!("battery calibration: {other}"))),
        }
    }

    /// Re-reads the configuration; keeps the old one if the file is invalid.
    pub fn reload(&self) -> Result<()> {
        let mut g = self.lock();
        match Config::load(&self.config_path) {
            Ok(Some(c)) => {
                g.config = c;
                g.config_error.clear();
                Ok(())
            }
            Ok(None) => Err(Error::NotFound(format!("{} does not exist", self.config_path.display()))),
            Err(e) => {
                warn!("{e}");
                g.config_error = e.clone();
                Err(Error::InvalidValue(e))
            }
        }
    }

    /// Called by the AC watcher. Returns true if the state changed.
    pub fn ac_changed(&self, on_ac: bool) -> bool {
        if !self.hw.full_access() {
            return false;
        }
        let mut g = self.lock();
        if g.on_ac == on_ac {
            return false;
        }
        g.on_ac = on_ac;
        info!("charger {}", if on_ac { "connected" } else { "disconnected" });
        let rule = if on_ac { g.config.rules.on_ac.clone() } else { g.config.rules.on_battery.clone() };
        if let Some(name) = rule {
            let _ = self.apply_locked(&mut g, &name, false);
        }
        true
    }

    /// Called by the `platform_profile` watcher with the file's new value.
    pub fn platform_profile_changed(&self, value: &str) -> ModeEvent {
        let Some(new) = Mode::from_platform(value) else { return ModeEvent::Unchanged };
        let mut g = self.lock();
        // A stale value: the watcher will send the current one.
        if self.hw.read(kestrel_hw::PLATFORM_PROFILE).is_ok_and(|cur| cur != value) {
            return ModeEvent::Unchanged;
        }
        if g.last_mode == Some(new) {
            return ModeEvent::Unchanged;
        }
        let own =
            g.own_write_at.is_some_and(|t| t.elapsed() < OWN_WRITE_WINDOW) && g.own_written == Some(new);
        let prev = g.last_mode;
        g.last_mode = Some(new);
        let on_ac = self.hw.on_ac().unwrap_or(g.on_ac);
        if let Some(to) = eco_skip(prev, new, on_ac, g.config.rules.skip_eco_on_ac, own) {
            info!("mode key reached eco on AC; skipping to {}", to.name());
            let mut s = Settings::new();
            s.insert("mode".into(), Value::str(to.name()));
            let report = self.write_locked(&mut g, s);
            log_report("skip eco", &report);
            if report.get("mode").is_some_and(|outcome| outcome == "ok") {
                g.modified = true;
                self.save_state(&g);
                self.drop_holds(&mut g);
                return ModeEvent::Skipped { to };
            }
            // Quiet was unavailable. Record the actual Eco selection below.
        }
        if !own {
            // An intervening change invalidates our write even inside the
            // notification window. A quick return must reset fans again.
            g.own_written = None;
            g.modified = true;
            g.live.insert("mode".into(), Value::str(new.name()));
            if let Some(r) = hwmap::write_epp(&self.hw, new) {
                if r.is_err() {
                    warn!("could not set the CPU energy preference for {}", new.name());
                }
            }
            self.reapply_fans(&mut g);
            self.save_state(&g);
        }
        self.drop_holds(&mut g);
        ModeEvent::Accepted(new)
    }

    fn reapply_fans(&self, g: &mut Inner) {
        // In restricted modes write_locked supplies Auto. A cached speed
        // from the previous mode is not a new manual request.
        let fans: Settings = FAN_KEYS
            .iter()
            .filter(|_| !g.last_mode.is_some_and(Mode::automatic_fans_only))
            .filter_map(|k| g.live.get(*k).map(|v| (k.to_string(), v.clone())))
            .filter(|(_, v)| v.as_str() != Some("auto"))
            .collect();
        log_report("fans after mode change", &self.write_locked(g, fans));
    }

    /// After resume: the driver restores lighting; restore mode, EPP and fans.
    pub fn resumed(&self) {
        if !self.hw.full_access() {
            return;
        }
        let mut g = self.lock();
        let s: Settings = std::iter::once("mode")
            .chain(FAN_KEYS)
            .filter_map(|k| g.live.get(k).map(|v| (k.to_string(), v.clone())))
            .collect();
        log_report("resume", &self.write_locked(&mut g, s));
    }

    // power-profiles-daemon compatibility

    pub fn ppd_profile(&self) -> &'static str {
        self.read_mode().map(Mode::ppd).unwrap_or("balanced")
    }

    pub fn ppd_profiles(&self) -> Vec<&'static str> {
        let choices = self.hw.read(kestrel_hw::PLATFORM_PROFILE_CHOICES).unwrap_or_default();
        let has = |m: Mode| choices.split_whitespace().any(|c| c == m.platform());
        let mut out = Vec::new();
        if has(Mode::Eco) || has(Mode::Quiet) {
            out.push("power-saver");
        }
        if has(Mode::Balanced) {
            out.push("balanced");
        }
        if has(Mode::Performance) || has(Mode::Turbo) {
            out.push("performance");
        }
        out
    }

    pub fn ppd_set(&self, profile: &str) -> Result<()> {
        let mode = Mode::from_ppd(profile)
            .ok_or_else(|| Error::InvalidValue(format!("unknown profile `{profile}`")))?;
        let mut s = Settings::new();
        s.insert("mode".into(), Value::str(mode.name()));
        let r = self.set(&s)?;
        if r.get("mode").is_some_and(|v| v == "ok") { Ok(()) } else { Err(Error::Failed(format!("{r:?}"))) }
    }

    pub fn hold(&self, profile: &str, reason: &str, app_id: &str, owner: &str) -> Result<u32> {
        let mode = Mode::from_ppd(profile).filter(|_| profile != "balanced").ok_or_else(|| {
            Error::InvalidValue(format!("only power-saver or performance can be held, not `{profile}`"))
        })?;
        let mut g = self.lock();
        let before = g.last_mode;
        let mut s = Settings::new();
        s.insert("mode".into(), Value::str(mode.name()));
        let report = self.write_locked(&mut g, s);
        let outcome = report.get("mode").cloned().unwrap_or_default();
        if outcome != "ok" {
            return Err(Error::Failed(format!("cannot hold {profile}: {outcome}")));
        }
        if g.holds.is_empty() {
            g.mode_before_holds = before;
        }
        let cookie = g.next_cookie;
        g.next_cookie += 1;
        g.holds
            .insert(cookie, Hold { mode, reason: reason.into(), app_id: app_id.into(), owner: owner.into() });
        Ok(cookie)
    }

    /// Returns false if the cookie is unknown.
    pub fn release(&self, cookie: u32) -> bool {
        let mut g = self.lock();
        if !g.holds.contains_key(&cookie) {
            return false;
        }
        self.remove_holds(&mut g, &[cookie]);
        true
    }

    /// Ends every hold of a bus name that went away. Returns true if any ended.
    pub fn release_owner(&self, owner: &str) -> bool {
        let mut g = self.lock();
        let cookies: Vec<u32> = g.holds.iter().filter(|(_, h)| h.owner == owner).map(|(c, _)| *c).collect();
        if cookies.is_empty() {
            return false;
        }
        self.remove_holds(&mut g, &cookies);
        true
    }

    /// Removes holds, then applies the strongest remaining hold or the mode from before the first one.
    fn remove_holds(&self, g: &mut Inner, cookies: &[u32]) {
        for c in cookies {
            if g.holds.remove(c).is_some() {
                g.pending_released.push(*c);
            }
        }
        let next = match g.holds.values().last() {
            Some(h) => Some(h.mode),
            None => g.mode_before_holds.take(),
        };
        if let Some(m) = next {
            let mut s = Settings::new();
            s.insert("mode".into(), Value::str(m.name()));
            self.write_locked(g, s);
        }
    }

    /// A user mode change ends all holds without restoring anything.
    fn drop_holds(&self, g: &mut Inner) {
        let cookies: Vec<u32> = g.holds.keys().copied().collect();
        g.pending_released.extend(cookies);
        g.holds.clear();
        g.mode_before_holds = None;
    }

    /// Cookies of holds that ended since the last call.
    pub fn take_released(&self) -> Vec<u32> {
        std::mem::take(&mut self.lock().pending_released)
    }

    pub fn holds(&self) -> Vec<Hold> {
        self.lock().holds.values().cloned().collect()
    }
}

fn log_report(what: &str, report: &Report) {
    for (k, v) in report {
        if v != "ok" {
            warn!("{what}: {k}: {v}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kestrel_hw::PLATFORM_PROFILE;
    use kestrel_hw::fake::FakeSysfs;

    struct T {
        f: FakeSysfs,
        d: Daemon,
        _dir: tempfile::TempDir,
    }

    fn setup(config: Option<&str>) -> T {
        let f = FakeSysfs::new();
        let dir = tempfile::tempdir().unwrap();
        let cp = dir.path().join("kestrel.toml");
        if let Some(c) = config {
            std::fs::write(&cp, c).unwrap();
        }
        let d = Daemon::new(f.hw(), cp, dir.path().join("state.toml"));
        d.startup();
        T { f, d, _dir: dir }
    }

    fn one(k: &str, v: Value) -> Settings {
        let mut s = Settings::new();
        s.insert(k.into(), v);
        s
    }

    const CFG: &str = r##"
active = "daily"
[rules]
on_ac = "gaming"
on_battery = "daily"
[battery]
charge_limit = 80
[profiles.daily]
mode = "balanced"
"fan.cpu" = "auto"
[profiles.gaming]
mode = "turbo"
"fan.cpu" = 60
"##;

    #[test]
    fn first_start_captures_default() {
        let t = setup(None);
        assert_eq!(t.d.profiles(), vec!["default"]);
        assert_eq!(t.d.active_profile(), "default");
        let text = std::fs::read_to_string(t._dir.path().join("kestrel.toml")).unwrap();
        assert!(text.contains("[profiles.default]"), "{text}");
    }

    #[test]
    fn start_applies_battery_and_ac_rule() {
        let t = setup(Some(CFG));
        assert_eq!(t.f.get("sys/class/power_supply/BAT1/charge_control_end_threshold"), "80");
        assert_eq!(t.f.get(PLATFORM_PROFILE), "performance");
        assert_eq!(t.d.active_profile(), "gaming");
        assert_eq!(t.f.get("sys/class/hwmon/hwmon4/pwm1"), "153");
    }

    #[test]
    fn ac_change_applies_rule_once() {
        let t = setup(Some(CFG));
        assert!(t.d.ac_changed(false));
        assert_eq!(t.f.get(PLATFORM_PROFILE), "balanced");
        assert_eq!(t.d.active_profile(), "daily");
        assert!(!t.d.ac_changed(false));
    }

    #[test]
    fn live_set_marks_modified_and_saves_battery() {
        let t = setup(Some(CFG));
        let r = t.d.set(&one("kbd.zone1", Value::str("#00ff00"))).unwrap();
        assert_eq!(r["kbd.zone1"], "ok");
        assert!(t.d.modified());
        t.d.set(&one("battery.usb_floor", Value::Int(20))).unwrap();
        let text = std::fs::read_to_string(t._dir.path().join("kestrel.toml")).unwrap();
        assert!(text.contains("usb_floor = 20"), "{text}");
        assert_eq!(
            t.d.set(&one("kbd.speed", Value::Int(12))),
            Err(Error::InvalidValue("`kbd.speed` must be 1-9, got `12`".into()))
        );
    }

    #[test]
    fn dynamic_profile_defers_zone_writes_until_static() {
        let t = setup(Some(CFG));
        let path = "sys/class/leds/kestrel::kbd_zone2/multi_intensity";
        let mut profile = one("kbd.effect", Value::str("neon"));
        profile.insert("kbd.zone2".into(), Value::str("#00ff80"));
        t.d.put_profile("lights", &profile).unwrap();
        let report = t.d.apply_profile("lights").unwrap();
        assert!(apply::all_ok(&report));
        assert_eq!(t.f.get(path), "0 0 0", "a queued zone write would reset Neon");
        assert_eq!(t.d.state()["kbd.zone2"], profile["kbd.zone2"]);
        t.d.save_profile("copy").unwrap();
        assert_eq!(t.d.get_profile("copy").unwrap()["kbd.zone2"], profile["kbd.zone2"]);
        t.d.set(&one("kbd.effect", Value::str("static"))).unwrap();
        assert_eq!(t.f.get(path), "0 255 128");
        t.d.set(&one("kbd.zone2", Value::str("#111111"))).unwrap();
        assert_eq!(t.d.state()["kbd.zone2"], Value::str("#111111"));
    }

    #[test]
    fn new_profile_never_replaces_a_name_or_leaves_failed_creations_in_memory() {
        let t = setup(Some(CFG));
        let before = t.d.get_profile("daily").unwrap();
        for name in ["", " ", " bad", "two\nlines", "daily"] {
            assert!(t.d.create_profile(name).is_err());
        }
        assert_eq!(t.d.get_profile("daily").unwrap(), before);
        assert_eq!(t.d.active_profile(), "gaming");
        t.d.create_profile("studio").unwrap();
        assert_eq!(t.d.active_profile(), "studio");
        assert!(t.d.create_profile("studio").is_err());
        t.d.save_profile("studio").unwrap();
        let broken = setup(Some("[broken"));
        assert!(broken.d.create_profile("studio").is_err());
        assert!(broken.d.get_profile("studio").is_err());
    }

    #[test]
    fn apply_profile_sets_active_and_save_keeps_zones() {
        let t = setup(Some(CFG));
        t.d.apply_profile("daily").unwrap();
        assert_eq!(t.d.rules().1.as_deref(), Some("daily"));
        t.d.set(&one("kbd.zone2", Value::str("#123456"))).unwrap();
        t.d.save_profile("mine").unwrap();
        let p = t.d.get_profile("mine").unwrap();
        assert_eq!(p["kbd.zone2"], Value::str("#123456"));
        assert!(!t.d.modified());
        assert!(t.d.delete_profile("gaming").is_err(), "in use by on_ac");
        t.d.delete_profile("mine").unwrap();
        assert!(matches!(t.d.get_profile("mine"), Err(Error::NotFound(_))));
    }

    const CPU_ENABLE: &str = "sys/class/hwmon/hwmon4/pwm1_enable";
    const GPU_ENABLE: &str = "sys/class/hwmon/hwmon4/pwm2_enable";

    fn assert_automatic(f: &FakeSysfs) {
        assert_eq!(f.get(CPU_ENABLE), "2");
        assert_eq!(f.get(GPU_ENABLE), "2");
    }

    #[test]
    fn quiet_and_eco_force_both_fans_to_auto_and_restore_auto_on_resume() {
        for mode in ["quiet", "eco"] {
            let t = setup(Some(CFG));
            t.d.set(&one("fan.gpu", Value::str("max"))).unwrap();
            let report = t.d.set(&one("mode", Value::str(mode))).unwrap();
            assert_automatic(&t.f);
            assert_eq!(report["fan.cpu"], "ok");
            assert_eq!(report["fan.gpu"], "ok");

            t.f.set(CPU_ENABLE, "1");
            t.f.set(GPU_ENABLE, "1");
            t.d.resumed();
            assert_automatic(&t.f);
        }
    }

    #[test]
    fn direct_fan_edits_use_requested_or_actual_mode() {
        let t = setup(Some(CFG));
        let mut s = one("mode", Value::str("quiet"));
        s.insert("fan.cpu".into(), Value::Int(50));
        assert!(matches!(t.d.set(&s), Err(Error::InvalidValue(_))));
        assert_eq!(t.f.get(PLATFORM_PROFILE), "performance");

        // A mode change can precede the watcher event.
        t.f.set(PLATFORM_PROFILE, "low-power");
        assert!(matches!(t.d.set(&one("fan.gpu", Value::str("max"))), Err(Error::InvalidValue(_))));
        assert_eq!(t.f.get(GPU_ENABLE), "2");
        t.d.set(&one("fan.cpu", Value::str("auto"))).unwrap();
        assert_automatic(&t.f);

        s.insert("mode".into(), Value::str("balanced"));
        s.insert("fan.gpu".into(), Value::str("max"));
        assert!(apply::all_ok(&t.d.set(&s).unwrap()));
        assert_eq!(t.f.get(CPU_ENABLE), "1");
        assert_eq!(t.f.get(GPU_ENABLE), "1");
    }

    #[test]
    fn failed_mode_change_cannot_unlock_manual_fans() {
        let t = setup(Some(CFG));
        t.d.set(&one("mode", Value::str("quiet"))).unwrap();
        t.f.set(kestrel_hw::PLATFORM_PROFILE_CHOICES, "low-power quiet");
        let mut s = one("mode", Value::str("balanced"));
        s.insert("fan.cpu".into(), Value::Int(80));
        s.insert("kbd.speed".into(), Value::Int(2));
        let report = t.d.set(&s).unwrap();
        assert_eq!(report["mode"], "unsupported");
        assert!(report["fan.cpu"].starts_with("failed: "), "{report:?}");
        assert_eq!(report["kbd.speed"], "ok");
        assert_automatic(&t.f);
    }

    #[test]
    fn old_profiles_use_automatic_fans_in_restricted_modes() {
        let t = setup(Some(&CFG.replace("turbo", "eco")));
        assert!(t.d.config_error().is_empty());
        assert_eq!(t.d.get_profile("gaming").unwrap()["fan.cpu"], Value::str("auto"));
        assert_automatic(&t.f);

        t.d.put_profile("fans", &one("fan.gpu", Value::str("max"))).unwrap();
        let report = t.d.apply_profile("fans").unwrap();
        assert!(report["fan.gpu"].starts_with("failed: "), "{report:?}");
        assert!(t.d.modified());
        assert_automatic(&t.f);
        t.d.set(&one("mode", Value::str("balanced"))).unwrap();
        let report = t.d.apply_profile("fans").unwrap();
        assert_eq!(report["fan.gpu"], "ok");
        assert!(!t.d.modified());
        assert_eq!(t.f.get(GPU_ENABLE), "1");
    }

    #[test]
    fn performance_write_does_not_follow_a_profile_or_mode_change_during_authorization() {
        let t = setup(Some(CFG));
        let fan = one("fan.cpu", Value::str("max"));
        let expected = t.d.write_context();
        t.d.put_profile("other", &one("mode", Value::str("turbo"))).unwrap();
        t.d.apply_profile("other").unwrap();
        assert!(matches!(t.d.set_checked(&fan, Some(expected)), Err(Error::Failed(_))));
        assert_eq!(t.f.get("sys/class/hwmon/hwmon4/pwm1"), "153");

        let expected = t.d.write_context();
        t.f.set(PLATFORM_PROFILE, "balanced");
        assert!(matches!(t.d.set_checked(&fan, Some(expected)), Err(Error::Failed(_))));
        assert_eq!(t.f.get("sys/class/hwmon/hwmon4/pwm1"), "153");
    }

    #[test]
    fn lighting_targets_the_profile_but_is_independent_of_performance_mode() {
        let t = setup(Some(CFG));
        let lights = one("kbd.effect", Value::str("wave"));
        let expected = t.d.write_context();
        t.f.set(PLATFORM_PROFILE, "balanced");
        assert!(t.d.set_checked(&lights, Some(expected.clone())).is_ok());
        t.d.apply_profile("daily").unwrap();
        assert!(matches!(t.d.set_checked(&lights, Some(expected)), Err(Error::Failed(_))));
    }

    #[test]
    fn a_partial_profile_apply_is_marked_modified() {
        let t = setup(Some(CFG));
        t.d.set(&one("mode", Value::str("quiet"))).unwrap();
        t.f.set(kestrel_hw::PLATFORM_PROFILE_CHOICES, "low-power quiet");
        let report = t.d.apply_profile("gaming").unwrap();
        assert_eq!(report["mode"], "unsupported");
        assert!(report["fan.cpu"].starts_with("failed: "), "{report:?}");
        assert_automatic(&t.f);
        assert!(t.d.modified());
        assert!(State::load(&t.d.state_path).modified);
    }

    #[test]
    fn automatic_fan_errors_do_not_restore_a_stale_manual_speed() {
        let t = setup(Some(CFG));
        let path = t.f.root().join(CPU_ENABLE);
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        t.f.set(GPU_ENABLE, "1");
        let report = t.d.set(&one("mode", Value::str("quiet"))).unwrap();
        assert!(report["fan.cpu"].starts_with("failed: "), "{report:?}");
        assert_eq!(t.f.get(GPU_ENABLE), "2");
        std::fs::remove_dir(&path).unwrap();
        std::fs::write(&path, "2").unwrap();
        t.f.set(PLATFORM_PROFILE, "balanced");
        assert_eq!(t.d.platform_profile_changed("balanced"), ModeEvent::Accepted(Mode::Balanced));
        t.d.resumed();
        assert_automatic(&t.f);
    }

    #[test]
    fn quick_external_return_to_quiet_is_not_a_daemon_write() {
        let t = setup(Some(CFG));
        t.d.ppd_set("power-saver").unwrap();
        t.f.set(PLATFORM_PROFILE, "balanced");
        t.d.platform_profile_changed("balanced");
        t.d.set(&one("fan.gpu", Value::Int(80))).unwrap();
        t.f.set(PLATFORM_PROFILE, "quiet");
        t.d.platform_profile_changed("quiet");
        assert_automatic(&t.f);
        t.d.resumed();
        assert_eq!(t.f.get(PLATFORM_PROFILE), "quiet");
    }

    #[test]
    fn first_start_in_quiet_captures_automatic_fans() {
        let f = FakeSysfs::new();
        f.set(PLATFORM_PROFILE, "quiet");
        f.set(CPU_ENABLE, "1");
        let dir = tempfile::tempdir().unwrap();
        let d = Daemon::new(f.hw(), dir.path().join("kestrel.toml"), dir.path().join("state.toml"));
        d.startup();
        assert_automatic(&f);
        assert_eq!(d.get_profile("default").unwrap()["fan.cpu"], Value::str("auto"));

        f.set(GPU_ENABLE, "1");
        d.save_profile("saved").unwrap();
        assert_eq!(d.get_profile("saved").unwrap()["fan.gpu"], Value::str("auto"));
    }

    #[test]
    fn external_quiet_switches_only_supported_fans_to_auto() {
        let t = setup(Some(CFG));
        std::fs::remove_file(t.f.root().join("sys/class/hwmon/hwmon4/pwm2")).unwrap();
        t.f.set(PLATFORM_PROFILE, "quiet");
        assert_eq!(t.d.platform_profile_changed("quiet"), ModeEvent::Accepted(Mode::Quiet));
        assert_eq!(t.f.get(CPU_ENABLE), "2");
        let report = t.d.set(&one("mode", Value::str("eco"))).unwrap();
        assert!(!report.contains_key("fan.gpu"));
        assert_eq!(report["fan.cpu"], "ok");
    }

    #[test]
    fn mode_key_keeps_eco_if_quiet_is_unavailable() {
        let t = setup(Some(CFG));
        t.f.set(kestrel_hw::PLATFORM_PROFILE_CHOICES, "performance low-power");
        t.f.set(PLATFORM_PROFILE, "low-power");
        assert_eq!(t.d.platform_profile_changed("low-power"), ModeEvent::Accepted(Mode::Eco));
        assert!(t.d.modified());
        t.d.resumed();
        assert_eq!(t.f.get(PLATFORM_PROFILE), "low-power");
        assert_automatic(&t.f);
    }

    #[test]
    fn mode_key_skips_eco_on_ac_only() {
        let t = setup(Some(CFG)); // on AC, turbo applied by rule
        std::thread::sleep(OWN_WRITE_WINDOW);
        t.f.set(PLATFORM_PROFILE, "low-power");
        assert_eq!(t.d.platform_profile_changed("low-power"), ModeEvent::Skipped { to: Mode::Quiet });
        assert_eq!(t.f.get(PLATFORM_PROFILE), "quiet");
        assert!(t.d.modified());
        assert!(State::load(&t.d.state_path).modified);
        // quiet after our own write is not a new change
        assert_eq!(t.d.platform_profile_changed("quiet"), ModeEvent::Unchanged);
        assert_automatic(&t.f);

        t.f.set("sys/class/power_supply/ACAD/online", "0");
        t.d.ac_changed(false);
        std::thread::sleep(OWN_WRITE_WINDOW);
        t.f.set(PLATFORM_PROFILE, "performance");
        assert_eq!(t.d.platform_profile_changed("performance"), ModeEvent::Accepted(Mode::Turbo));
        assert!(t.d.modified());
        t.d.set(&one("fan.gpu", Value::str("max"))).unwrap();
        t.f.set(PLATFORM_PROFILE, "low-power");
        assert_eq!(t.d.platform_profile_changed("low-power"), ModeEvent::Accepted(Mode::Eco));
        assert_automatic(&t.f);
        assert_eq!(t.f.get("sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference"), "power");
    }

    #[test]
    fn invalid_config_is_reported_and_old_one_kept() {
        let t = setup(Some(CFG));
        std::fs::write(t._dir.path().join("kestrel.toml"), "mode = = 1").unwrap();
        assert!(matches!(t.d.reload(), Err(Error::InvalidValue(_))));
        assert!(t.d.config_error().contains("line 1"));
        assert_eq!(t.d.profiles(), vec!["daily", "gaming"]);
    }

    #[test]
    fn rules_are_validated() {
        let t = setup(Some(CFG));
        assert!(t.d.set_rules(Some(Some("nope".into())), None, None, None).is_err());
        t.d.set_rules(Some(None), None, Some(false), None).unwrap();
        let (r, _) = t.d.rules();
        assert_eq!(r.on_ac, None);
        assert!(!r.skip_eco_on_ac);
    }

    #[test]
    fn ppd_compat_and_holds() {
        let t = setup(Some(CFG));
        assert_eq!(t.d.ppd_profile(), "performance");
        assert_eq!(t.d.ppd_profiles(), vec!["power-saver", "balanced", "performance"]);
        t.d.ppd_set("power-saver").unwrap();
        assert_eq!(t.f.get(PLATFORM_PROFILE), "quiet");
        let c = t.d.hold("performance", "game", "test", ":1.5").unwrap();
        assert_eq!(t.f.get(PLATFORM_PROFILE), "performance");
        assert_eq!(t.d.holds().len(), 1);
        assert!(t.d.release(c));
        assert_eq!(t.f.get(PLATFORM_PROFILE), "quiet");
        assert!(!t.d.release(c));
        assert!(t.d.hold("balanced", "", "", ":1.5").is_err());
    }

    #[test]
    fn mode_key_reads_ac_fresh() {
        let t = setup(Some(CFG)); // on AC, turbo applied
        std::thread::sleep(OWN_WRITE_WINDOW);
        t.f.set("sys/class/power_supply/ACAD/online", "0");
        t.f.set(PLATFORM_PROFILE, "low-power");
        assert_eq!(t.d.platform_profile_changed("low-power"), ModeEvent::Accepted(Mode::Eco));
    }

    #[test]
    fn stale_mode_event_is_ignored() {
        let t = setup(Some(CFG));
        std::thread::sleep(OWN_WRITE_WINDOW);
        assert_eq!(t.d.platform_profile_changed("low-power"), ModeEvent::Unchanged);
    }

    #[test]
    fn invalid_config_is_never_overwritten() {
        let t = setup(Some(CFG));
        let path = t._dir.path().join("kestrel.toml");
        std::fs::write(&path, "mode = = 1").unwrap();
        assert!(t.d.reload().is_err());
        assert!(matches!(t.d.set(&one("battery.charge_limit", Value::Int(80))), Err(Error::Failed(_))));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "mode = = 1");
        std::fs::write(&path, CFG).unwrap();
        t.d.reload().unwrap();
        t.d.put_profile("x", &one("mode", Value::str("quiet"))).unwrap();
    }

    #[test]
    fn hold_fails_without_the_mode() {
        let t = setup(Some(CFG));
        t.f.set(kestrel_hw::PLATFORM_PROFILE_CHOICES, "low-power quiet balanced");
        assert!(t.d.hold("performance", "g", "a", ":1.5").is_err());
        assert!(t.d.holds().is_empty());
    }

    #[test]
    fn user_mode_change_drops_holds() {
        let t = setup(Some(CFG));
        t.d.ppd_set("balanced").unwrap();
        let c = t.d.hold("performance", "g", "a", ":1.5").unwrap();
        t.d.set(&one("mode", Value::str("balanced"))).unwrap();
        assert!(t.d.holds().is_empty());
        assert_eq!(t.d.take_released(), vec![c]);
        assert!(t.d.take_released().is_empty());
        assert_eq!(t.f.get(PLATFORM_PROFILE), "balanced");
        assert!(!t.d.release(c));
    }

    #[test]
    fn release_owner_restores_when_none_remain() {
        let t = setup(Some(CFG));
        t.d.ppd_set("power-saver").unwrap();
        let a = t.d.hold("performance", "g", "a", ":1.5").unwrap();
        let b = t.d.hold("performance", "g", "a", ":1.6").unwrap();
        assert!(!t.d.release_owner(":1.9"));
        assert!(t.d.release_owner(":1.5"));
        assert_eq!(t.d.take_released(), vec![a]);
        assert_eq!(t.d.holds().len(), 1);
        assert_eq!(t.f.get(PLATFORM_PROFILE), "performance");
        assert!(t.d.release_owner(":1.6"));
        assert_eq!(t.d.take_released(), vec![b]);
        assert_eq!(t.f.get(PLATFORM_PROFILE), "quiet");
    }

    #[test]
    fn resume_rewrites_mode_and_fans() {
        let t = setup(Some(CFG));
        t.f.set(PLATFORM_PROFILE, "balanced");
        t.f.set("sys/class/hwmon/hwmon4/pwm1_enable", "2");
        t.d.resumed();
        assert_eq!(t.f.get(PLATFORM_PROFILE), "performance");
        assert_eq!(t.f.get("sys/class/hwmon/hwmon4/pwm1_enable"), "1");
    }
}
