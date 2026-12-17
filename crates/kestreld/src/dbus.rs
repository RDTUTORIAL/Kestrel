// SPDX-License-Identifier: GPL-3.0-or-later
//! The `org.kestrel.Daemon1` D-Bus interface.

use std::collections::HashMap;
use std::sync::Arc;

use kestrel_core::{
    Settings, Value,
    keys::{self, Scope},
};
use zbus::message::Header;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedValue, Value as ZValue};
use zbus::{Connection, interface};

use crate::daemon::{self, Daemon};
use crate::polkit;
use crate::ppd;

pub const NAME: &str = "org.kestrel.Daemon1";
pub const PATH: &str = "/org/kestrel/Daemon1";

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.kestrel.Error")]
pub enum KError {
    #[zbus(error)]
    ZBus(zbus::Error),
    InvalidValue(String),
    NotFound(String),
    NotAuthorized(String),
    Failed(String),
}

impl From<daemon::Error> for KError {
    fn from(e: daemon::Error) -> Self {
        match e {
            daemon::Error::InvalidValue(m) => KError::InvalidValue(m),
            daemon::Error::NotFound(m) => KError::NotFound(m),
            daemon::Error::Failed(m) => KError::Failed(m),
        }
    }
}

/// Shared by every D-Bus object.
pub struct Ctx {
    pub daemon: Arc<Daemon>,
    /// Only on the session bus in tests; the system bus always checks polkit.
    pub skip_auth: bool,
}

impl Ctx {
    pub async fn authorize(&self, conn: &Connection, hdr: &Header<'_>) -> Result<(), KError> {
        if self.skip_auth {
            return Ok(());
        }
        polkit::check(conn, hdr).await
    }
}

pub fn to_owned(v: &Value) -> OwnedValue {
    match v {
        Value::Int(i) => OwnedValue::from(*i),
        Value::Str(s) => ZValue::from(s.clone()).try_into().expect("strings carry no fds"),
    }
}

pub fn from_owned(v: &OwnedValue) -> Option<Value> {
    Some(match &**v {
        ZValue::Str(s) => Value::str(s.as_str()),
        ZValue::I64(i) => Value::Int(*i),
        ZValue::I32(i) => Value::Int((*i).into()),
        ZValue::I16(i) => Value::Int((*i).into()),
        ZValue::U64(i) => Value::Int(i64::try_from(*i).ok()?),
        ZValue::U32(i) => Value::Int((*i).into()),
        ZValue::U16(i) => Value::Int((*i).into()),
        ZValue::U8(i) => Value::Int((*i).into()),
        ZValue::Bool(b) => Value::Int((*b).into()),
        _ => return None,
    })
}

pub fn to_map(s: &Settings) -> HashMap<String, OwnedValue> {
    s.iter().map(|(k, v)| (k.clone(), to_owned(v))).collect()
}

pub fn from_map(m: &HashMap<String, OwnedValue>) -> Result<Settings, KError> {
    m.iter()
        .map(|(k, v)| {
            from_owned(v)
                .map(|v| (k.clone(), v))
                .ok_or_else(|| KError::InvalidValue(format!("`{k}` must be a string or an integer")))
        })
        .collect()
}

fn as_string(v: &OwnedValue) -> Option<String> {
    match &**v {
        ZValue::Str(s) => Some(s.to_string()),
        _ => None,
    }
}

pub struct KestrelIface {
    pub ctx: Arc<Ctx>,
}

#[interface(name = "org.kestrel.Daemon1")]
impl KestrelIface {
    #[zbus(property)]
    fn version(&self) -> String {
        env!("CARGO_PKG_VERSION").into()
    }

    #[zbus(property)]
    fn capabilities(&self) -> Vec<String> {
        self.ctx.daemon.capabilities()
    }

    #[zbus(property)]
    fn active_profile(&self) -> String {
        self.ctx.daemon.active_profile()
    }

    #[zbus(property)]
    fn modified(&self) -> bool {
        self.ctx.daemon.modified()
    }

    #[zbus(property)]
    fn on_ac(&self) -> bool {
        self.ctx.daemon.on_ac()
    }

    #[zbus(property)]
    fn mode(&self) -> String {
        self.ctx.daemon.mode().map(|m| m.name().to_string()).unwrap_or_default()
    }

    #[zbus(property)]
    fn profiles(&self) -> Vec<String> {
        self.ctx.daemon.profiles()
    }

    #[zbus(property)]
    fn config_error(&self) -> String {
        self.ctx.daemon.config_error()
    }

    fn get_state(&self) -> HashMap<String, OwnedValue> {
        to_map(&self.ctx.daemon.state())
    }

    async fn set(
        &self,
        settings: HashMap<String, OwnedValue>,
        #[zbus(header)] hdr: Header<'_>,
        #[zbus(connection)] conn: &Connection,
    ) -> Result<HashMap<String, String>, KError> {
        let profile_edit = settings.keys().any(|k| keys::def(k).is_some_and(|d| d.scope == Scope::Profile));
        let expected = profile_edit.then(|| self.ctx.daemon.write_context());
        self.ctx.authorize(conn, &hdr).await?;
        let report = self.ctx.daemon.set_checked(&from_map(&settings)?, expected)?;
        emit_changed(conn).await;
        Ok(report.into_iter().collect())
    }

    async fn apply_profile(
        &self,
        name: String,
        #[zbus(header)] hdr: Header<'_>,
        #[zbus(connection)] conn: &Connection,
    ) -> Result<HashMap<String, String>, KError> {
        self.ctx.authorize(conn, &hdr).await?;
        let report = self.ctx.daemon.apply_profile(&name)?;
        emit_changed(conn).await;
        Ok(report.into_iter().collect())
    }

