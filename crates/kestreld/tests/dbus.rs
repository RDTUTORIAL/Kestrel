// SPDX-License-Identifier: GPL-3.0-or-later
//! End-to-end tests: a private D-Bus daemon, kestreld on a fake sysfs, and
//! kestrelctl commands against it. Needs `dbus-daemon` in PATH.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use kestrel_hw::fake::FakeSysfs;
use zbus::Connection;

const PROFILE: &str = "sys/firmware/acpi/platform_profile";
const PWM1: &str = "sys/class/hwmon/hwmon4/pwm1";
const EPP0: &str = "sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference";
const ONLINE: &str = "sys/class/power_supply/ACAD/online";

struct Bus {
    dbus: Child,
    address: String,
}

impl Bus {
    fn start() -> Bus {
        let mut dbus = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon must be installed");
        let mut line = String::new();
        BufReader::new(dbus.stdout.take().unwrap()).read_line(&mut line).unwrap();
        Bus { dbus, address: line.trim().to_string() }
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.dbus.kill();
        let _ = self.dbus.wait();
    }
}

struct Daemon {
    child: Child,
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Harness {
    // Field order is drop order: the daemon goes before the bus.
    daemon: Option<Daemon>,
    conn: Connection,
    bus: Bus,
    sys: FakeSysfs,
    dir: tempfile::TempDir,
}

impl Harness {
    async fn start(config: Option<&str>) -> Harness {
        let sys = FakeSysfs::new();
        let dir = tempfile::tempdir().unwrap();
        if let Some(c) = config {
            std::fs::write(dir.path().join("kestrel.toml"), c).unwrap();
        }
        let bus = Bus::start();
        let conn = zbus::connection::Builder::address(bus.address.as_str()).unwrap().build().await.unwrap();
        let mut h = Harness { daemon: None, conn, bus, sys, dir };
        h.spawn_daemon().await;
        h
    }

    fn config_path(&self) -> PathBuf {
        self.dir.path().join("kestrel.toml")
    }

