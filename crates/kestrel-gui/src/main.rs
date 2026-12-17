// SPDX-License-Identifier: GPL-3.0-or-later
use clap::Parser;
use kestrel_gui::{App, Kestrel, attach};
use slint::ComponentHandle;
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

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
    let directory = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")));
    setup_language(&app, directory.map(|p| p.join("kestrel/language")));
    let _timer = attach(&app, args.bus_address, Path::new("/"));
    app.run()?;
    Ok(())
}

fn remember_language(path: &Path, language: &str) -> io::Result<()> {
    fs::create_dir_all(path.parent().expect("language has a config directory"))?;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = fs::File::create_new(&temp)?;
    let result = file.write_all(language.as_bytes()).and_then(|_| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

fn setup_language(app: &App, file: Option<PathBuf>) {
    if let Some(path) = &file
        && let Ok(text) = fs::read_to_string(path)
        && matches!(text.trim(), "id" | "en")
    {
        let _ = slint::select_bundled_translation(text.trim());
    }
    let weak = app.as_weak();
    app.global::<Kestrel>().on_set_language(move |index| {
        let language = match index {
            0 => "id",
            1 => "en",
            _ => return,
        };
        if let Some(app) = weak.upgrade() {
            let saved = slint::select_bundled_translation(language).is_ok()
                && file.as_ref().is_some_and(|p| remember_language(p, language).is_ok());
            app.global::<Kestrel>().set_language_unsaved(!saved);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use i_slint_backend_testing::ElementHandle;
    #[test]
    fn language_changes_live_and_survives_relaunch() {
        i_slint_backend_testing::init_no_event_loop();
        let dir = kestrel_hw::fake::FakeSysfs::new();
        let file = dir.root().join("kestrel/language");
        let app = App::new().unwrap();
        app.show().unwrap();
        app.global::<Kestrel>().set_connected(true);
        slint::select_bundled_translation("en").unwrap();
        setup_language(&app, Some(file.clone()));
        ElementHandle::find_by_accessible_label(&app, "Language ID")
            .next()
            .unwrap()
            .invoke_accessible_default_action();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "id");
        assert!(ElementHandle::find_by_accessible_label(&app, "Profil Baru").next().is_some());
        let next = App::new().unwrap();
        slint::select_bundled_translation("en").unwrap();
        setup_language(&next, Some(file.clone()));
        next.global::<Kestrel>().set_connected(true);
        next.show().unwrap();
        ElementHandle::find_by_accessible_label(&next, "Bahasa EN")
            .next()
            .unwrap()
            .invoke_accessible_default_action();
        assert_eq!(std::fs::read_to_string(file).unwrap(), "en");
        assert!(ElementHandle::find_by_accessible_label(&next, "New profile").next().is_some());
    }
}
