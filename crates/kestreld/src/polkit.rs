// SPDX-License-Identifier: GPL-3.0-or-later
//! Authorisation of callers through polkit.

use std::collections::HashMap;

use zbus::Connection;
use zbus::message::Header;
use zbus::zvariant::Value;

use crate::dbus::KError;

pub const ACTION: &str = "org.kestrel.manage";
const ALLOW_USER_INTERACTION: u32 = 1;

#[zbus::proxy(
    interface = "org.freedesktop.PolicyKit1.Authority",
    default_service = "org.freedesktop.PolicyKit1",
    default_path = "/org/freedesktop/PolicyKit1/Authority"
)]
trait Authority {
    #[allow(clippy::type_complexity)]
    fn check_authorization(
        &self,
        subject: &(&str, HashMap<&str, Value<'_>>),
        action_id: &str,
        details: HashMap<&str, &str>,
        flags: u32,
        cancellation_id: &str,
    ) -> zbus::Result<(bool, bool, HashMap<String, String>)>;
}

/// Allows the call if polkit authorises the sender for `org.kestrel.manage`.
pub async fn check(conn: &Connection, hdr: &Header<'_>) -> Result<(), KError> {
    let sender =
        hdr.sender().ok_or_else(|| KError::NotAuthorized("caller has no bus name".into()))?.to_string();
    let proxy = AuthorityProxy::new(conn).await.map_err(|e| KError::Failed(format!("polkit: {e}")))?;
    let subject = ("system-bus-name", HashMap::from([("name", Value::from(sender.as_str()))]));
    let (authorized, _, _) = proxy
        .check_authorization(&subject, ACTION, HashMap::new(), ALLOW_USER_INTERACTION, "")
        .await
        .map_err(|e| KError::Failed(format!("polkit: {e}")))?;
    if authorized {
        Ok(())
    } else {
        Err(KError::NotAuthorized(format!("{sender} is not allowed to change Kestrel settings")))
    }
}
