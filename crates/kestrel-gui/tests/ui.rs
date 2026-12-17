// SPDX-License-Identifier: GPL-3.0-or-later
//! Headless end-to-end test. Build kestreld in the same Cargo profile first.

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use kestrel_gui::{App, Kestrel, attach};
use kestrel_hw::fake::FakeSysfs;
use slint::{ComponentHandle, platform::PointerEventButton};

const MODE: &str = "sys/firmware/acpi/platform_profile";
const CONFIG: &str = r#"
active = "daily"
[profiles.daily]
mode = "balanced"
[profiles.studio]
mode = "quiet"
"fan.cpu" = "auto"
"#;

// Reap both processes even if an assertion fails.
struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn private_bus() -> (Process, String) {
    let mut bus = Process(
        Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon must be installed"),
    );
    let mut address = String::new();
    BufReader::new(bus.0.stdout.take().unwrap()).read_line(&mut address).unwrap();
    assert!(!address.trim().is_empty(), "dbus-daemon did not print a private address");
    (bus, address.trim().into())
}

fn start_daemon(sys: &FakeSysfs, address: &str) -> Process {
    // Cargo provides CARGO_BIN_EXE_* only for binaries in the package under test.
    let test = std::env::current_exe().unwrap();
    let daemon = test.parent().unwrap().parent().unwrap().join("kestreld");
    Process(
        Command::new(daemon)
            .arg("--session")
            .arg("--sysfs-root")
            .arg(sys.root())
            .arg("--config")
            .arg(sys.root().join("kestrel.toml"))
            .arg("--state")
            .arg(sys.root().join("state.toml"))
            .env("DBUS_SESSION_BUS_ADDRESS", address)
            .spawn()
            .expect("build the daemon first with cargo build -p kestreld"),
    )
}

// Let Slint process bridge callbacks and timers while waiting for each observable result.
async fn wait_for(description: &str, ready: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ready() {
        assert!(Instant::now() < deadline, "timed out waiting for {description}");
        let (tx, rx) = tokio::sync::oneshot::channel();
        slint::Timer::single_shot(Duration::from_millis(25), move || tx.send(()).unwrap());
        rx.await.unwrap();
    }
}

fn checked(app: &App, label: &str) -> bool {
    ElementHandle::find_by_accessible_label(app, label).any(|e| e.accessible_checked() == Some(true))
}

async fn click(app: &App, label: &str) {
    let target = ElementHandle::find_by_accessible_label(app, label)
        .find(|e| matches!(e.accessible_role(), Some(AccessibleRole::Tab | AccessibleRole::Button)))
        .unwrap_or_else(|| panic!("missing button or tab {label:?}"));
    target.single_click(PointerEventButton::Left).await;
}

fn enabled(app: &App, label: &str) -> bool {
    ElementHandle::find_by_accessible_label(app, label)
        .next()
        .unwrap_or_else(|| panic!("missing {label}"))
        .accessible_enabled()
        == Some(true)
}

