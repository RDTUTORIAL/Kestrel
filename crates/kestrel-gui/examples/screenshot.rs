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
    let dir = std::path::PathBuf::from(args.next().expect("screenshot OUTPUT_DIR [en|id] [small|tiled]"));
    std::fs::create_dir_all(&dir)?;
    slint::select_bundled_translation(&args.next().unwrap_or_else(|| "en".into()))?;
    let size = match args.next().as_deref() {
        Some("small") => (1100, 700),
        Some("tiled") => (908, 1158),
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
    k.set_fan_cpu_rpm(4750);
    k.set_fan_gpu_rpm(4200);
    k.set_cpu_temp("68°C".into());
    k.set_gpu_temp("56°C".into());
    k.set_cpu_load("24%".into());
    let curve =
        "M 0 80 L 12 56 L 18 60 L 24 28 L 33 79 L 42 51 L 50 70 L 62 32 L 71 50 L 80 44 L 88 64 L 100 40";
    k.set_cpu_temp_path(curve.into());
    k.set_gpu_temp_path(curve.into());
    k.set_cpu_load_path(curve.into());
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
    k.set_battery_status("Not charging".into());
    k.set_charge_limit(80);
    k.set_active_profile("Gaming".into());
    k.set_profile_names(["Gaming".into()].into());
    k.set_rule_choices(["".into(), "Gaming".into()].into());
    k.set_profiles(
        [ProfileView {
            name: "Gaming".into(),
            summary: "TURBO · CPU AUTO · GPU AUTO".into(),
            zones: k.get_zones(),
            active: true,
            in_use: true,
        }]
        .into(),
    );
    k.set_connected(true);
    for (i, name) in ["performance", "keyboard", "logo", "battery", "profiles", "offline"].iter().enumerate()
    {
        if i == 5 {
            k.set_connected(false);
        } else {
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
