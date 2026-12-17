// SPDX-License-Identifier: GPL-3.0-or-later
//! Render a fixed, hardware-independent fixture for visual review.
use i_slint_backend_testing::{TestingBackend, TestingBackendOptions};
use kestrel_gui::{App, Kestrel, ProfileView, Ui, ZoneView};
use slint::{Color, ComponentHandle, PhysicalSize};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    slint::platform::set_platform(Box::new(TestingBackend::new(TestingBackendOptions {
        renderer_name: Some("software".into()),
        ..Default::default()
    })))?;
    let app = App::new()?;
    let mut args = std::env::args().skip(1);
    let dir = std::path::PathBuf::from(
        args.next().expect("screenshot OUTPUT_DIR [en|id] [small|minimum|tiled|large]"),
    );
    std::fs::create_dir_all(&dir)?;
    slint::select_bundled_translation(&args.next().unwrap_or_else(|| "en".into()))?;
    let size = match args.next().as_deref() {
        Some("large") => (1808, 1138),
        Some("small") => (1100, 700),
        Some("tiled") => (908, 1158),
        Some("minimum") => (900, 700),
        _ => (1280, 800),
    };
    app.show()?;
    app.window().set_size(PhysicalSize::new(size.0, size.1));
    let k = app.global::<Kestrel>();
    k.set_has_mode(true);
    k.set_has_fan_cpu(true);
    k.set_has_fan_gpu(true);
    k.set_has_kbd_brightness(true);
    k.set_has_kbd_effect(true);
    k.set_has_kbd_direction(true);
    k.set_has_kbd_speed(true);
    k.set_has_kbd_zones(true);
    k.set_has_kbd_color(true);
    k.set_has_kbd_timeout(true);
    k.set_has_logo_brightness(true);
    k.set_has_logo_color(true);
    k.set_has_logo_effect(true);
    k.set_has_logo_speed(true);
    k.set_has_charge_limit(true);
    k.set_has_usb_floor(true);
    k.set_mode("turbo".into());
    k.set_live_mode("turbo".into());
    k.set_kbd_uses_speed(true);
    k.set_kbd_uses_direction(true);
    k.set_kbd_effect(3);
    k.set_logo_effect(2);
    k.set_fan_cpu_mode(1);
    k.set_fan_cpu_percent(58);
    k.set_fan_gpu_mode(1);
    k.set_fan_gpu_percent(72);
    k.set_fan_cpu_rpm(4750);
    k.set_fan_gpu_rpm(4200);
    k.set_cpu_temp("68°C".into());
    k.set_gpu_temp("56°C".into());
    k.set_cpu_load("24%".into());
    let curve =
        "M 0 80 L 12 56 L 18 60 L 24 28 L 33 79 L 42 51 L 50 70 L 62 32 L 71 50 L 80 44 L 88 64 L 100 40";
    k.set_cpu_temp_path(curve.into());
    k.set_gpu_temp_path(
        "M 0 58 L 10 51 L 20 62 L 28 53 L 35 60 L 48 56 L 59 42 L 64 55 L 71 48 L 82 57 L 90 49 L 100 53"
            .into(),
    );
    k.set_cpu_load_path(
        "M 0 85 L 12 72 L 19 82 L 28 74 L 35 82 L 44 32 L 49 76 L 60 68 L 69 62 L 80 85 L 88 80 L 100 76"
            .into(),
    );
    k.set_logo_color(Color::from_rgb_u8(0, 229, 255));
    k.set_logo_brightness(80);
    k.set_kbd_brightness(90);
    k.set_zones(
        [0x00e5ff, 0x0080ff, 0xa855f7, 0xff00c8]
            .map(|v| ZoneView { known: true, color: Color::from_argb_encoded(0xff000000 | v) })
            .into(),
    );
    k.set_on_ac(true);
    k.set_battery_percent(80);
    k.set_calibration(1);
    k.set_battery_status("Not charging".into());
    k.set_charge_limit(80);
    k.set_live_charge_limit(80);
    k.set_active_profile("Gaming".into());
    k.set_profile_names(["Gaming".into()].into());
    k.set_rule_choices(["".into(), "Gaming".into()].into());
    k.set_profiles(
        [ProfileView {
            name: "Gaming".into(),
            keyboard: 3,
            keyboard_brightness: 90,
            logo: 2,
            logo_brightness: 80,
            keyboard_color: Default::default(),
            logo_color: Default::default(),
            summary: "TURBO · CPU AUTO · GPU AUTO".into(),
            zones: k.get_zones(),
            active: true,
            in_use: true,
        }]
        .into(),
    );
    for (i, name) in [
        "performance",
        "keyboard",
        "logo",
        "battery",
        "profiles",
        "quiet",
        "offline",
        "zones",
        "breathing",
        "limited",
    ]
    .iter()
    .enumerate()
    {
        k.set_connected(*name != "offline");
        k.set_kbd_pending(i == 1);
        k.set_logo_pending(i == 2);
        k.set_battery_pending(i == 3);
        if *name == "limited" {
            k.set_limited(true);
            k.set_has_fan_cpu(false);
            k.set_has_fan_gpu(false);
            k.set_has_logo_color(false);
            k.set_has_logo_effect(false);
            k.set_has_logo_speed(false);
            k.set_has_logo_brightness(false);
            k.set_has_kbd_timeout(false);
            k.set_mode("turbo".into());
            k.set_live_mode("turbo".into());
            app.global::<Ui>().set_page(0);
        } else if *name == "quiet" {
            app.global::<Ui>().set_page(0);
            k.set_mode("quiet".into());
            k.set_live_mode("quiet".into());
            k.set_fans_locked(true);
            k.set_fan_cpu_mode(0);
            k.set_fan_gpu_mode(0);
            k.set_fan_cpu_rpm(1700);
            k.set_fan_gpu_rpm(0);
        } else if *name == "zones" {
            k.set_kbd_effect(0);
            k.set_kbd_uses_speed(false);
            k.set_kbd_uses_direction(false);
            app.global::<Ui>().set_page(1);
        } else if *name == "breathing" {
            k.set_logo_effect(1);
            k.set_kbd_effect(1);
            app.global::<Ui>().set_page(2);
        } else if *name != "offline" {
            app.global::<Ui>().set_page(i as i32);
        }
        slint::platform::update_timers_and_animations();
        let snap = app.window().take_snapshot()?;
        let file = std::fs::File::create(dir.join(format!("{name}.png")))?;
        let mut encoder = png::Encoder::new(file, snap.width(), snap.height());
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(snap.as_bytes())?;
    }
    Ok(())
}
