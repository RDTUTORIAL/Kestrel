// SPDX-License-Identifier: GPL-3.0-or-later
//! The power-profiles-daemon D-Bus API, so desktop widgets and
//! `powerprofilesctl` keep working after ppd is replaced.

use std::collections::HashMap;
use std::sync::Arc;

use zbus::message::Header;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedValue, Value as ZValue};
use zbus::{Connection, fdo};

use crate::dbus::{Ctx, KError};

pub const NAMES: [(&str, &str); 2] = [
    ("org.freedesktop.UPower.PowerProfiles", "/org/freedesktop/UPower/PowerProfiles"),
    ("net.hadess.PowerProfiles", "/net/hadess/PowerProfiles"),
];

fn sv(s: &str) -> OwnedValue {
    ZValue::from(s).try_into().expect("strings carry no fds")
}

fn to_fdo(e: KError) -> fdo::Error {
    match e {
        KError::NotAuthorized(m) => fdo::Error::AccessDenied(m),
        KError::InvalidValue(m) | KError::NotFound(m) => fdo::Error::InvalidArgs(m),
        KError::Failed(m) => fdo::Error::Failed(m),
        KError::ZBus(e) => fdo::Error::Failed(e.to_string()),
    }
}

/// One type per interface name; both share the same behaviour.
macro_rules! ppd_iface {
    ($ty:ident, $name:tt) => {
        pub struct $ty {
            pub ctx: Arc<Ctx>,
        }

        #[zbus::interface(name = $name)]
        impl $ty {
            #[zbus(property)]
            fn active_profile(&self) -> String {
                self.ctx.daemon.ppd_profile().into()
            }

            #[zbus(property)]
            async fn set_active_profile(
                &self,
                profile: String,
                #[zbus(header)] hdr: Option<Header<'_>>,
                #[zbus(connection)] conn: &Connection,
            ) -> fdo::Result<()> {
                let hdr = hdr.ok_or_else(|| fdo::Error::AccessDenied("no caller".into()))?;
                self.ctx.authorize(conn, &hdr).await.map_err(to_fdo)?;
                self.ctx.daemon.ppd_set(&profile).map_err(|e| to_fdo(e.into()))?;
                crate::dbus::emit_changed(conn).await;
                Ok(())
            }

            #[zbus(property)]
            fn performance_inhibited(&self) -> String {
                String::new()
            }

            #[zbus(property)]
            fn performance_degraded(&self) -> String {
                String::new()
            }

            #[zbus(property)]
            fn profiles(&self) -> Vec<HashMap<String, OwnedValue>> {
                let cpu = self.ctx.daemon.hw.cpu_driver();
                self.ctx
                    .daemon
                    .ppd_profiles()
                    .into_iter()
                    .map(|p| {
                        let mut m = HashMap::from([
                            ("Profile".to_string(), sv(p)),
                            ("Driver".to_string(), sv("kestrel")),
                            ("PlatformDriver".to_string(), sv("platform_profile")),
                        ]);
                        if let Some(c) = &cpu {
                            m.insert("CpuDriver".into(), sv(c));
                        }
                        m
                    })
                    .collect()
            }

            #[zbus(property)]
            fn actions(&self) -> Vec<String> {
                Vec::new()
            }

            #[zbus(property)]
            fn active_profile_holds(&self) -> Vec<HashMap<String, OwnedValue>> {
                self.ctx
                    .daemon
                    .holds()
                    .into_iter()
                    .map(|h| {
                        HashMap::from([
                            ("Profile".to_string(), sv(h.mode.ppd())),
                            ("Reason".to_string(), sv(&h.reason)),
                            ("ApplicationId".to_string(), sv(&h.app_id)),
                        ])
                    })
                    .collect()
            }

            #[zbus(property)]
            fn version(&self) -> String {
                concat!("kestrel ", env!("CARGO_PKG_VERSION")).into()
            }

            async fn hold_profile(
                &self,
                profile: String,
                reason: String,
                application_id: String,
                #[zbus(header)] hdr: Header<'_>,
                #[zbus(connection)] conn: &Connection,
            ) -> fdo::Result<u32> {
                self.ctx.authorize(conn, &hdr).await.map_err(to_fdo)?;
                let owner =
                    hdr.sender().ok_or_else(|| fdo::Error::AccessDenied("no caller".into()))?.to_string();
                let cookie = self
                    .ctx
                    .daemon
                    .hold(&profile, &reason, &application_id, &owner)
                    .map_err(|e| to_fdo(e.into()))?;
                crate::dbus::emit_changed(conn).await;
                Ok(cookie)
            }

            async fn release_profile(
                &self,
                cookie: u32,
                #[zbus(header)] hdr: Header<'_>,
                #[zbus(connection)] conn: &Connection,
            ) -> fdo::Result<()> {
                self.ctx.authorize(conn, &hdr).await.map_err(to_fdo)?;
                if !self.ctx.daemon.release(cookie) {
                    return Err(fdo::Error::InvalidArgs(format!("no hold with cookie {cookie}")));
                }
                crate::dbus::emit_changed(conn).await;
                Ok(())
            }

            #[zbus(signal)]
            async fn profile_released(emitter: &SignalEmitter<'_>, cookie: u32) -> zbus::Result<()>;
        }
    };
}

ppd_iface!(UPowerProfiles, "org.freedesktop.UPower.PowerProfiles");
ppd_iface!(HadessProfiles, "net.hadess.PowerProfiles");

pub async fn emit_changed(conn: &Connection) {
    let server = conn.object_server();
    let released = match server.interface::<_, UPowerProfiles>(NAMES[0].1).await {
        Ok(i) => i.get().await.ctx.daemon.take_released(),
        Err(_) => Vec::new(),
    };
    if let Ok(i) = server.interface::<_, UPowerProfiles>(NAMES[0].1).await {
        for c in &released {
            let _ = UPowerProfiles::profile_released(i.signal_emitter(), *c).await;
        }
        let g = i.get().await;
        let _ = g.active_profile_changed(i.signal_emitter()).await;
        let _ = g.active_profile_holds_changed(i.signal_emitter()).await;
    }
    if let Ok(i) = server.interface::<_, HadessProfiles>(NAMES[1].1).await {
        for c in &released {
            let _ = HadessProfiles::profile_released(i.signal_emitter(), *c).await;
        }
        let g = i.get().await;
        let _ = g.active_profile_changed(i.signal_emitter()).await;
        let _ = g.active_profile_holds_changed(i.signal_emitter()).await;
    }
}
