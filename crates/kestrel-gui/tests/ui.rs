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

// Slint's testing event loop can only be initialized once per process.
#[test]
fn controls_and_daemon_stay_in_sync() {
    i_slint_backend_testing::init_integration_test_with_system_time();
    slint::spawn_local(async {
        let sys = FakeSysfs::new();
        std::fs::write(sys.root().join("kestrel.toml"), CONFIG).unwrap();
        let (_bus, address) = private_bus();
        let daemon = start_daemon(&sys, &address);
        let app = App::new().unwrap();
        slint::select_bundled_translation("en").unwrap();
        app.window().set_size(slint::LogicalSize::new(1280., 800.));
        let timer = attach(&app, Some(address.clone()), sys.root());
        app.show().unwrap();

        wait_for("initial profile", || checked(&app, "Balanced")).await;
        click(&app, "Turbo").await;
        wait_for("Turbo mode", || sys.get(MODE) == "performance").await;

        click(&app, "CPU fan Max").await;
        wait_for("maximum CPU fan speed", || {
            sys.get("sys/class/hwmon/hwmon4/pwm1") == "255"
                && sys.get("sys/class/hwmon/hwmon4/pwm1_enable") == "1"
        })
        .await;

        click(&app, "CPU fan Manual").await;
        wait_for("manual fan after Max", || {
            sys.get("sys/class/hwmon/hwmon4/pwm1") == "128" && checked(&app, "CPU fan Manual")
        })
        .await;
        click(&app, "Keyboard").await;
        let all = ElementHandle::find_by_accessible_label(&app, "Apply to all zones").next().unwrap();
        assert_eq!(all.accessible_enabled(), Some(false), "unknown colours cannot be copied");
        click(&app, "Zone 2").await;
        click(&app, "Zone 2 preset 7").await;
        wait_for("cyan in zone 2", || {
            sys.get("sys/class/leds/kestrel::kbd_zone2/multi_intensity") == "0 229 255"
        })
        .await;

        wait_for("confirmed zone can be copied", || all.accessible_enabled() == Some(true)).await;
        click(&app, "Logo").await;
        click(&app, "Logo colour preset 7").await;
        wait_for("cyan logo", || sys.get("sys/class/leds/kestrel::logo/multi_intensity") == "0 229 255")
            .await;
        // Disabled controls also have to ignore assistive technology actions.
        let speed = ElementHandle::find_by_accessible_label(&app, "Logo speed").next().unwrap();
        assert_eq!(speed.accessible_enabled(), Some(false));
        speed.set_accessible_value("4");

        click(&app, "Battery").await;
        click(&app, "80%").await;
        wait_for("charge threshold", || {
            sys.get("sys/class/power_supply/BAT1/charge_control_end_threshold") == "80"
        })
        .await;
        assert_eq!(sys.get("sys/devices/platform/kestrel-wmi/logo_speed"), "1");
        click(&app, "Start").await;
        click(&app, "Cancel").await;
        assert_eq!(sys.get("sys/devices/platform/kestrel-wmi/battery_calibration"), "0");

        click(&app, "Profiles").await;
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
        slint::quit_event_loop().unwrap();
    })
    .unwrap();
    slint::run_event_loop().unwrap();
}
