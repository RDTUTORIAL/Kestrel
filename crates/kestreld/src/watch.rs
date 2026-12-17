// SPDX-License-Identifier: GPL-3.0-or-later
//! Background watchers: `platform_profile` (mode key), AC state, and resume.

use std::fs::File;
use std::io::Read;
use std::os::fd::AsRawFd;
use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use kestrel_hw::{KESTREL_DEV, PLATFORM_PROFILE};
use tokio::sync::mpsc;
use tracing::{info, warn};
use zbus::Connection;

use crate::daemon::{Daemon, ModeEvent};
use crate::dbus::emit_changed;

const AC_POLL: Duration = Duration::from_secs(2);

/// Reads `platform_profile` whenever sysfs signals a change (`POLLPRI`), and
/// at least once a second, sending each new value. Runs on its own thread
/// because `poll()` blocks.
fn spawn_profile_reader(daemon: &Daemon, tx: mpsc::UnboundedSender<String>) {
    let path = daemon.hw.path(PLATFORM_PROFILE);
    std::thread::spawn(move || {
        let mut last = String::new();
        loop {
            let Ok(mut f) = File::open(&path) else {
                std::thread::sleep(Duration::from_secs(5));
                continue;
            };
            let mut s = String::new();
            if f.read_to_string(&mut s).is_ok() {
                let s = s.trim().to_string();
                if s != last {
                    last = s.clone();
                    if tx.send(s).is_err() {
                        return;
                    }
                }
            }
            let mut pfd =
                libc::pollfd { fd: f.as_raw_fd(), events: libc::POLLPRI | libc::POLLERR, revents: 0 };
            // SAFETY: pfd is a valid pollfd for an fd kept open across the call.
            unsafe { libc::poll(&mut pfd, 1, 1000) };
        }
    });
}

pub fn spawn_mode_watcher(daemon: Arc<Daemon>, conn: Connection) {
    let (tx, mut rx) = mpsc::unbounded_channel();
    spawn_profile_reader(&daemon, tx);
    tokio::spawn(async move {
        while let Some(value) = rx.recv().await {
            match daemon.platform_profile_changed(&value) {
                ModeEvent::Unchanged => continue,
                ModeEvent::Accepted(m) => info!("mode changed to {}", m.name()),
                ModeEvent::Skipped { .. } => {}
            }
            emit_changed(&conn).await;
        }
    });
}

/// Polls the charger state, and notices kestrel_wmi appearing or going away.
pub fn spawn_ac_watcher(daemon: Arc<Daemon>, conn: Connection) {
    tokio::spawn(async move {
        let mut driver = daemon.hw.exists(KESTREL_DEV);
        let mut tick = tokio::time::interval(AC_POLL);
        loop {
            tick.tick().await;
            let mut changed = false;
            if let Some(on_ac) = daemon.hw.on_ac() {
                changed |= daemon.ac_changed(on_ac);
            }
            let now = daemon.hw.exists(KESTREL_DEV);
            if now != driver {
                info!("kestrel_wmi {}", if now { "appeared" } else { "went away" });
                driver = now;
                changed = true;
            }
            if changed {
                emit_changed(&conn).await;
            }
        }
    });
}

#[zbus::proxy(
    interface = "org.freedesktop.login1.Manager",
    default_service = "org.freedesktop.login1",
    default_path = "/org/freedesktop/login1"
)]
trait Login1 {
    #[zbus(signal)]
    fn prepare_for_sleep(&self, start: bool) -> zbus::Result<()>;
}

/// Re-applies mode and fans when logind reports the end of a sleep.
pub fn spawn_resume_watcher(daemon: Arc<Daemon>, conn: Connection) {
    tokio::spawn(async move {
        let proxy = match Login1Proxy::new(&conn).await {
            Ok(p) => p,
            Err(e) => return warn!("cannot watch for resume: {e}"),
        };
        let mut stream = match proxy.receive_prepare_for_sleep().await {
            Ok(s) => s,
            Err(e) => return warn!("cannot watch for resume: {e}"),
        };
        while let Some(sig) = stream.next().await {
            if sig.args().is_ok_and(|a| !a.start) {
                info!("resumed");
                daemon.resumed();
                emit_changed(&conn).await;
            }
        }
    });
}

/// Ends holds whose owner left the bus.
pub fn spawn_owner_watcher(daemon: Arc<Daemon>, conn: Connection) {
    tokio::spawn(async move {
        let proxy = match zbus::fdo::DBusProxy::new(&conn).await {
            Ok(p) => p,
            Err(e) => return warn!("cannot watch bus names: {e}"),
        };
        let mut stream = match proxy.receive_name_owner_changed().await {
            Ok(s) => s,
            Err(e) => return warn!("cannot watch bus names: {e}"),
        };
        while let Some(sig) = stream.next().await {
            let Ok(args) = sig.args() else { continue };
            let name = args.name().as_str();
            if args.new_owner().is_none() && name.starts_with(':') && daemon.release_owner(name) {
                emit_changed(&conn).await;
            }
        }
    });
}
