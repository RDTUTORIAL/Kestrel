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
    k.set_connected(true);
    for (page, label) in [(0, "Turbo"), (1, "Direction Down"), (3, "100%")] {
        app.global::<Ui>().set_page(page);
        let control = ElementHandle::find_by_accessible_label(&app, label).next().unwrap();
        let right = control.absolute_position().x + control.size().width;
        assert!(right <= 908.0 && control.size().width > 0., "{label} ends at {right}");
    }
}
