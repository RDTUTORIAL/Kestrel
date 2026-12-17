// SPDX-License-Identifier: GPL-3.0-or-later
use i_slint_backend_testing::{TestingBackend, TestingBackendOptions};
use kestrel_gui::{App, Kestrel, Ui};
use slint::{
    ComponentHandle, PhysicalSize,
    platform::{Key, WindowEvent},
};

#[test]
fn rings_render_with_a_decimal_comma_locale() {
    slint::platform::set_platform(Box::new(TestingBackend::new(TestingBackendOptions {
        renderer_name: Some("software".into()),
        ..Default::default()
    })))
    .unwrap();
    let app = App::new().unwrap();
    slint::select_bundled_translation("id").unwrap();
    app.show().unwrap();
    app.window().set_size(PhysicalSize::new(1100, 700));
    let k = app.global::<Kestrel>();
    k.set_has_fan_cpu(true);
    k.set_fan_cpu_rpm(4750);
    k.set_has_charge_limit(true);
    k.set_battery_percent(80);
    k.set_connected(true);
    for page in [0, 3] {
        app.global::<Ui>().set_page(page);
        let image = app.window().take_snapshot().unwrap();
        assert_eq!((image.width(), image.height()), (1100, 700));
    }
}

#[test]
fn keyboard_can_navigate_to_the_next_available_page() {
    i_slint_backend_testing::init_no_event_loop();
    let app = App::new().unwrap();
    app.show().unwrap();
    app.window().set_size(PhysicalSize::new(1280, 800));
    let k = app.global::<Kestrel>();
    k.set_has_mode(true);
    k.set_has_logo_color(true);
    k.set_connected(true);
    for key in [Key::Tab, Key::Tab, Key::Return] {
        app.window().dispatch_event(WindowEvent::KeyPressed { text: key.into() });
        app.window().dispatch_event(WindowEvent::KeyReleased { text: key.into() });
    }
    assert_eq!(app.global::<Ui>().get_page(), 2);
}

#[test]
fn tiled_window_keeps_rightmost_controls_in_reach() {
    use i_slint_backend_testing::ElementHandle;
    i_slint_backend_testing::init_no_event_loop();
    let app = App::new().unwrap();
    slint::select_bundled_translation("en").unwrap();
    app.show().unwrap();
    app.window().set_size(PhysicalSize::new(908, 1158));
    let k = app.global::<Kestrel>();
    k.set_has_mode(true);
    k.set_has_fan_cpu(true);
    k.set_has_fan_gpu(true);
    k.set_has_charge_limit(true);
    k.set_has_kbd_effect(true);
    k.set_has_kbd_zones(true);
    k.set_has_kbd_direction(true);
    k.set_kbd_effect(3);
    k.set_kbd_uses_direction(true);
    k.set_connected(true);
    for (page, label) in [(0, "Turbo"), (1, "Direction Left"), (3, "100%")] {
        app.global::<Ui>().set_page(page);
        let control = ElementHandle::find_by_accessible_label(&app, label).next().unwrap();
        let right = control.absolute_position().x + control.size().width;
        assert!(right <= 908.0 && control.size().width > 0., "{label} ends at {right}");
    }
}

#[test]
fn both_manual_tracks_and_apply_fit_desktop_and_tiled_windows() {
    use i_slint_backend_testing::ElementHandle;
    i_slint_backend_testing::init_no_event_loop();
    let app = App::new().unwrap();
    slint::select_bundled_translation("id").unwrap();
    app.show().unwrap();
    let k = app.global::<Kestrel>();
    k.set_has_mode(true);
    k.set_has_fan_cpu(true);
    k.set_has_fan_gpu(true);
    k.set_fan_cpu_mode(1);
    k.set_fan_gpu_mode(1);
    k.set_has_kbd_effect(true);
    k.set_has_kbd_zones(true);
    k.set_has_kbd_brightness(true);
    k.set_has_kbd_timeout(true);
    k.set_has_logo_effect(true);
    k.set_has_logo_color(true);
    k.set_has_logo_speed(true);
    k.set_has_charge_limit(true);
    k.set_connected(true);
    for (width, height) in [(900, 700), (1100, 700), (1280, 800), (908, 960), (908, 1158)] {
        app.window().set_size(PhysicalSize::new(width, height));
        for (page, label) in [
            (0, "Kecepatan Kipas CPU"),
            (0, "Kecepatan Kipas GPU"),
            (1, "Zona 1 B"),
            (1, "Mati setelah 30 dtk tanpa aktivitas"),
            (1, "Terapkan"),
            (1, "Batal"),
            (2, "Warna logo B"),
            (2, "Terapkan"),
            (2, "Batal"),
            (3, "Terapkan"),
            (3, "Batal"),
        ] {
            app.global::<Ui>().set_page(page);
            let control = ElementHandle::find_by_accessible_label(&app, label)
                .next()
                .unwrap_or_else(|| panic!("missing {label}"));
            let pos = control.absolute_position();
            let size = control.size();
            assert!(
                pos.x >= 0. && pos.x + size.width <= width as f32 && pos.y + size.height <= height as f32,
                "{width}x{height}: {label} at {pos:?}, {size:?}"
            );
            if page != 0 && !matches!(label, "Terapkan" | "Batal") {
                assert!(pos.y + size.height <= height as f32 - 70., "{label} behind the footer");
            }
            if label.starts_with("Kecepatan") {
                assert!(size.width >= 290., "{label} too narrow: {size:?}");
            }
        }
    }
}

#[test]
fn limited_controls_only_offer_kernel_choices() {
    use i_slint_backend_testing::ElementHandle;
    i_slint_backend_testing::init_no_event_loop();
    let app = App::new().unwrap();
    app.show().unwrap();
    app.window().set_size(PhysicalSize::new(900, 700));
    let k = app.global::<Kestrel>();
    k.set_connected(true);
    k.set_limited(true);
    k.set_has_mode(true);
    k.set_calibration(0);
    for (lang, label) in [("en", "Kernel performance"), ("id", "Kinerja kernel")] {
        slint::select_bundled_translation(lang).unwrap();
        let button = ElementHandle::find_by_accessible_label(&app, label).next().unwrap();
        assert!(button.size().width > 0.);
        assert!(ElementHandle::find_by_accessible_label(&app, "Turbo").next().is_none());
        assert!(ElementHandle::find_by_accessible_label(&app, "Eco").next().is_none());
    }
}
