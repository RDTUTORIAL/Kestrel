// SPDX-License-Identifier: GPL-3.0-or-later
//! The D-Bus side of the app. A background thread owns the connection to
//! kestreld: it takes commands from the UI, sends back snapshots and errors,
//! and reconnects when the daemon goes away.

use std::collections::HashMap;
use std::time::Duration;

use futures_util::{FutureExt, StreamExt};
use kestrel_client::{DaemonProxy, PATH, SERVICE, from_dbus, to_dbus};
use kestrel_core::{Settings, Value};
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep, sleep_until};
use zbus::Connection;
use zbus::zvariant::Value as ZValue;

use crate::snapshot::{RuleView, Snapshot};

/// Manual fan slider edits are sent once input has paused this long.
pub const DEBOUNCE: Duration = Duration::from_millis(150);

const RETRY: Duration = Duration::from_secs(3);

/// Which bus to find kestreld on.
#[derive(Clone, Debug)]
pub enum Bus {
    System,
    /// A private bus, for tests.
    Address(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct PerformanceWrite {
    pub profile: String,
    pub revision: u64,
    pub settings: Settings,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Send now.
    Set(PerformanceWrite),
    /// Send after `DEBOUNCE` without further edits; later values replace earlier ones.
    SetSoon(PerformanceWrite),
    /// Only profile-scoped settings require checking the active profile.
    ApplyPage {
        profile: Option<String>,
        settings: Settings,
    },
    ApplyProfile(String),
    CreateProfile(String),
    SaveProfile(String),
    DeleteProfile(String),
    /// Rule name to new value: a profile name ("" for none) or a boolean.
    SetRule(String, RuleValue),
    Calibrate(bool),
    /// Try to connect again now.
    Retry,
    Refresh,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RuleValue {
    Name(String),
    Flag(bool),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PageResult {
    Readback,
    Stale,
    BatteryFailed,
}

/// A single read can acknowledge both a page and the latest performance change.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Refresh {
    pub page: Option<PageResult>,
    pub performance: Option<u64>,
    pub stale: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Snapshot(Box<Snapshot>, Refresh),
    /// kestreld cannot be reached; the text says why.
    Disconnected(String),
    /// A setting was not applied: key and the daemon's report.
    SettingFailed(String, String),
    /// A call was refused: the short error name and the daemon's message.
    Failed(String, String),
}

/// Collects edits until input pauses.
#[derive(Debug, Default)]
pub struct Debouncer {
    pending: Option<PerformanceWrite>,
    deadline: Option<Instant>,
}

impl Debouncer {
    /// Merge only positions for the same profile. Returns true if an old edit was dropped.
    pub fn add(&mut self, mut write: PerformanceWrite, now: Instant) -> bool {
        let mut stale = false;
        if let Some(mut previous) = self.pending.take() {
            if previous.profile == write.profile {
                previous.settings.append(&mut write.settings);
                write.settings = previous.settings;
            } else {
                stale = true;
            }
        }
        self.pending = Some(write);
        self.deadline = Some(now + DEBOUNCE);
        stale
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    /// The pending edits, if the pause has passed.
    pub fn take_due(&mut self, now: Instant) -> Option<PerformanceWrite> {
        match self.deadline {
            Some(d) if now >= d => self.take_all(),
            _ => None,
        }
    }

    /// The pending edits regardless of time (before an immediate command).
    pub fn take_all(&mut self) -> Option<PerformanceWrite> {
        self.deadline = None;
        self.pending.take()
    }
}

/// Starts the bridge thread. `on_event` is called on that thread.
pub fn spawn(bus: Bus, on_event: impl Fn(Event) + Send + 'static) -> mpsc::UnboundedSender<Command> {
    let (tx, rx) = mpsc::unbounded_channel();
    std::thread::Builder::new()
        .name("kestrel-bridge".into())
        .spawn(move || {
            let rt =
                tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tokio runtime");
            rt.block_on(run(bus, rx, on_event));
        })
        .expect("spawn bridge thread");
    tx
}

async fn connect(bus: &Bus) -> zbus::Result<Connection> {
    match bus {
        Bus::System => Connection::system().await,
        Bus::Address(a) => zbus::connection::Builder::address(a.as_str())?.build().await,
    }
}

async fn run(bus: Bus, mut rx: mpsc::UnboundedReceiver<Command>, on_event: impl Fn(Event)) {
    loop {
        let reason = match connect(&bus).await {
            Ok(conn) => match session(&conn, &mut rx, &on_event).await {
                Ok(()) => return, // the UI has gone
                Err(e) => e,
            },
            Err(e) => e.to_string(),
        };
        on_event(Event::Disconnected(reason));
        // Wait for the retry period or a Retry command; other commands cannot be sent now.
        let wake = sleep(RETRY);
        tokio::pin!(wake);
        loop {
            tokio::select! {
                _ = &mut wake => break,
                cmd = rx.recv() => match cmd {
                    None => return,
                    Some(Command::Retry) => break,
                    Some(_) => {}
                },
            }
        }
    }
}

/// True for errors that mean kestreld is not there, as opposed to a refused call.
fn is_gone(e: &zbus::Error) -> bool {
    match e {
        zbus::Error::MethodError(name, _, _) => {
            let n = name.as_str();
            n.starts_with("org.freedesktop.DBus.Error.") && !n.ends_with("AccessDenied")
        }
        zbus::Error::FDO(_) => true,
        zbus::Error::InputOutput(_) => true,
        _ => false,
    }
}

/// Runs while connected. Returns `Ok` when the UI closed the channel and
/// `Err(reason)` when the daemon went away.
async fn session(
    conn: &Connection,
    rx: &mut mpsc::UnboundedReceiver<Command>,
    on_event: &impl Fn(Event),
) -> Result<(), String> {
    let gone = |e: zbus::Error| e.to_string();
    // Never replay a queued write against a new process that inherited the name.
    let bus = zbus::fdo::DBusProxy::new(conn).await.map_err(gone)?;
    let mut owners = bus.receive_name_owner_changed_with_args(&[(0, SERVICE)]).await.map_err(gone)?;
    let owner = bus
        .get_name_owner(zbus::names::BusName::try_from(SERVICE).map_err(|e| e.to_string())?)
        .await
        .map_err(|e| e.to_string())?;
    let proxy = DaemonProxy::builder(conn)
        .destination(owner.as_str())
        .map_err(gone)?
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .await
        .map_err(gone)?;
    let props = zbus::fdo::PropertiesProxy::builder(conn)
        .destination(owner.as_str())
        .map_err(gone)?
        .path(PATH)
        .map_err(gone)?
        .build()
        .await
        .map_err(gone)?;
    let mut changes = props.receive_properties_changed().await.map_err(gone)?;

    let mut profiles = Vec::new();
    let mut written_zones = [false; 4];
    let initial = read(&proxy, &mut profiles, true, written_zones).await.map_err(gone)?;
    on_event(Event::Snapshot(Box::new(initial), Refresh::default()));
    let mut debounce = Debouncer::default();
    let mut refresh = Refresh::default();
    loop {
        let mut full = tokio::select! {
            _ = owners.next() => return Err(String::new()),
            Some(_) = changes.next() => true,
            _ = sleep_until(debounce.deadline().unwrap_or_else(Instant::now)), if debounce.deadline().is_some() => {
                if let Some(write) = debounce.take_due(Instant::now()) {
                    performance(&proxy, write, &mut refresh, on_event).await?;
                }
                false
            }
            cmd = rx.recv() => {
                let Some(cmd) = cmd else { return Ok(()) };
                match cmd {
                    Command::Refresh => false,
                    Command::SetSoon(write) => {
                        refresh.stale |= debounce.add(write, Instant::now());
                        continue;
                    }
                    other => {
                        // A release supersedes previous positions. Flush pending
                        // performance edits before all other immediate actions.
                        let next = match other {
                            Command::Set(write) => {
                                refresh.stale |= debounce.add(write, Instant::now());
                                None
                            }
                            command => Some(command),
                        };
                        if let Some(write) = debounce.take_all() {
                            performance(&proxy, write, &mut refresh, on_event).await?;
                        }
                        match next {
                            Some(Command::ApplyPage { profile, settings }) => {
                                if let Some(expected) = &profile
                                    && proxy.active_profile().await.map_err(gone)? != *expected
                                {
                                    refresh.page = Some(PageResult::Stale);
                                } else {
                                    let result = set(&proxy, &settings, &mut written_zones).await;
                                    refresh.page = Some(if profile.is_none() && result.is_err() {
                                        PageResult::BatteryFailed
                                    } else {
                                        PageResult::Readback
                                    });
                                    call(on_event, result)?;
                                }
                            }
                            Some(cmd) => call(on_event, command(&proxy, cmd).await)?,
                            None => {}
                        }
                        true
                    }
                }
            }
        };
        // The daemon emits one signal per property after each write.
        while let Some(Some(_)) = changes.next().now_or_never() {
            full = true;
        }
        let snap = read(&proxy, &mut profiles, full, written_zones).await.map_err(gone)?;
        // Don't overwrite a drag with the pre-edit state. Always reconcile on completion,
        // including a refused write where the daemon returned the previous values.
        if debounce.deadline().is_none() && rx.is_empty() {
            on_event(Event::Snapshot(Box::new(snap), std::mem::take(&mut refresh)));
        }
    }
}

async fn performance(
    proxy: &DaemonProxy<'_>,
    write: PerformanceWrite,
    refresh: &mut Refresh,
    on_event: &impl Fn(Event),
) -> Result<(), String> {
    refresh.performance = Some(write.revision);
    if proxy.active_profile().await.map_err(|e| e.to_string())? != write.profile {
        refresh.stale = true;
        return Ok(());
    }
    call(on_event, proxy.set(to_dbus(&write.settings)).await.map(failures))
}

/// Keys that were not applied, with the daemon's report for each.
type Failures = Vec<(String, String)>;

/// Reports failed keys and refused calls to the UI; returns `Err` only when
/// the daemon is gone.
fn call(on_event: &impl Fn(Event), r: zbus::Result<Failures>) -> Result<(), String> {
    match r {
        Ok(failures) => {
            for (k, v) in failures {
                on_event(Event::SettingFailed(k, v));
            }
            Ok(())
        }
        Err(e) if is_gone(&e) => Err(e.to_string()),
        Err(zbus::Error::MethodError(name, msg, _)) => {
            let short = name.as_str().rsplit('.').next().unwrap_or("Error").to_string();
            on_event(Event::Failed(short, msg.unwrap_or_default()));
            Ok(())
        }
        Err(e) => {
            on_event(Event::Failed("Error".into(), e.to_string()));
            Ok(())
        }
    }
}

fn failures(report: HashMap<String, String>) -> Failures {
    let mut f: Failures = report.into_iter().filter(|(_, v)| v != "ok").collect();
    f.sort();
    f
}

/// Sends settings; returns the keys that were not applied.
async fn set(proxy: &DaemonProxy<'_>, s: &Settings, written: &mut [bool; 4]) -> zbus::Result<Failures> {
    let report = proxy.set(to_dbus(s)).await?;
    for (i, key) in crate::snapshot::ZONES.iter().enumerate() {
        if report.get(*key).is_some_and(|result| result == "ok") {
            written[i] = true;
        }
    }
    Ok(failures(report))
}

async fn command(proxy: &DaemonProxy<'_>, cmd: Command) -> zbus::Result<Failures> {
    let none = |r: zbus::Result<()>| r.map(|()| Failures::new());
    match cmd {
        Command::Set(_) | Command::SetSoon(_) | Command::ApplyPage { .. } | Command::Refresh => {
            unreachable!("handled by session")
        }
        Command::ApplyProfile(n) => proxy.apply_profile(&n).await.map(failures),
        Command::CreateProfile(n) => match proxy.create_profile(&n).await {
            Err(zbus::Error::MethodError(name, _, _))
                if name.as_str() == "org.freedesktop.DBus.Error.UnknownMethod" =>
            {
                Err(zbus::Error::Failure("Update kestreld to create a profile.".into()))
            }
            result => none(result),
        },
        Command::SaveProfile(n) => none(proxy.save_profile(&n).await),
        Command::DeleteProfile(n) => none(proxy.delete_profile(&n).await),
        Command::SetRule(k, v) => {
            let value = match &v {
                RuleValue::Name(n) => ZValue::from(n.as_str()),
                RuleValue::Flag(b) => ZValue::from(*b),
            };
            none(proxy.set_rules(HashMap::from([(k.as_str(), value)])).await)
        }
        Command::Calibrate(start) => none(proxy.calibrate(start).await),
        Command::Retry => Ok(Failures::new()),
    }
}

/// Reads the daemon. Profiles are fetched only when `full` is set or the
/// list of names changed; otherwise the cached ones are reused.
async fn read(
    proxy: &DaemonProxy<'_>,
    profiles: &mut Vec<(String, Settings)>,
    full: bool,
    written_zones: [bool; 4],
) -> zbus::Result<Snapshot> {
    let names = proxy.profiles().await?;
    let cached: Vec<&String> = profiles.iter().map(|(n, _)| n).collect();
    if full || cached != names.iter().collect::<Vec<_>>() {
        let mut fresh = Vec::new();
        for n in names {
            let s = from_dbus(proxy.get_profile(&n).await?);
            fresh.push((n, s));
        }
        *profiles = fresh;
    }
    let rules = from_dbus(proxy.get_rules().await?);
    let text = |k: &str| rules.get(k).map(Value::to_string).unwrap_or_default();
    Ok(Snapshot {
        written_zones,
        state: from_dbus(proxy.get_state().await?),
        capabilities: proxy.capabilities().await?,
        active_profile: proxy.active_profile().await?,
        modified: proxy.modified().await?,
        on_ac: proxy.on_ac().await?,
        profiles: profiles.clone(),
        config_error: proxy.config_error().await?,
        rules: RuleView {
            on_ac: text("on_ac"),
            on_battery: text("on_battery"),
            active: text("active"),
            skip_eco_on_ac: text("skip_eco_on_ac") == "true",
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(profile: &str, revision: u64, key: &str, speed: i64) -> PerformanceWrite {
        PerformanceWrite {
            profile: profile.into(),
            revision,
            settings: Settings::from([(key.into(), Value::Int(speed))]),
        }
    }

    #[test]
    fn debouncer_waits_for_a_pause_and_keeps_the_latest() {
        let t0 = Instant::now();
        let mut d = Debouncer::default();
        assert_eq!(d.take_due(t0), None);
        d.add(write("daily", 1, "fan.cpu", 10), t0);
        d.add(write("daily", 2, "fan.cpu", 40), t0 + Duration::from_millis(100));
        d.add(write("daily", 3, "fan.gpu", 5), t0 + Duration::from_millis(120));
        assert_eq!(d.take_due(t0 + Duration::from_millis(200)), None, "pause not over");
        let due = d.take_due(t0 + Duration::from_millis(270)).unwrap();
        assert_eq!(due.profile, "daily");
        assert_eq!(due.revision, 3);
        assert_eq!(due.settings["fan.cpu"], Value::Int(40));
        assert_eq!(due.settings["fan.gpu"], Value::Int(5));
        assert_eq!(d.deadline(), None);
        assert_eq!(d.take_all(), None);
    }

    #[test]
    fn release_supersedes_old_positions_without_merging_profiles() {
        let mut d = Debouncer::default();
        let now = Instant::now();
        d.add(write("daily", 1, "fan.cpu", 40), now);
        assert!(d.add(write("studio", 2, "fan.gpu", 80), now), "old profile discarded");
        assert!(!d.add(write("studio", 3, "fan.gpu", 90), now));
        assert_eq!(d.take_all(), Some(write("studio", 3, "fan.gpu", 90)));
    }

    #[test]
    fn only_failed_keys_are_reported() {
        let r = HashMap::from([
            ("mode".to_string(), "ok".to_string()),
            ("kbd.zone1".to_string(), "unsupported".to_string()),
        ]);
        assert_eq!(failures(r), vec![("kbd.zone1".to_string(), "unsupported".to_string())]);
    }

    #[test]
    fn errors_that_mean_the_daemon_is_gone() {
        let name = |n: &str| zbus::names::OwnedErrorName::try_from(n.to_string()).unwrap();
        let err = |n: &str| zbus::Error::MethodError(name(n), None, dummy_message());
        assert!(is_gone(&err("org.freedesktop.DBus.Error.ServiceUnknown")));
        assert!(is_gone(&err("org.freedesktop.DBus.Error.NameHasNoOwner")));
        assert!(!is_gone(&err("org.freedesktop.DBus.Error.AccessDenied")));
        assert!(!is_gone(&err("org.kestrel.Error.InvalidValue")));
    }

    fn dummy_message() -> zbus::message::Message {
        zbus::message::Message::method_call("/", "Ping").unwrap().build(&()).unwrap()
    }
}
