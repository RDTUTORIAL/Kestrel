// SPDX-License-Identifier: GPL-3.0-or-later
use i_slint_backend_testing::{ElementHandle, TestingBackend, TestingBackendOptions, mock_elapsed_time};
use kestrel_gui::{App, Kestrel, Ui};
use slint::{Color, ComponentHandle, PhysicalSize};
use std::time::Duration;

fn preview(page: i32) -> App {
    slint::platform::set_platform(Box::new(TestingBackend::new(TestingBackendOptions {
        renderer_name: Some("software".into()),
        mock_time: true,
        ..Default::default()
    })))
    .unwrap();
    let app = App::new().unwrap();
    slint::select_bundled_translation("en").unwrap();
    app.show().unwrap();
    app.window().set_size(PhysicalSize::new(1100, 700));
    let k = app.global::<Kestrel>();
    k.set_has_kbd_brightness(true);
    k.set_has_kbd_zones(true);
    k.set_has_kbd_effect(true);
    k.set_has_logo_brightness(true);
    k.set_has_logo_effect(true);
    k.set_kbd_brightness(100);
    k.set_logo_brightness(100);
    k.set_kbd_color(Color::from_rgb_u8(0, 200, 255));
    k.set_logo_color(Color::from_rgb_u8(0, 200, 255));
    k.set_connected(true);
    app.global::<Ui>().set_page(page);
    app
}

fn moving(app: &App) -> bool {
    mock_elapsed_time(Duration::from_millis(400));
    let before = app.window().take_snapshot().unwrap();
    for _ in 0..10 {
        mock_elapsed_time(Duration::from_millis(40));
    }
    let after = app.window().take_snapshot().unwrap();
    before.as_bytes() != after.as_bytes()
}

fn check_pause(app: &App) {
    for (label, running) in [("Pause preview", false), ("Resume preview", true)] {
        ElementHandle::find_by_accessible_label(app, label)
            .next()
            .unwrap_or_else(|| panic!("missing {label}"))
            .invoke_accessible_default_action();
        assert_eq!(moving(app), running, "{label}");
    }
}

#[test]
fn only_lit_dynamic_keyboard_effects_animate() {
    let app = preview(1);
    let k = app.global::<Kestrel>();
    for effect in 0..8 {
        k.set_kbd_effect(effect);
        assert_eq!(moving(&app), effect != 0, "keyboard effect {effect}");
        assert_eq!(ElementHandle::find_by_accessible_label(&app, "Zone 1").next().is_some(), effect == 0);
    }
    check_pause(&app);
    k.set_kbd_brightness(0);
    assert!(!moving(&app));
    k.set_has_kbd_brightness(false);
    assert!(moving(&app), "a missing brightness control does not mean off");
}

#[test]
fn only_lit_dynamic_logo_effects_animate() {
    let app = preview(2);
    let k = app.global::<Kestrel>();
    for effect in 0..3 {
        k.set_logo_effect(effect);
        assert_eq!(moving(&app), effect != 0, "logo effect {effect}");
    }
    check_pause(&app);
    k.set_logo_brightness(0);
    assert!(!moving(&app));
    k.set_has_logo_brightness(false);
    assert!(moving(&app), "a missing brightness control does not mean off");
}

#[test]
fn wave_directions_render_different_patterns_at_the_same_instant() {
    let app = preview(1);
    let k = app.global::<Kestrel>();
    k.set_kbd_effect(3);
    // The direction picker is hidden, so only the preview can change.
    let frames = [0, 1, 2, 3].map(|direction| {
        k.set_kbd_direction(direction);
        app.window().take_snapshot().unwrap()
    });
    for (i, frame) in frames.iter().enumerate() {
        assert!(frames[..i].iter().all(|other| frame.as_bytes() != other.as_bytes()));
    }
}