    fn get_profile(&self, name: String) -> Result<HashMap<String, OwnedValue>, KError> {
        Ok(to_map(&self.ctx.daemon.get_profile(&name)?))
    }

    async fn put_profile(
        &self,
        name: String,
        settings: HashMap<String, OwnedValue>,
        #[zbus(header)] hdr: Header<'_>,
        #[zbus(connection)] conn: &Connection,
    ) -> Result<(), KError> {
        self.ctx.authorize(conn, &hdr).await?;
        self.ctx.daemon.put_profile(&name, &from_map(&settings)?)?;
        emit_changed(conn).await;
        Ok(())
    }

    async fn create_profile(
        &self,
        name: String,
        #[zbus(header)] hdr: Header<'_>,
        #[zbus(connection)] conn: &Connection,
    ) -> Result<(), KError> {
        self.ctx.authorize(conn, &hdr).await?;
        self.ctx.daemon.create_profile(&name)?;
        emit_changed(conn).await;
        Ok(())
    }

    async fn save_profile(
        &self,
        name: String,
        #[zbus(header)] hdr: Header<'_>,
        #[zbus(connection)] conn: &Connection,
    ) -> Result<(), KError> {
        self.ctx.authorize(conn, &hdr).await?;
        self.ctx.daemon.save_profile(&name)?;
        emit_changed(conn).await;
        Ok(())
    }

    async fn delete_profile(
        &self,
        name: String,
        #[zbus(header)] hdr: Header<'_>,
        #[zbus(connection)] conn: &Connection,
    ) -> Result<(), KError> {
        self.ctx.authorize(conn, &hdr).await?;
        self.ctx.daemon.delete_profile(&name)?;
        emit_changed(conn).await;
        Ok(())
    }

    fn get_rules(&self) -> HashMap<String, OwnedValue> {
        let (r, active) = self.ctx.daemon.rules();
        let s = |v: Option<String>| to_owned(&Value::Str(v.unwrap_or_default()));
        HashMap::from([
            ("on_ac".to_string(), s(r.on_ac)),
            ("on_battery".to_string(), s(r.on_battery)),
            ("skip_eco_on_ac".to_string(), OwnedValue::from(r.skip_eco_on_ac)),
            ("active".to_string(), s(active)),
        ])
    }

    /// Keys: `on_ac`, `on_battery` (string, empty clears), `skip_eco_on_ac`
    /// (boolean), `active` (string).
    async fn set_rules(
        &self,
        rules: HashMap<String, OwnedValue>,
        #[zbus(header)] hdr: Header<'_>,
        #[zbus(connection)] conn: &Connection,
    ) -> Result<(), KError> {
        self.ctx.authorize(conn, &hdr).await?;
        let name = |k: &str| -> Result<Option<Option<String>>, KError> {
            match rules.get(k) {
                None => Ok(None),
                Some(v) => {
                    let s = as_string(v)
                        .ok_or_else(|| KError::InvalidValue(format!("`{k}` must be a string")))?;
                    Ok(Some((!s.is_empty()).then_some(s)))
                }
            }
        };
        let skip = match rules.get("skip_eco_on_ac") {
            None => None,
            Some(v) => match &**v {
                ZValue::Bool(b) => Some(*b),
                _ => return Err(KError::InvalidValue("`skip_eco_on_ac` must be a boolean".into())),
            },
        };
        for k in rules.keys() {
            if !["on_ac", "on_battery", "skip_eco_on_ac", "active"].contains(&k.as_str()) {
                return Err(KError::InvalidValue(format!("unknown rule `{k}`")));
            }
        }
        if rules.get("active").and_then(as_string).is_some_and(|s| s.is_empty()) {
            return Err(KError::InvalidValue("`active` must name a profile".into()));
        }
        let active = name("active")?.flatten();
        self.ctx.daemon.set_rules(name("on_ac")?, name("on_battery")?, skip, active)?;
        emit_changed(conn).await;
        Ok(())
    }

    async fn calibrate(
        &self,
        start: bool,
        #[zbus(header)] hdr: Header<'_>,
        #[zbus(connection)] conn: &Connection,
    ) -> Result<(), KError> {
        self.ctx.authorize(conn, &hdr).await?;
        Ok(self.ctx.daemon.calibrate(start)?)
    }

    async fn reload(
        &self,
        #[zbus(header)] hdr: Header<'_>,
        #[zbus(connection)] conn: &Connection,
    ) -> Result<(), KError> {
        self.ctx.authorize(conn, &hdr).await?;
        let r = self.ctx.daemon.reload();
        emit_changed(conn).await;
        Ok(r?)
    }
}

/// Emits `PropertiesChanged` for every property of every object. Cheap
/// enough to call after any change, and impossible to forget one.
pub async fn emit_changed(conn: &Connection) {
    let server = conn.object_server();
    if let Ok(iface) = server.interface::<_, KestrelIface>(PATH).await {
        let e: &SignalEmitter<'_> = iface.signal_emitter();
        let i = iface.get().await;
        let _ = i.capabilities_changed(e).await;
        let _ = i.active_profile_changed(e).await;
        let _ = i.modified_changed(e).await;
        let _ = i.on_ac_changed(e).await;
        let _ = i.mode_changed(e).await;
        let _ = i.profiles_changed(e).await;
        let _ = i.config_error_changed(e).await;
    }
    ppd::emit_changed(conn).await;
}
