// SPDX-License-Identifier: GPL-3.0-or-later
//! D-Bus client side of kestreld: the proxy and value conversions shared by
//! kestrelctl and the Kestrel app.

use std::collections::HashMap;

use kestrel_core::{Settings, Value};
use zbus::zvariant::{OwnedValue, Value as ZValue};

pub const SERVICE: &str = "org.kestrel.Daemon1";
pub const PATH: &str = "/org/kestrel/Daemon1";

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
    fn create_profile(&self, name: &str) -> zbus::Result<()>;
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

pub fn to_z(v: &Value) -> ZValue<'_> {
    match v {
        Value::Int(i) => ZValue::from(*i),
        Value::Str(s) => ZValue::from(s.as_str()),
    }
}

pub fn to_dbus(s: &Settings) -> HashMap<&str, ZValue<'_>> {
    s.iter().map(|(k, v)| (k.as_str(), to_z(v))).collect()
}

pub fn from_owned(v: &OwnedValue) -> Value {
    match &**v {
        ZValue::Str(s) => Value::str(s.as_str()),
        ZValue::I64(i) => Value::Int(*i),
        ZValue::I32(i) => Value::Int((*i).into()),
        ZValue::U32(i) => Value::Int((*i).into()),
        ZValue::Bool(b) => Value::str(b.to_string()),
        other => Value::str(other.to_string()),
    }
}

pub fn from_dbus(m: HashMap<String, OwnedValue>) -> Settings {
    m.iter().map(|(k, v)| (k.clone(), from_owned(v))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_round_trip() {
        let s = Settings::from([
            ("mode".to_string(), Value::str("turbo")),
            ("fan.cpu".to_string(), Value::Int(60)),
        ]);
        let owned: HashMap<String, OwnedValue> =
            to_dbus(&s).into_iter().map(|(k, v)| (k.to_string(), v.try_into().unwrap())).collect();
        assert_eq!(from_dbus(owned), s);
    }

    #[test]
    fn booleans_become_strings() {
        assert_eq!(from_owned(&OwnedValue::from(true)), Value::str("true"));
    }
}