// Slint's testing event loop can only be initialized once per process.
#[test]
fn controls_and_daemon_stay_in_sync() {
    i_slint_backend_testing::init_integration_test_with_system_time();
    slint::spawn_local(async {
        let sys = FakeSysfs::new();
        std::fs::write(sys.root().join("kestrel.toml"), CONFIG).unwrap();
        let (_bus, address) = private_bus();
        sys.set("sys/devices/platform/kestrel-wmi/kbd_direction", "down");
        let daemon = start_daemon(&sys, &address);
        let app = App::new().unwrap();
        slint::select_bundled_translation("en").unwrap();
        app.window().set_size(slint::LogicalSize::new(1280., 800.));
        let timer = attach(&app, Some(address.clone()), sys.root());
        app.show().unwrap();

        wait_for("initial profile", || checked(&app, "Balanced")).await;
        assert!(ElementHandle::find_by_accessible_label(&app, "Apply").next().is_none());
        click(&app, "Turbo").await;
        wait_for("immediate Turbo", || sys.get(MODE) == "performance").await;
        click(&app, "CPU fan Max").await;
        wait_for("confirmed Turbo and Max", || {
            sys.get(MODE) == "performance"
                && sys.get("sys/class/hwmon/hwmon4/pwm1") == "255"
                && sys.get("sys/class/hwmon/hwmon4/pwm1_enable") == "1"
                && enabled(&app, "Save profile")
        })
        .await;

        click(&app, "CPU fan Manual").await;
        click(&app, "GPU fan Manual").await;
        for (label, fraction) in [("CPU fan speed", 0.15), ("GPU fan speed", 0.6)] {
            let slider = ElementHandle::find_by_accessible_label(&app, label).next().unwrap();
            let origin = slider.absolute_position();
            let size = slider.size();
            let target =
                slint::LogicalPosition::new(origin.x + size.width * fraction, origin.y + size.height / 2.);
            slider.drag(target, PointerEventButton::Left).await;
        }
        wait_for("CPU below 50% and GPU above 50%", || {
            let cpu: u8 = sys.get("sys/class/hwmon/hwmon4/pwm1").parse().unwrap();
            let gpu: u8 = sys.get("sys/class/hwmon/hwmon4/pwm2").parse().unwrap();
            (1..128).contains(&cpu)
                && (129..255).contains(&gpu)
                && checked(&app, "CPU fan Manual")
                && checked(&app, "GPU fan Manual")
                && enabled(&app, "Save profile")
        })
        .await;

        click(&app, "Save profile").await;
        wait_for("confirmed speeds saved only to daily", || {
            let Some(config) = kestrel_core::Config::load(&sys.root().join("kestrel.toml")).unwrap() else {
                return false;
            };
            let daily = &config.profiles["daily"];
            daily.get("mode").and_then(kestrel_core::Value::as_str) == Some("turbo")
                && daily.get("fan.cpu").and_then(kestrel_core::Value::as_int).is_some_and(|p| p < 50)
                && daily.get("fan.gpu").and_then(kestrel_core::Value::as_int).is_some_and(|p| p > 50)
                && config.profiles["studio"]["mode"].as_str() == Some("quiet")
                && !app.global::<Kestrel>().get_modified()
        })
        .await;
        for mode in ["Eco", "Quiet"] {
            click(&app, mode).await;
            assert!(checked(&app, "CPU fan Auto") && checked(&app, "GPU fan Auto"));
            assert!(!enabled(&app, "CPU fan Max") && !enabled(&app, "GPU fan Manual"));
            click(&app, "CPU fan Max").await;
            assert!(checked(&app, "CPU fan Auto"));
            let expected = if mode == "Eco" { "low-power" } else { "quiet" };
            wait_for("immediate mode", || sys.get(MODE) == expected).await;
        }
        wait_for("Quiet leaves both fans with firmware", || {
            sys.get(MODE) == "quiet"
                && sys.get("sys/class/hwmon/hwmon4/pwm1_enable") == "2"
                && sys.get("sys/class/hwmon/hwmon4/pwm2_enable") == "2"
                && enabled(&app, "Save profile")
        })
        .await;

        click(&app, "Keyboard").await;
        let zone = "sys/class/leds/kestrel::kbd_zone2/multi_intensity";
        let logo = "sys/class/leds/kestrel::logo/multi_intensity";
        let charge = "sys/class/power_supply/BAT1/charge_control_end_threshold";
        let effect = "sys/devices/platform/kestrel-wmi/kbd_effect";
        let direction = "sys/devices/platform/kestrel-wmi/kbd_direction";
        let old_logo = sys.get(logo);
        let old_logo_effect = sys.get("sys/devices/platform/kestrel-wmi/logo_effect");
        assert!(!enabled(&app, "Copy to all zones"));
        click(&app, "Aurora").await;
        assert!(enabled(&app, "Apply"));
        assert_eq!(sys.get(zone), "0 0 0");
        click(&app, "Cancel").await;
        assert!(!enabled(&app, "Apply"));
        click(&app, "Zone 2").await;
        let pick = |label: &str| {
            let plane = ElementHandle::find_by_accessible_label(&app, label).next().unwrap();
            let origin = plane.absolute_position();
            let size = plane.size();
            assert!(size.width > 90. && size.height > 60.);
            let point =
                slint::LogicalPosition::new(origin.x + size.width * 0.77, origin.y + size.height * 0.27);
            async move { plane.drag(point, PointerEventButton::Left).await }
        };
        pick("Colour picker · Zone 2").await;
        assert!(enabled(&app, "Apply"));
        assert_eq!(sys.get(zone), "0 0 0");
        click(&app, "Zone 2 preset 7").await;
        assert!(enabled(&app, "Copy to all zones"));
        assert!(enabled(&app, "Apply") && !enabled(&app, "Save profile"));
        click(&app, "Logo").await;
        assert!(!enabled(&app, "Apply"));
        pick("Colour picker · Logo colour").await;
        assert!(enabled(&app, "Apply"));
        assert_eq!(sys.get(logo), old_logo);
        click(&app, "Logo colour preset 7").await;
        let (tx, rx) = tokio::sync::oneshot::channel();
        slint::Timer::single_shot(Duration::from_millis(1200), move || tx.send(()).unwrap());
        rx.await.unwrap();
        assert_eq!(sys.get(logo), old_logo);
        assert_eq!(sys.get(zone), "0 0 0");
        click(&app, "Cancel").await;
        assert!(!enabled(&app, "Apply"));
        click(&app, "Logo colour preset 7").await;
        // Cancel is also disabled while a request is in flight. Wait for
        // readback before interacting with the next effect or changing pages.
        let applied = || app.global::<Kestrel>().get_applying_page() == 0 && !enabled(&app, "Cancel");
        click(&app, "Apply").await;
        wait_for("logo alone applied", || sys.get(logo) == "0 229 255" && applied()).await;
        assert_eq!(sys.get(zone), "0 0 0");
        click(&app, "Logo effect Neon").await;
        assert!(enabled(&app, "Logo speed"));
        click(&app, "Pick a static colour").await;
        assert!(checked(&app, "Logo effect Static"));
        assert!(!enabled(&app, "Apply"));
        click(&app, "Logo effect Neon").await;
        assert!(ElementHandle::find_by_accessible_label(&app, "Logo colour preset 7").next().is_none());
        click(&app, "Cancel").await;
        assert!(!enabled(&app, "Logo speed"));
        click(&app, "Keyboard").await;
        assert!(enabled(&app, "Apply"));
        click(&app, "Apply").await;
        wait_for("cyan in zone 2", || sys.get(zone) == "0 229 255" && applied()).await;
        click(&app, "Keyboard effect Wave").await;
        for unavailable in ["Direction Up", "Direction Down"] {
            assert!(ElementHandle::find_by_accessible_label(&app, unavailable).next().is_none());
        }
        assert!(!enabled(&app, "Apply"), "legacy direction requires a horizontal choice");
        click(&app, "Direction Left").await;
        assert!(checked(&app, "Direction Left"));
        assert_ne!(sys.get(direction), "left");
        click(&app, "Apply").await;
        wait_for("wave left", || sys.get(effect) == "wave" && sys.get(direction) == "left" && applied())
            .await;
        click(&app, "Keyboard effect Neon").await;
        click(&app, "Logo").await;
        click(&app, "Copy keyboard effect").await;
        assert!(checked(&app, "Logo effect Neon"));
        assert_eq!(sys.get(effect), "wave");
        assert_eq!(sys.get("sys/devices/platform/kestrel-wmi/logo_effect"), old_logo_effect);
        click(&app, "Cancel").await;
        click(&app, "Keyboard").await;
        assert!(checked(&app, "Keyboard effect Neon"));
        click(&app, "Cancel").await;
        assert!(checked(&app, "Keyboard effect Wave"));
        click(&app, "Edit static zones").await;
        assert!(checked(&app, "Keyboard effect Static"));
        assert_eq!(sys.get(effect), "wave");
        click(&app, "Cancel").await;
        click(&app, "Battery").await;
        click(&app, "80%").await;
        assert_eq!(sys.get(charge), "100");
        assert_eq!(app.global::<Kestrel>().get_live_charge_limit(), 100);
        click(&app, "Cancel").await;
        assert!(!enabled(&app, "Apply"));
        click(&app, "80%").await;
        click(&app, "Apply").await;
        wait_for("charge threshold", || sys.get(charge) == "80" && applied()).await;
        assert_eq!(sys.get("sys/devices/platform/kestrel-wmi/logo_speed"), "1");
        click(&app, "Start").await;
        click(&app, "Cancel").await;
        let calibration = "sys/devices/platform/kestrel-wmi/battery_calibration";
        assert_eq!(sys.get(calibration), "0");
        assert!(!enabled(&app, "Stop"));
        click(&app, "Start").await;
        click(&app, "Start calibration").await;
        wait_for("confirmed start", || {
            sys.get(calibration) == "1" && enabled(&app, "Stop") && !enabled(&app, "Start")
        })
        .await;
        click(&app, "Stop").await;
        wait_for("confirmed stop", || {
            sys.get(calibration) == "0" && enabled(&app, "Start") && !enabled(&app, "Stop")
        })
        .await;

        click(&app, "Profiles").await;
        click(&app, "New profile").await;
        let field = ElementHandle::find_by_accessible_label(&app, "Profile name").next().unwrap();
        for invalid in ["   ", "daily", " studio "] {
            field.set_accessible_value(invalid);
            assert!(!enabled(&app, "Create profile"));
        }
        field.set_accessible_value("Evening");
        assert!(enabled(&app, "Create profile"));
        click(&app, "Create profile").await;
        wait_for("complete new profile", || {
            if app.global::<Kestrel>().get_active_profile() != "Evening" {
                return false;
            }
            let cfg = kestrel_core::Config::load(&sys.root().join("kestrel.toml")).unwrap().unwrap();
            let saved = &cfg.profiles["Evening"];
            for (key, value) in [
                ("mode", "quiet"),
                ("fan.cpu", "auto"),
                ("fan.gpu", "auto"),
                ("kbd.zone2", "#00e5ff"),
                ("kbd.effect", "wave"),
                ("kbd.direction", "left"),
                ("logo.color", "#00e5ff"),
            ] {
                assert_eq!(saved[key].as_str(), Some(value));
            }
            assert!(!saved.keys().any(|key| key.starts_with("battery.")));
            assert_eq!(cfg.profiles["daily"]["mode"].as_str(), Some("turbo"));
            true
        })
        .await;
        click(&app, "Apply daily").await;
        wait_for("different profile", || {
            sys.get(MODE) == "performance" && app.global::<Kestrel>().get_active_profile() == "daily"
        })
        .await;
        click(&app, "Apply Evening").await;
        wait_for("lighting and fans restored together", || {
            sys.get(MODE) == "quiet"
                && sys.get(effect) == "wave"
                && sys.get(direction) == "left"
                && sys.get(logo) == "0 229 255"
                && sys.get(charge) == "80"
                && sys.get("sys/class/hwmon/hwmon4/pwm1_enable") == "2"
                && sys.get("sys/class/hwmon/hwmon4/pwm2_enable") == "2"
                && app.global::<Kestrel>().get_active_profile() == "Evening"
        })
        .await;
        assert!(enabled(&app, "Apply studio"));
        click(&app, "Apply studio").await;
        wait_for("studio profile", || {
            sys.get(MODE) == "quiet"
                && sys.get("sys/class/hwmon/hwmon4/pwm1_enable") == "2"
                && ElementHandle::find_by_accessible_label(&app, "Profile")
                    .any(|e| e.accessible_value().as_deref() == Some("studio"))
        })
        .await;

        // A stale selection (e.g. another client deleted the profile) must surface the D-Bus error.
        app.global::<Kestrel>().invoke_apply_profile("missing".into());
        wait_for("missing profile toast", || {
            ElementHandle::find_by_accessible_label(&app, "no profile named `missing`").next().is_some()
        })
        .await;

        click(&app, "Performance").await;
        assert!(checked(&app, "Quiet"));
        click(&app, "Turbo").await;
        click(&app, "GPU fan Max").await;
        wait_for("immediate turbo", || sys.get(MODE) == "performance").await;
        sys.set(MODE, "balanced");
        wait_for("external mode change", || checked(&app, "Balanced") && !checked(&app, "Quiet")).await;

        // NameOwnerChanged must work even while periodic refresh is paused.
        drop(timer);
        let (tx, rx) = tokio::sync::oneshot::channel();
        slint::Timer::single_shot(Duration::from_millis(350), move || tx.send(()).unwrap());
        rx.await.unwrap();
        drop(daemon);
        wait_for("offline screen", || {
            ElementHandle::find_by_accessible_label(&app, "kestreld is not running").next().is_some()
        })
        .await;

        // Restart from the persisted studio profile. The last online snapshot was Balanced.
        let _restarted = start_daemon(&sys, &address);
        click(&app, "Retry").await;
        wait_for("reloaded studio profile", || checked(&app, "Quiet")).await;
        click(&app, "Turbo").await;
        wait_for("write after reconnect", || sys.get(MODE) == "performance").await;
        // A limited daemon must narrow an already open full-feature window.
        drop(_restarted);
        wait_for("disconnected before changing model", || !app.global::<Kestrel>().get_connected()).await;
        sys.set("sys/class/dmi/id/product_name", "Predator PH315-52");
        for (path, value) in [
            ("etc/kestrel/hardware-access", "PH315-52 rgb+mode"),
            ("sys/module/kestrel_wmi/parameters/legacy_rgb", "PH315-52"),
            ("sys/class/platform-profile/platform-profile-0/name", "acer-wmi"),
        ] {
            let path = sys.root().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, value).unwrap();
        }
        let _limited = start_daemon(&sys, &address);
        click(&app, "Retry").await;
        wait_for("limited mode controls", || checked(&app, "Kernel performance")).await;
        let k = app.global::<Kestrel>();
        assert!(k.get_limited() && k.get_has_kbd_effect());
        assert!(!k.get_has_fan_cpu() && !k.get_has_logo_effect() && !k.get_has_charge_limit());
        click(&app, "Balanced").await;
        wait_for("explicit limited mode", || sys.get(MODE) == "balanced").await;
        slint::quit_event_loop().unwrap();
    })
    .unwrap();
    slint::run_event_loop().unwrap();
}
