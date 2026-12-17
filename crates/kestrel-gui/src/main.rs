// SPDX-License-Identifier: GPL-3.0-or-later
use clap::Parser;
use kestrel_gui::{App, attach};
use slint::ComponentHandle;
use std::path::Path;

#[derive(Parser)]
struct Args {
    /// Use a private D-Bus address for testing.
    #[arg(long, hide = true)]
    bus_address: Option<String>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let app = App::new()?;
    // The app creates the Slint context. Set its ID before showing the window.
    slint::set_xdg_app_id("org.kestrel.Kestrel")?;
    let _timer = attach(&app, args.bus_address, Path::new("/"));
    app.run()?;
    Ok(())
}
