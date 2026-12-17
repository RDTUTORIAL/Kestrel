// SPDX-License-Identifier: GPL-3.0-or-later
//! kestreld: keeps Kestrel settings, profiles and rules, and serves them on D-Bus.

mod daemon;
mod dbus;
mod polkit;
mod ppd;
mod watch;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use clap::Parser;
use kestrel_hw::Hw;
use tracing::{error, info, warn};
use zbus::connection;

use crate::daemon::Daemon;
use crate::dbus::{Ctx, KestrelIface};
use crate::ppd::{HadessProfiles, NAMES, UPowerProfiles};

#[derive(Parser)]
#[command(version, about = "Kestrel settings daemon")]
struct Args {
    /// Use the session bus and skip polkit. Test use only; needs --sysfs-root.
    #[arg(long, requires = "sysfs_root")]
    session: bool,
    /// Root directory that contains `sys/` (default: the real /).
    #[arg(long)]
    sysfs_root: Option<PathBuf>,
    #[arg(long, default_value = "/etc/kestrel/kestrel.toml")]
    config: PathBuf,
    #[arg(long, default_value = "/var/lib/kestrel/state.toml")]
    state: PathBuf,
}

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt().without_time().with_target(false).with_writer(std::io::stderr).init();
    let args = Args::parse();
    match run(args).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            error!("{e}");
            ExitCode::FAILURE
        }
    }
}

async fn run(args: Args) -> Result<(), Box<dyn std::error::Error>> {
    let hw = args.sysfs_root.map(Hw::new).unwrap_or_else(Hw::system);
    if !hw.approved() {
        return Err("Unrecognized model or missing Kestrel installation approval".into());
    }
    let full = hw.full_access();
    let daemon = Arc::new(Daemon::new(hw, args.config, args.state));
    daemon.startup();

    let ctx = Arc::new(Ctx { daemon: daemon.clone(), skip_auth: args.session });
    let builder = if args.session { connection::Builder::session()? } else { connection::Builder::system()? };
    let mut builder = builder.serve_at(dbus::PATH, KestrelIface { ctx: ctx.clone() })?;
    if full {
        builder = builder
            .serve_at(NAMES[0].1, UPowerProfiles { ctx: ctx.clone() })?
            .serve_at(NAMES[1].1, HadessProfiles { ctx: ctx.clone() })?;
    }
    let conn = builder.name(dbus::NAME)?.build().await?;
    if full {
        for (name, _) in NAMES {
            if let Err(e) = conn.request_name(name).await {
                warn!("could not own {name} (is power-profiles-daemon still running?): {e}");
            }
        }
    }
    info!("ready");

    if full {
        watch::spawn_mode_watcher(daemon.clone(), conn.clone());
        watch::spawn_ac_watcher(daemon.clone(), conn.clone());
        watch::spawn_owner_watcher(daemon.clone(), conn.clone());
        if !args.session {
            watch::spawn_resume_watcher(daemon.clone(), conn.clone());
        }
    }
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    tokio::select! {
        _ = term.recv() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
    info!("stopping");
    Ok(())
}