    async fn spawn_daemon(&mut self) {
        let child = Command::new(env!("CARGO_BIN_EXE_kestreld"))
            .arg("--session")
            .arg("--sysfs-root")
            .arg(self.sys.root())
            .arg("--config")
            .arg(self.config_path())
            .arg("--state")
            .arg(self.dir.path().join("state.toml"))
            .env("DBUS_SESSION_BUS_ADDRESS", &self.bus.address)
            .env("RUST_LOG", "info")
            .spawn()
            .unwrap();
        self.daemon = Some(Daemon { child });
        let dbus = zbus::fdo::DBusProxy::new(&self.conn).await.unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !dbus.name_has_owner("org.kestrel.Daemon1".try_into().unwrap()).await.unwrap() {
            assert!(Instant::now() < deadline, "kestreld did not start");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    async fn restart(&mut self) {
        self.daemon = None;
        let dbus = zbus::fdo::DBusProxy::new(&self.conn).await.unwrap();
        while dbus.name_has_owner("org.kestrel.Daemon1".try_into().unwrap()).await.unwrap() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        self.spawn_daemon().await;
    }

    /// Runs `kestrelctl ARGS…`; returns exit status, stdout and stderr.
    async fn ctl(&self, args: &[&str]) -> (i32, String, String) {
        let mut argv = vec!["kestrelctl".to_string()];
        argv.extend(args.iter().map(|s| s.to_string()));
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = kestrelctl::run(&argv, &self.conn, &mut out, &mut err).await;
        (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
    }

    async fn ok(&self, args: &[&str]) -> String {
        let (code, out, err) = self.ctl(args).await;
        assert_eq!(code, 0, "kestrelctl {args:?} failed:\n{out}{err}");
        out
    }

    /// Waits up to `secs` for a fake sysfs file to hold `want`.
    async fn wait_for(&self, rel: &str, want: &str, secs: u64) {
        let deadline = Instant::now() + Duration::from_secs(secs);
        while self.sys.get(rel) != want {
            assert!(Instant::now() < deadline, "{rel} is `{}`, expected `{want}`", self.sys.get(rel));
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

const CONFIG: &str = r##"
active = "daily"

[rules]
on_battery = "daily"

[profiles.daily]
mode = "balanced"
"fan.cpu" = "auto"

[profiles.gaming]
mode = "turbo"
"fan.cpu" = "max"
"kbd.zone1" = "#ff0000"
"##;

#[tokio::test]
async fn first_start_and_status() {
    let h = Harness::start(None).await;
    let out = h.ok(&["status"]).await;
    assert!(out.contains("mode:     balanced"), "{out}");
    assert!(out.contains("profile:  default"), "{out}");
    assert!(out.contains("(3000 rpm)"), "{out}");
    assert!(h.ok(&["profile", "list"]).await.contains("* default"));
    assert!(std::fs::read_to_string(h.config_path()).unwrap().contains("[profiles.default]"));
    assert_eq!(h.ok(&["get", "kbd.effect"]).await.trim(), "static");
}

#[tokio::test]
async fn set_writes_hardware_and_reports() {
    let h = Harness::start(Some(CONFIG)).await;
    let out = h.ok(&["set", "mode=turbo", "fan.cpu=50", "kbd.zone2=#00FF00"]).await;
    assert!(out.contains("mode: ok") && out.contains("cpu.epp: ok"), "{out}");
    assert_eq!(h.sys.get(PROFILE), "performance");
    assert_eq!(h.sys.get(EPP0), "performance");
    assert_eq!(h.sys.get(PWM1), "128");
    assert_eq!(h.sys.get("sys/class/hwmon/hwmon4/pwm1_enable"), "1");
    assert_eq!(h.sys.get("sys/class/leds/kestrel::kbd_zone2/multi_intensity"), "0 255 0");
    assert!(h.ok(&["status"]).await.contains("daily (modified)"));

    let (code, _, err) = h.ctl(&["set", "kbd.speed=12"]).await;
    assert_eq!(code, 1);
    assert!(err.contains("InvalidValue: `kbd.speed` must be 1-9"), "{err}");
    let (code, _, _) = h.ctl(&["set", "nonsense"]).await;
    assert_eq!(code, 2);

    assert_eq!(h.ok(&["mode", "quiet"]).await.lines().next(), Some("cpu.epp: ok"));
    assert_eq!(h.ok(&["mode"]).await.trim(), "quiet");
    assert_eq!(h.sys.get("sys/class/hwmon/hwmon4/pwm1_enable"), "2");
    let (code, _, err) = h.ctl(&["set", "fan.gpu=max"]).await;
    assert_eq!(code, 1);
    assert!(err.contains("InvalidValue"), "{err}");
}

#[tokio::test]
async fn profiles_save_apply_delete() {
    let h = Harness::start(Some(CONFIG)).await;
    let out = h.ok(&["profile", "apply", "gaming"]).await;
    assert!(out.contains("kbd.zone1: ok"), "{out}");
    assert_eq!(h.sys.get(PWM1), "255");
    assert!(std::fs::read_to_string(h.config_path()).unwrap().contains("active = \"gaming\""));

    h.ok(&["set", "kbd.zone3=#0000ff", "logo.brightness=40"]).await;
    h.ok(&["profile", "save", "mine"]).await;
    let shown = h.ok(&["profile", "show", "mine"]).await;
    assert!(shown.contains("\"kbd.zone3\" = \"#0000ff\""), "{shown}");
    assert!(shown.contains("\"logo.brightness\" = 40"), "{shown}");
    let json = h.ok(&["--json", "profile", "show", "mine"]).await;
    assert!(json.contains("\"logo.brightness\": 40"), "{json}");

    let (code, _, err) = h.ctl(&["profile", "delete", "daily"]).await;
    assert_eq!(code, 1, "daily is used by on_battery");
    assert!(err.contains("in use"), "{err}");
    h.ok(&["profile", "delete", "mine"]).await;
    let (code, _, err) = h.ctl(&["profile", "show", "mine"]).await;
    assert_eq!(code, 1);
    assert!(err.contains("NotFound"), "{err}");
}

#[tokio::test]
async fn profile_edit_uses_editor() {
    let h = Harness::start(Some(CONFIG)).await;
    let script = h.dir.path().join("editor.sh");
    std::fs::write(&script, "#!/bin/sh\nsed -i 's/turbo/quiet/' \"$1\"\n").unwrap();
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    // SAFETY: tests in this file do not read VISUAL/EDITOR concurrently.
    unsafe { std::env::set_var("VISUAL", &script) };
    h.ok(&["profile", "edit", "gaming"]).await;
    let shown = h.ok(&["profile", "show", "gaming"]).await;
    assert!(shown.contains("mode = \"quiet\""), "{shown}");
    assert!(shown.contains("\"fan.cpu\" = \"auto\""), "{shown}");
}

#[tokio::test]
async fn ac_rules_follow_the_charger() {
    let h = Harness::start(Some(CONFIG)).await;
    let out = h.ok(&["rules", "on_ac=gaming"]).await;
    assert!(out.contains("on_ac=gaming") && out.contains("on_battery=daily"), "{out}");
    let (code, _, _) = h.ctl(&["rules", "on_ac=nope"]).await;
    assert_eq!(code, 1);

    h.ok(&["mode", "eco"]).await;
    h.sys.set(ONLINE, "0");
    h.wait_for(PROFILE, "balanced", 5).await;
    assert!(h.ok(&["status"]).await.contains("power:    battery"));
    h.sys.set(ONLINE, "1");
    h.wait_for(PROFILE, "performance", 5).await;
    assert_eq!(h.sys.get(PWM1), "255");
    assert!(h.ok(&["status"]).await.contains("profile:  gaming\n"));
}

#[tokio::test]
async fn mode_key_skips_eco_on_ac() {
    let h = Harness::start(Some(CONFIG)).await;
    h.ok(&["mode", "turbo"]).await;
    tokio::time::sleep(Duration::from_millis(1200)).await;
    // What acer_wmi does when the mode key is pressed in Turbo.
    h.sys.set(PROFILE, "low-power");
    h.wait_for(PROFILE, "quiet", 5).await;

    h.ok(&["rules", "skip_eco_on_ac=false"]).await;
    h.ok(&["mode", "turbo"]).await;
    tokio::time::sleep(Duration::from_millis(1200)).await;
    h.sys.set(PROFILE, "low-power");
    h.wait_for(EPP0, "power", 5).await;
    assert_eq!(h.sys.get(PROFILE), "low-power");
}

#[tokio::test]
async fn power_profiles_compat() {
    let h = Harness::start(Some(CONFIG)).await;
    for (name, path) in [
        ("org.freedesktop.UPower.PowerProfiles", "/org/freedesktop/UPower/PowerProfiles"),
        ("net.hadess.PowerProfiles", "/net/hadess/PowerProfiles"),
    ] {
        let p = zbus::fdo::PropertiesProxy::builder(&h.conn)
            .destination(name)
            .unwrap()
            .path(path)
            .unwrap()
            .build()
            .await
            .unwrap();
        let iface = zbus::names::InterfaceName::try_from(name).unwrap();
        assert_eq!(
            String::try_from(p.get(iface.clone(), "ActiveProfile").await.unwrap()).unwrap(),
            "balanced"
        );
        p.set(iface.clone(), "ActiveProfile", zbus::zvariant::Value::from("power-saver")).await.unwrap();
        assert_eq!(h.sys.get(PROFILE), "quiet");
        p.set(iface.clone(), "ActiveProfile", zbus::zvariant::Value::from("balanced")).await.unwrap();
        let profiles = p.get(iface.clone(), "Profiles").await.unwrap();
        assert!(format!("{profiles:?}").contains("power-saver"));
    }
}

#[tokio::test]
async fn battery_settings_and_calibration() {
    let h = Harness::start(Some(CONFIG)).await;
    h.ok(&["set", "battery.charge_limit=80", "battery.usb_floor=20"]).await;
    assert_eq!(h.sys.get("sys/class/power_supply/BAT1/charge_control_end_threshold"), "80");
    let text = std::fs::read_to_string(h.config_path()).unwrap();
    assert!(text.contains("charge_limit = 80") && text.contains("usb_floor = 20"), "{text}");
    assert!(h.ok(&["status"]).await.contains("limit 80%"));
    h.ok(&["battery", "calibrate", "start"]).await;
    assert_eq!(h.sys.get("sys/devices/platform/kestrel-wmi/battery_calibration"), "1");
    h.ok(&["battery", "calibrate", "stop"]).await;
    assert_eq!(h.sys.get("sys/devices/platform/kestrel-wmi/battery_calibration"), "0");
}

#[tokio::test]
async fn restart_keeps_profile_and_battery() {
    let mut h = Harness::start(Some(CONFIG)).await;
    h.ok(&["profile", "apply", "gaming"]).await;
    h.ok(&["set", "battery.charge_limit=80"]).await;
    h.sys.set(PROFILE, "balanced");
    h.sys.set("sys/class/power_supply/BAT1/charge_control_end_threshold", "100");
    h.restart().await;
    assert_eq!(h.sys.get(PROFILE), "performance");
    assert_eq!(h.sys.get("sys/class/power_supply/BAT1/charge_control_end_threshold"), "80");
    assert!(h.ok(&["status"]).await.contains("profile:  gaming\n"));
}

#[tokio::test]
async fn invalid_config_is_reported() {
    let h = Harness::start(Some(CONFIG)).await;
    std::fs::write(h.config_path(), "[profiles.x]\nmode = \"ludicrous\"\n").unwrap();
    let (code, _, err) = h.ctl(&["reload"]).await;
    assert_eq!(code, 1);
    assert!(err.contains("ludicrous"), "{err}");
    let out = h.ok(&["status"]).await;
    assert!(out.contains("config error:"), "{out}");
    assert!(h.ok(&["profile", "list"]).await.contains("gaming"), "old configuration kept");
}

#[tokio::test]
async fn holds_end_with_their_owner() {
    let h = Harness::start(Some(CONFIG)).await;
    let conn2 = zbus::connection::Builder::address(h.bus.address.as_str()).unwrap().build().await.unwrap();
    conn2
        .call_method(
            Some("org.freedesktop.UPower.PowerProfiles"),
            "/org/freedesktop/UPower/PowerProfiles",
            Some("org.freedesktop.UPower.PowerProfiles"),
            "HoldProfile",
            &("performance", "test", "test"),
        )
        .await
        .unwrap();
    assert_eq!(h.sys.get(PROFILE), "performance");
    conn2.close().await.unwrap();
    h.wait_for(PROFILE, "balanced", 5).await;
}

#[tokio::test]
async fn limited_model_enforces_scope_and_leaves_desktop_power_alone() {
    let mut h = Harness::start(None).await;
    h.daemon = None;
    let root = h.sys.root();
    for (path, val) in [
        ("sys/class/dmi/id/sys_vendor", "Acer"),
        ("sys/class/dmi/id/product_name", "Predator PH315-52"),
        ("sys/class/platform-profile/platform-profile-0/name", "acer-wmi"),
        ("etc/kestrel/hardware-access", "PH315-52 rgb+mode"),
        ("sys/module/kestrel_wmi/parameters/legacy_rgb", "PH315-52"),
    ] {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, val).unwrap();
    }
    std::fs::write(h.config_path(), "active = \"old\"\n[profiles.old]\nmode = \"turbo\"\n\"fan.cpu\" = \"max\"\n\"logo.brightness\" = 25\n").unwrap();
    h.restart().await;
    let profile = "sys/firmware/acpi/platform_profile";
    assert_eq!(h.sys.get(profile), "balanced");
    let bus = zbus::fdo::DBusProxy::new(&h.conn).await.unwrap();
    for name in ["org.freedesktop.UPower.PowerProfiles", "net.hadess.PowerProfiles"] {
        assert!(!bus.name_has_owner(name.try_into().unwrap()).await.unwrap());
    }
    for setting in
        ["fan.cpu=max", "logo.brightness=10", "battery.charge_limit=80", "kbd.timeout=30", "mode=performance"]
    {
        assert_ne!(h.ctl(&["set", setting]).await.0, 0, "{setting}");
    }
    assert_eq!(h.ctl(&["set", "kbd.brightness=55"]).await.0, 0);
    assert_eq!(h.sys.get("sys/class/leds/kestrel::kbd_backlight/brightness"), "55");
    assert_eq!(h.ctl(&["set", "mode=turbo"]).await.0, 0);
    assert_eq!(h.sys.get(profile), "performance");
    assert_eq!(
        h.sys.get("sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference"),
        "balance_performance"
    );
    h.sys.set(profile, "balanced");
    h.restart().await;
    assert_eq!(h.sys.get(profile), "balanced");
    assert_ne!(h.ctl(&["profile", "apply", "old"]).await.0, 0);
    assert_eq!(h.sys.get(profile), "performance");
    assert_eq!(h.sys.get("sys/class/hwmon/hwmon4/pwm1_enable"), "2");
    assert_eq!(h.sys.get("sys/class/leds/kestrel::logo/brightness"), "100");
    h.ok(&["profile", "save", "old"]).await;
    let stored = h.ok(&["profile", "show", "old"]).await;
    assert!(
        stored.contains(r#""logo.brightness" = 25"#) && stored.contains(r#""fan.cpu" = "max""#),
        "{stored}"
    );
    h.sys.set(profile, "balanced-performance");
    h.ok(&["profile", "save", "limited"]).await;
    assert!(!h.ok(&["profile", "show", "limited"]).await.contains("mode ="));
    h.sys.set("sys/class/platform-profile/platform-profile-0/name", "other");
    assert_ne!(h.ctl(&["set", "mode=balanced"]).await.0, 0);
    h.sys.set("etc/kestrel/hardware-access", "PH315-52 mode");
    assert_ne!(h.ctl(&["set", "kbd.brightness=22"]).await.0, 0);
}
