// SPDX-License-Identifier: GPL-3.0-or-later
//! kestrelctl: command-line client for kestreld.
//!
//! The commands live in a library so the integration tests can run them
//! against a daemon on a private bus.

use std::collections::{BTreeMap, HashMap};
use std::io::Write;

use clap::{Parser, Subcommand};
use futures_util::StreamExt;
use kestrel_core::{Settings, Value};
use zbus::Connection;
use zbus::zvariant::{OwnedValue, Value as ZValue};

pub const EXIT_OK: i32 = 0;
pub const EXIT_FAILED: i32 = 1;
pub const EXIT_USAGE: i32 = 2;

#[zbus::proxy(
    interface = "org.kestrel.Daemon1",
    default_service = "org.kestrel.Daemon1",
    default_path = "/org/kestrel/Daemon1"
)]
pub trait Daemon {
    fn get_state(&self) -> zbus::Result<HashMap<String, OwnedValue>>;
    fn set(&self, settings: HashMap<&str, ZValue<'_>>) -> zbus::Result<HashMap<String, String>>;
    fn apply_profile(&self, name: &str) -> zbus::Result<HashMap<String, String>>;
    fn get_profile(&self, name: &str) -> zbus::Result<HashMap<String, OwnedValue>>;
    fn put_profile(&self, name: &str, settings: HashMap<&str, ZValue<'_>>) -> zbus::Result<()>;
    fn save_profile(&self, name: &str) -> zbus::Result<()>;
    fn delete_profile(&self, name: &str) -> zbus::Result<()>;
    fn get_rules(&self) -> zbus::Result<HashMap<String, OwnedValue>>;
    fn set_rules(&self, rules: HashMap<&str, ZValue<'_>>) -> zbus::Result<()>;
    fn calibrate(&self, start: bool) -> zbus::Result<()>;
    fn reload(&self) -> zbus::Result<()>;

    #[zbus(property)]
    fn version(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn capabilities(&self) -> zbus::Result<Vec<String>>;
    #[zbus(property)]
    fn active_profile(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn modified(&self) -> zbus::Result<bool>;
    #[zbus(property)]
    fn on_ac(&self) -> zbus::Result<bool>;
    #[zbus(property)]
    fn mode(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn profiles(&self) -> zbus::Result<Vec<String>>;
    #[zbus(property)]
    fn config_error(&self) -> zbus::Result<String>;
}

#[derive(Parser)]
#[command(name = "kestrelctl", version, about = "Control Kestrel laptop settings")]
pub struct Cli {
    /// Print machine-readable JSON.
    #[arg(long, global = true)]
    pub json: bool,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Mode, profile, charger, fans and configuration errors.
    Status,
    /// Current value of one key, or of all keys.
    Get { key: Option<String> },
    /// Change settings now, e.g. `set kbd.zone1=#00ff00 fan.cpu=60`.
    Set {
        #[arg(required = true, value_name = "KEY=VALUE")]
        pairs: Vec<String>,
    },
    /// Show or set the performance mode.
    Mode { name: Option<String> },
    #[command(subcommand)]
    Profile(ProfileCmd),
    /// Show or change rules, e.g. `rules on_ac=gaming on_battery=none`.
    Rules {
        #[arg(value_name = "RULE=VALUE")]
        pairs: Vec<String>,
    },
    #[command(subcommand)]
    Battery(BatteryCmd),
    /// Re-read /etc/kestrel/kestrel.toml.
    Reload,
    /// Print changes as they happen.
    Monitor,
}

#[derive(Subcommand)]
pub enum ProfileCmd {
    List,
    Show {
        name: String,
    },
    Apply {
        name: String,
    },
    /// Store the current settings under this name.
    Save {
        name: String,
    },
    Delete {
        name: String,
    },
    /// Edit the profile in $EDITOR.
    Edit {
        name: String,
    },
}

#[derive(Subcommand)]
pub enum BatteryCmd {
    /// Start or stop a battery calibration cycle.
    Calibrate {
        #[arg(value_parser = ["start", "stop"])]
        action: String,
    },
}

/// Parses `VALUE`: integers become integers, everything else a string.
pub fn parse_value(s: &str) -> Value {
    s.parse::<i64>().map(Value::Int).unwrap_or_else(|_| Value::str(s))
}

fn parse_pairs(pairs: &[String]) -> Result<Vec<(String, String)>, String> {
    pairs
        .iter()
        .map(|p| {
            p.split_once('=')
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .ok_or_else(|| format!("`{p}` is not KEY=VALUE"))
        })
        .collect()
}

fn to_z(v: &Value) -> ZValue<'_> {
    match v {
        Value::Int(i) => ZValue::from(*i),
        Value::Str(s) => ZValue::from(s.as_str()),
    }
}

fn to_dbus(s: &Settings) -> HashMap<&str, ZValue<'_>> {
    s.iter().map(|(k, v)| (k.as_str(), to_z(v))).collect()
}

fn from_owned(v: &OwnedValue) -> Value {
    match &**v {
        ZValue::Str(s) => Value::str(s.as_str()),
        ZValue::I64(i) => Value::Int(*i),
        ZValue::I32(i) => Value::Int((*i).into()),
        ZValue::U32(i) => Value::Int((*i).into()),
        ZValue::Bool(b) => Value::str(b.to_string()),
        other => Value::str(other.to_string()),
    }
}

fn from_dbus(m: HashMap<String, OwnedValue>) -> Settings {
    m.iter().map(|(k, v)| (k.clone(), from_owned(v))).collect()
}

/// What went wrong, and the exit status it maps to.
struct Fail(i32, String);

impl From<zbus::Error> for Fail {
    fn from(e: zbus::Error) -> Self {
        match e {
            zbus::Error::MethodError(name, msg, _) => {
                let short = name.as_str().rsplit('.').next().unwrap_or("Error").to_string();
                Fail(EXIT_FAILED, format!("{short}: {}", msg.unwrap_or_default()))
            }
            zbus::Error::FDO(e) => Fail(EXIT_USAGE, format!("cannot reach kestreld: {e}")),
            e => Fail(EXIT_USAGE, format!("cannot reach kestreld: {e}")),
        }
    }
}

fn usage(msg: impl Into<String>) -> Fail {
    Fail(EXIT_USAGE, msg.into())
}

struct Out<'a> {
    out: &'a mut dyn Write,
    json: bool,
}

impl Out<'_> {
    fn line(&mut self, s: impl AsRef<str>) {
        let _ = writeln!(self.out, "{}", s.as_ref());
    }

    fn settings(&mut self, s: &Settings) {
        if self.json {
            self.line(serde_json::to_string_pretty(s).expect("settings serialise"));
        } else {
            for (k, v) in s {
                self.line(format!("{k}={v}"));
            }
        }
    }

    /// Prints a per-key report; returns the exit status it implies.
    fn report(&mut self, r: &HashMap<String, String>) -> i32 {
        let sorted: BTreeMap<_, _> = r.iter().collect();
        if self.json {
            self.line(serde_json::to_string_pretty(&sorted).expect("report serialises"));
        } else {
            for (k, v) in &sorted {
                self.line(format!("{k}: {v}"));
            }
        }
        if r.values().all(|v| v == "ok") { EXIT_OK } else { EXIT_FAILED }
    }
}

/// Runs one command. `args` includes the program name.
pub async fn run(args: &[String], conn: &Connection, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let cli = match Cli::try_parse_from(args) {
        Ok(c) => c,
        Err(e) => {
            let code = if e.use_stderr() { EXIT_USAGE } else { EXIT_OK };
            let _ = if e.use_stderr() { write!(err, "{e}") } else { write!(out, "{e}") };
            return code;
        }
    };
    let mut o = Out { out, json: cli.json };
    match dispatch(cli.command, conn, &mut o).await {
        Ok(code) => code,
        Err(Fail(code, msg)) => {
            let _ = writeln!(err, "kestrelctl: {msg}");
            code
        }
    }
}

async fn dispatch(cmd: Command, conn: &Connection, o: &mut Out<'_>) -> Result<i32, Fail> {
    let d = DaemonProxy::new(conn).await?;
    match cmd {
        Command::Status => status(&d, o).await,
        Command::Get { key } => {
            let state = from_dbus(d.get_state().await?);
            match key {
                None => o.settings(&state),
                Some(k) => match state.get(&k) {
                    Some(v) if o.json => o.line(serde_json::to_string(v).expect("value serialises")),
                    Some(v) => o.line(v.to_string()),
                    None => return Err(Fail(EXIT_FAILED, format!("`{k}` is not available on this machine"))),
                },
            }
            Ok(EXIT_OK)
        }
        Command::Set { pairs } => {
            let s: Settings =
                parse_pairs(&pairs).map_err(usage)?.into_iter().map(|(k, v)| (k, parse_value(&v))).collect();
            Ok(o.report(&d.set(to_dbus(&s)).await?))
        }
        Command::Mode { name: None } => {
            o.line(d.mode().await?);
            Ok(EXIT_OK)
        }
        Command::Mode { name: Some(m) } => {
            let s = Settings::from([("mode".to_string(), Value::str(m))]);
            Ok(o.report(&d.set(to_dbus(&s)).await?))
        }
        Command::Profile(p) => profile(&d, p, o).await,
        Command::Rules { pairs } => rules(&d, &pairs, o).await,
        Command::Battery(BatteryCmd::Calibrate { action }) => {
            d.calibrate(action == "start").await?;
            o.line(format!("battery calibration {}", if action == "start" { "started" } else { "stopped" }));
            Ok(EXIT_OK)
        }
        Command::Reload => {
            d.reload().await?;
            o.line("configuration reloaded");
            Ok(EXIT_OK)
        }
        Command::Monitor => monitor(conn, o).await,
    }
}

async fn status(d: &DaemonProxy<'_>, o: &mut Out<'_>) -> Result<i32, Fail> {
    let state = from_dbus(d.get_state().await?);
    let profile = d.active_profile().await?;
    let modified = d.modified().await?;
    let on_ac = d.on_ac().await?;
    let error = d.config_error().await?;
    if o.json {
        let v = serde_json::json!({
            "mode": d.mode().await?,
            "profile": profile,
            "modified": modified,
            "on_ac": on_ac,
            "config_error": error,
            "state": state,
        });
        o.line(serde_json::to_string_pretty(&v).expect("status serialises"));
        return Ok(EXIT_OK);
    }
    let get = |k: &str| state.get(k).map(|v| v.to_string()).unwrap_or_else(|| "-".into());
    o.line(format!("mode:     {}", d.mode().await?));
    o.line(format!(
        "profile:  {}{}",
        if profile.is_empty() { "-" } else { &profile },
        if modified { " (modified)" } else { "" }
    ));
    o.line(format!("power:    {}", if on_ac { "charger" } else { "battery" }));
    o.line(format!("fan cpu:  {} ({} rpm)", get("fan.cpu"), get("fan.cpu.rpm")));
    o.line(format!("fan gpu:  {} ({} rpm)", get("fan.gpu"), get("fan.gpu.rpm")));
    o.line(format!(
        "battery:  limit {}%, usb charging until {}%",
        get("battery.charge_limit"),
        get("battery.usb_floor")
    ));
    if !error.is_empty() {
        o.line(format!("config error: {error}"));
    }
    Ok(EXIT_OK)
}

async fn profile(d: &DaemonProxy<'_>, cmd: ProfileCmd, o: &mut Out<'_>) -> Result<i32, Fail> {
    match cmd {
        ProfileCmd::List => {
            let names = d.profiles().await?;
            let active = d.active_profile().await?;
            if o.json {
                o.line(serde_json::to_string_pretty(&names).expect("names serialise"));
            } else {
                for n in names {
                    o.line(format!("{} {n}", if n == active { "*" } else { " " }));
                }
            }
        }
        ProfileCmd::Show { name } => {
            let s = from_dbus(d.get_profile(&name).await?);
            if o.json {
                o.settings(&s);
            } else {
                o.line(toml::to_string(&s).expect("profile serialises").trim_end());
            }
        }
        ProfileCmd::Apply { name } => return Ok(o.report(&d.apply_profile(&name).await?)),
        ProfileCmd::Save { name } => {
            d.save_profile(&name).await?;
            o.line(format!("saved profile `{name}`"));
        }
        ProfileCmd::Delete { name } => {
            d.delete_profile(&name).await?;
            o.line(format!("deleted profile `{name}`"));
        }
        ProfileCmd::Edit { name } => {
            let current = from_dbus(d.get_profile(&name).await?);
            let edited = edit_in_editor(&current)?;
            d.put_profile(&name, to_dbus(&edited)).await?;
            o.line(format!("updated profile `{name}`"));
        }
    }
    Ok(EXIT_OK)
}

fn edit_in_editor(current: &Settings) -> Result<Settings, Fail> {
    let fail = |e: std::io::Error| Fail(EXIT_FAILED, e.to_string());
    let mut f = tempfile::Builder::new().suffix(".toml").tempfile().map_err(fail)?;
    f.write_all(toml::to_string(current).expect("profile serialises").as_bytes()).map_err(fail)?;
    let editor = std::env::var("VISUAL").or_else(|_| std::env::var("EDITOR")).unwrap_or_else(|_| "vi".into());
    let status = std::process::Command::new("sh")
        .arg("-c")
        .arg(format!("{editor} \"$1\""))
        .arg("sh")
        .arg(f.path())
        .status()
        .map_err(fail)?;
    if !status.success() {
        return Err(Fail(EXIT_FAILED, format!("{editor} exited with {status}; profile not changed")));
    }
    let text = std::fs::read_to_string(f.path()).map_err(fail)?;
    toml::from_str(&text).map_err(|e| Fail(EXIT_FAILED, format!("profile not changed: {e}")))
}

async fn rules(d: &DaemonProxy<'_>, pairs: &[String], o: &mut Out<'_>) -> Result<i32, Fail> {
    if !pairs.is_empty() {
        let mut m: HashMap<&str, ZValue<'_>> = HashMap::new();
        let parsed = parse_pairs(pairs).map_err(usage)?;
        for (k, v) in &parsed {
            let value = match k.as_str() {
                "on_ac" | "on_battery" | "active" => ZValue::from(if v == "none" { "" } else { v.as_str() }),
                "skip_eco_on_ac" => match v.as_str() {
                    "true" | "on" | "yes" => ZValue::from(true),
                    "false" | "off" | "no" => ZValue::from(false),
                    _ => return Err(usage("skip_eco_on_ac must be true or false")),
                },
                _ => return Err(usage(format!("unknown rule `{k}`"))),
            };
            m.insert(k.as_str(), value);
        }
        d.set_rules(m).await?;
    }
    let r = from_dbus(d.get_rules().await?);
    let show = |k: &str| match r.get(k).map(|v| v.to_string()) {
        Some(s) if !s.is_empty() => s,
        _ => "none".into(),
    };
    if o.json {
        o.settings(&r);
    } else {
        for k in ["active", "on_ac", "on_battery", "skip_eco_on_ac"] {
            o.line(format!("{k}={}", show(k)));
        }
    }
    Ok(EXIT_OK)
}

async fn monitor(conn: &Connection, o: &mut Out<'_>) -> Result<i32, Fail> {
    let props = zbus::fdo::PropertiesProxy::builder(conn)
        .destination("org.kestrel.Daemon1")?
        .path("/org/kestrel/Daemon1")?
        .build()
        .await?;
    let mut stream = props.receive_properties_changed().await?;
    while let Some(sig) = stream.next().await {
        let Ok(args) = sig.args() else { continue };
        let mut changed: Vec<_> = args.changed_properties().iter().collect();
        changed.sort_by_key(|(k, _)| *k);
        for (k, v) in changed {
            o.line(format!("{k}: {v}"));
        }
        let _ = o.out.flush();
    }
    Ok(EXIT_OK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_pairs() {
        assert_eq!(parse_value("60"), Value::Int(60));
        assert_eq!(parse_value("#ff0000"), Value::str("#ff0000"));
        assert_eq!(parse_value("max"), Value::str("max"));
        assert_eq!(
            parse_pairs(&["a=1".into(), "b=x=y".into()]).unwrap(),
            vec![("a".into(), "1".into()), ("b".into(), "x=y".into())]
        );
        assert!(parse_pairs(&["nope".into()]).is_err());
    }

    #[test]
    fn cli_parses() {
        let p = |a: &[&str]| Cli::try_parse_from(a.iter().map(|s| s.to_string()));
        assert!(p(&["kestrelctl", "set", "mode=turbo"]).is_ok());
        assert!(p(&["kestrelctl", "set"]).is_err());
        assert!(p(&["kestrelctl", "battery", "calibrate", "maybe"]).is_err());
        assert!(p(&["kestrelctl", "--json", "profile", "show", "x"]).unwrap().json);
    }
}
