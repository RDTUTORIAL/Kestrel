// SPDX-License-Identifier: GPL-3.0-or-later
//! The only layer that knows both the Slint controls and the daemon protocol.
use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use kestrel_core::{
    Rgb, Value,
    keys::{DIRECTIONS, KBD_EFFECTS, LOGO_EFFECTS},
};
use kestrel_hw::Hw;
use slint::{Color, ComponentHandle, Model, SharedString, Timer, TimerMode, VecModel};
use tokio::sync::mpsc::UnboundedSender;

use crate::{
    App, Kestrel, ProfileView, ToastView, Ui, ZoneView,
    bridge::{self, Bus, Command, Event, RuleValue},
    controls::{Controls, Page},
    snapshot::{self, FanMode, Snapshot, ZONES},
    telemetry::Telemetry,
};

fn color(rgb: Rgb) -> Color {
    Color::from_rgb_u8(rgb.0, rgb.1, rgb.2)
}

fn zone(rgb: Option<Rgb>) -> ZoneView {
    ZoneView { known: rgb.is_some(), color: rgb.map(color).unwrap_or_default() }
}

fn profiles(k: &Kestrel<'_>, s: &Snapshot) {
    let mut names = Vec::new();
    let mut cards = Vec::new();
    for (name, values) in &s.profiles {
        names.push(SharedString::from(name.as_str()));
        let effect = |key: &str, names: &[&str]| {
            let value = values.get(key).and_then(Value::as_str);
            names.iter().position(|&n| Some(n) == value).map_or(-1, |i| i as i32)
        };
        let brightness = |key: &str| values.get(key).and_then(Value::as_int).unwrap_or(-1) as i32;
        cards.push(ProfileView {
            keyboard: effect("kbd.effect", KBD_EFFECTS),
            logo: effect("logo.effect", LOGO_EFFECTS),
            keyboard_brightness: brightness("kbd.brightness"),
            logo_brightness: brightness("logo.brightness"),
            keyboard_color: zone(snapshot::color_of(values.get("kbd.color"))),
            logo_color: zone(snapshot::color_of(values.get("logo.color"))),
            name: name.as_str().into(),
            summary: if s.has("limited") {
                match values.get("mode").and_then(Value::as_str).filter(|_| s.has("mode")) {
                    Some("turbo") => "performance".into(),
                    Some("balanced") => "balanced".into(),
                    _ => SharedString::default(),
                }
            } else {
                snapshot::profile_summary(values).into()
            },
            zones: ZONES.map(|key| zone(snapshot::color_of(values.get(key)))).into(),
            active: *name == s.active_profile,
            in_use: s.in_use(name),
        });
    }
    let index = |n: &str| names.iter().position(|p| p.as_str() == n).map(|i| i as i32);
    k.set_rule_active(index(&s.rules.active).unwrap_or_default());
    k.set_rule_on_ac(index(&s.rules.on_ac).map_or(0, |i| i + 1));
    k.set_rule_on_battery(index(&s.rules.on_battery).map_or(0, |i| i + 1));
    k.set_profiles(VecModel::from_slice(&cards));
    k.set_profile_names(VecModel::from_slice(&names));
    names.insert(0, SharedString::default());
    k.set_rule_choices(VecModel::from_slice(&names));
}

fn render_performance(k: &Kestrel<'_>, p: &Controls) {
    k.set_live_mode(p.live.text("mode").unwrap_or_default().into());
    k.set_mode(p.mode().into());
    k.set_fans_locked(p.locked());
    k.set_performance_pending(p.performance_pending());
    let (cpu, cpu_percent) = p.fan("fan.cpu");
    let (gpu, gpu_percent) = p.fan("fan.gpu");
    k.set_fan_cpu_mode(cpu as i32);
    k.set_fan_cpu_percent(cpu_percent as i32);
    k.set_fan_gpu_mode(gpu as i32);
    k.set_fan_gpu_percent(gpu_percent as i32);
}

fn render(k: &Kestrel<'_>, s: &Snapshot) {
    k.set_limited(s.has("limited"));
    k.set_has_mode(s.has("mode"));
    k.set_has_fan_cpu(s.has("fan.cpu"));
    k.set_has_fan_gpu(s.has("fan.gpu"));
    k.set_has_kbd_brightness(s.has("kbd.brightness"));
    k.set_has_kbd_effect(s.has("kbd.effect"));
    k.set_has_kbd_speed(s.has("kbd.speed"));
    k.set_has_kbd_direction(s.has("kbd.direction"));
    k.set_has_kbd_color(s.has("kbd.color"));
    k.set_has_kbd_zones(ZONES.iter().all(|key| s.has(key)));
    k.set_has_kbd_timeout(s.has("kbd.timeout"));
    k.set_has_logo_color(s.has("logo.color"));
    k.set_has_logo_brightness(s.has("logo.brightness"));
    k.set_has_logo_effect(s.has("logo.effect"));
    k.set_has_logo_speed(s.has("logo.speed"));
    k.set_has_charge_limit(s.has("battery.charge_limit"));
    k.set_has_usb_floor(s.has("battery.usb_floor"));
    k.set_active_profile(s.active_profile.as_str().into());
    k.set_on_ac(s.on_ac);
    k.set_modified(s.modified);
    k.set_config_error(s.config_error.as_str().into());
    k.set_skip_eco(s.rules.skip_eco_on_ac);
    k.set_live_charge_limit(s.int("battery.charge_limit").unwrap_or_default() as i32);
    k.set_fan_cpu_rpm(s.int("fan.cpu.rpm").unwrap_or(-1) as i32);
    k.set_fan_gpu_rpm(s.int("fan.gpu.rpm").unwrap_or(-1) as i32);
    k.set_connected(true);
}

fn render_drafts(k: &Kestrel<'_>, controls: &Controls) {
    k.set_kbd_pending(controls.pending(Page::Keyboard));
    k.set_logo_pending(controls.pending(Page::Logo));
    k.set_battery_pending(controls.pending(Page::Battery));
    k.set_applying_page(controls.applying.map_or(0, |page| page as i32));
    let int = |key| controls.value(key).and_then(Value::as_int).unwrap_or_default() as i32;
    let choice = |key, list: &[&str]| {
        list.iter().position(|v| Some(*v) == controls.value(key).and_then(Value::as_str)).unwrap_or(0) as i32
    };
    k.set_kbd_brightness(int("kbd.brightness"));
    k.set_kbd_speed(int("kbd.speed"));
    // Legacy drivers can report vertical values that this keyboard cannot display.
    let direction = choice("kbd.direction", DIRECTIONS);
    k.set_kbd_direction(if direction < 2 { direction } else { -1 });
    k.set_kbd_timeout(int("kbd.timeout") == 30);
    k.set_kbd_effect(choice("kbd.effect", KBD_EFFECTS));
    let effect = controls.value("kbd.effect").and_then(Value::as_str).unwrap_or("static");
    k.set_kbd_uses_speed(snapshot::effect_uses_speed(effect));
    k.set_kbd_uses_direction(snapshot::effect_uses_direction(effect));
    k.set_kbd_uses_color(snapshot::effect_uses_color(effect));
    let read_color = |key: &str| snapshot::color_of(controls.value(key)).map(color).unwrap_or_default();
    k.set_kbd_color(read_color("kbd.color"));
    let zones = (0..4).map(|i| zone(controls.zone(i))).collect::<Vec<_>>();
    // Replacing a model destroys its click targets, even mid-press.
    if k.get_zones().iter().ne(zones.iter().cloned()) {
        k.set_zones(VecModel::from_slice(&zones));
    }
    k.set_logo_color(read_color("logo.color"));
    k.set_logo_brightness(int("logo.brightness"));
    k.set_logo_effect(choice("logo.effect", LOGO_EFFECTS));
    k.set_logo_speed(int("logo.speed"));
    k.set_charge_limit(int("battery.charge_limit"));
    k.set_usb_floor(int("battery.usb_floor"));
}

fn sample(k: &Kestrel<'_>, sensors: &mut Telemetry) {
    let reading = sensors.sample();
    let format = |v: Option<f32>, unit: &str| -> SharedString {
        v.map_or_else(|| "—".into(), |v| format!("{v:.0}{unit}").into())
    };
    k.set_cpu_temp(format(reading.cpu_temp, "°C"));
    k.set_gpu_temp(format(reading.gpu_temp, "°C"));
    k.set_cpu_load(format(reading.cpu_load, "%"));
    k.set_cpu_temp_path(sensors.cpu_temp.sparkline(20., 105.).into());
    k.set_gpu_temp_path(sensors.gpu_temp.sparkline(20., 105.).into());
    k.set_cpu_load_path(sensors.cpu_load.sparkline(0., 100.).into());
    k.set_calibration(reading.calibration.map_or(-1, i32::from));
    k.set_battery_percent(reading.battery.as_ref().map_or(-1, |b| b.percent as i32));
    k.set_battery_status(reading.battery.map(|b| b.status).unwrap_or_default().into());
}

fn handle(app: &App, event: Event, controls: &Mutex<Controls>) {
    let k = app.global::<Kestrel>();
    let toast = match event {
        Event::Snapshot(s, refresh) => {
            let mut state = controls.lock().unwrap();
            if !k.get_connected()
                || state.live.active_profile != s.active_profile
                || state.live.capabilities != s.capabilities
                || state.live.profiles != s.profiles
                || state.live.rules != s.rules
            {
                profiles(&k, &s);
            }
            let stale = state.refresh(*s, refresh);
            render_performance(&k, &state);
            render_drafts(&k, &state);
            render(&k, &state.live);
            if !stale {
                return;
            }
            ToastView { kind: 3, ..Default::default() }
        }
        Event::Disconnected(reason) => {
            app.global::<Ui>().set_dialog(0);
            let mut state = controls.lock().unwrap();
            // Keep local drafts for explicit retry. Reconnect checks the new
            // capabilities and active profile before enabling the editor.
            state.disconnect();
            render_performance(&k, &state);
            k.set_applying_page(0);
            k.set_connected(false);
            k.set_offline_reason(reason.into());
            return;
        }
        Event::SettingFailed(key, message) => ToastView { kind: 0, key: key.into(), message: message.into() },
        Event::Failed(name, message) => ToastView {
            kind: if name == "NotAuthorized" { 1 } else { 2 },
            message: if message.is_empty() { name } else { message }.into(),
            ..Default::default()
        },
    };
    let mut items: Vec<_> = k.get_toasts().iter().collect();
    items.push(toast);
    k.set_toasts(VecModel::from_slice(&items));
    let weak = app.as_weak();
    Timer::single_shot(Duration::from_secs(5), move || {
        if let Some(app) = weak.upgrade() {
            let k = app.global::<Kestrel>();
            k.set_toasts(k.get_toasts().iter().skip(1).collect::<Vec<_>>().as_slice().into());
        }
    });
}

fn callbacks(app: &App, tx: UnboundedSender<Command>, controls: &Arc<Mutex<Controls>>) {
    let k = app.global::<Kestrel>();
    let sender = || {
        let tx = tx.clone();
        move |cmd| {
            let _ = tx.send(cmd);
        }
    };
    let editor = |render: fn(&Kestrel<'_>, &Controls)| {
        let weak = app.as_weak();
        let controls = controls.clone();
        move |edit: &dyn Fn(&mut Controls)| {
            if let Some(app) = weak.upgrade()
                && app.global::<Kestrel>().get_connected()
            {
                let mut state = controls.lock().unwrap();
                edit(&mut state);
                render(&app.global::<Kestrel>(), &state);
            }
        }
    };
    let update = editor(render_performance);
    let send = sender();
    k.on_set_mode(move |mode| {
        update(&|state| {
            if let Some(settings) = state.set_mode(&mode) {
                send(Command::Set(settings));
            }
        })
    });
    let update = editor(render_performance);
    let send = sender();
    k.on_set_fan(move |fan, index, percent, done| {
        update(&|state| {
            let mode = FanMode::from_index(index);
            if let Some(settings) = state.set_fan(&fan, mode, percent.into()) {
                send(if done || mode != FanMode::Manual {
                    Command::Set(settings)
                } else {
                    Command::SetSoon(settings)
                });
            }
        })
    });
    let update = editor(render_drafts);
    k.on_cancel_page(move |index| {
        if let Some(page) = Page::from_index(index) {
            update(&|state| state.cancel(page));
        }
    });
    let update = editor(render_drafts);
    let send = sender();
    k.on_apply_page(move |index| {
        if let Some(page) = Page::from_index(index) {
            update(&|state| {
                if let Some(command) = state.apply(page) {
                    send(command);
                }
            });
        }
    });
    let update = editor(render_drafts);
    k.on_set_int(move |key, value, _| update(&|state| state.edit(&key, Value::Int(value.into()))));
    let update = editor(render_drafts);
    k.on_set_text(move |key, value| update(&|state| state.edit(&key, Value::str(value.as_str()))));
    let update = editor(render_drafts);
    k.on_set_color(move |key, c, _| {
        update(&|state| {
            state.edit(&key, Value::str(Rgb(c.red(), c.green(), c.blue()).to_hex()));
        })
    });
    let weak = app.as_weak();
    k.on_valid_hex(|hex| Rgb::parse_hex(&hex).is_some());
    k.on_set_color_hex(move |key, hex| {
        if let (Some(app), Some(rgb)) = (weak.upgrade(), Rgb::parse_hex(&hex)) {
            app.global::<Kestrel>().invoke_set_color(key, color(rgb), true);
        }
    });
    let update = editor(render_drafts);
    k.on_set_all_zones(move |c| {
        update(&|state| {
            let value = Value::str(Rgb(c.red(), c.green(), c.blue()).to_hex());
            for key in ZONES {
                state.edit(key, value.clone());
            }
        })
    });
    let send = sender();
    k.on_set_skip_eco(move |on| send(Command::SetRule("skip_eco_on_ac".into(), RuleValue::Flag(on))));
    let send = sender();
    k.on_set_rule(move |key, name| {
        send(Command::SetRule(key.to_string(), RuleValue::Name(name.to_string())))
    });
    k.on_name_status(|text, names| {
        if !kestrel_core::config::valid_new_profile_name(&text) {
            1
        } else if names.iter().any(|name| name == text) {
            2
        } else {
            0
        }
    });
    let profile_sender = || {
        let weak = app.as_weak();
        let send = sender();
        move |cmd| {
            if let Some(app) = weak.upgrade()
                && !app.global::<Kestrel>().get_profile_busy()
            {
                send(cmd);
            }
        }
    };
    let send = profile_sender();
    k.on_apply_profile(move |name| send(Command::ApplyProfile(name.to_string())));
    let send = profile_sender();
    k.on_create_profile(move |name| send(Command::CreateProfile(name.to_string())));
    let send = profile_sender();
    k.on_save_profile(move |name| send(Command::SaveProfile(name.to_string())));
    let send = sender();
    k.on_delete_profile(move |name| send(Command::DeleteProfile(name.to_string())));
    let send = sender();
    k.on_calibrate(move |start| send(Command::Calibrate(start)));
    let send = sender();
    k.on_retry(move || send(Command::Retry));
}

/// Connect the window to the daemon. Keep the returned sensor timer alive while the window is open.
pub fn attach(app: &App, bus_address: Option<String>, root: &Path) -> Timer {
    let weak = app.as_weak();
    let controls = Arc::<Mutex<Controls>>::default();
    let state = controls.clone();
    let tx = bridge::spawn(bus_address.map_or(Bus::System, Bus::Address), move |event| {
        let state = state.clone();
        let _ = weak.upgrade_in_event_loop(move |app| handle(&app, event, &state));
    });
    callbacks(app, tx.clone(), &controls);
    let timer = Timer::default();
    let weak = app.as_weak();
    let mut sensors = Telemetry::new(Hw::new(root));
    sample(&app.global::<Kestrel>(), &mut sensors);
    timer.start(TimerMode::Repeated, Duration::from_secs(1), move || {
        let Some(app) = weak.upgrade() else { return };
        if app.window().is_visible() && !app.window().is_minimized() {
            sample(&app.global::<Kestrel>(), &mut sensors);
            let _ = tx.send(Command::Refresh);
        }
    });
    timer
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::{PageResult, PerformanceWrite, Refresh};
    use kestrel_core::Settings;
    use slint::ComponentHandle;

    #[test]
    fn controls_write_performance_immediately_and_keep_lighting_local() {
        i_slint_backend_testing::init_integration_test_with_system_time();
        let app = App::new().unwrap();
        let k = app.global::<Kestrel>();
        assert!(!k.get_connected());
        let controls = Arc::<Mutex<Controls>>::default();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        callbacks(&app, tx, &controls);
        let refresh =
            |s: &Snapshot, refresh| handle(&app, Event::Snapshot(Box::new(s.clone()), refresh), &controls);
        let mut snap = Snapshot {
            state: Settings::from([
                ("mode".into(), Value::str("balanced")),
                ("fan.cpu".into(), Value::str("auto")),
                ("fan.gpu.rpm".into(), Value::Int(0)),
                ("kbd.brightness".into(), Value::Int(50)),
                ("kbd.effect".into(), Value::str("static")),
                ("kbd.zone1".into(), Value::str("#000000")),
                ("logo.color".into(), Value::str("#ff0000")),
                ("battery.charge_limit".into(), Value::Int(100)),
            ]),
            active_profile: "daily".into(),
            ..Default::default()
        };
        snap.capabilities = snap.state.keys().cloned().collect();
        refresh(&snap, Refresh::default());
        assert_eq!(k.get_fan_cpu_rpm(), -1, "sensor missing");
        assert_eq!(k.get_fan_gpu_rpm(), 0, "fan stopped");
        // Polls during a press must preserve the repeater handling its release.
        let zones = k.get_zones();
        let profiles = k.get_profiles();
        refresh(&snap, Refresh::default());
        assert!(zones == k.get_zones());
        assert!(profiles == k.get_profiles());

        k.invoke_set_mode("turbo".into());
        let write = |revision, key: &str, value| PerformanceWrite {
            profile: "daily".into(),
            revision,
            settings: Settings::from([(key.into(), value)]),
        };
        assert_eq!(rx.try_recv(), Ok(Command::Set(write(1, "mode", Value::str("turbo")))));
        assert_eq!(k.get_mode(), "turbo");
        assert_eq!(k.get_live_mode(), "balanced");
        k.invoke_set_fan("cpu".into(), 1, 34, true);
        assert_eq!(rx.try_recv(), Ok(Command::Set(write(2, "fan.cpu", Value::Int(34)))));
        k.invoke_set_fan("cpu".into(), 1, 70, false);
        assert_eq!(rx.try_recv(), Ok(Command::SetSoon(write(3, "fan.cpu", Value::Int(70)))));
        refresh(&snap, Refresh::default());
        assert_eq!(k.get_fan_cpu_percent(), 70);
        k.invoke_set_fan("cpu".into(), 1, 70, true);
        assert_eq!(rx.try_recv(), Ok(Command::Set(write(4, "fan.cpu", Value::Int(70)))));
        k.invoke_apply_profile("studio".into());
        k.invoke_save_profile("daily".into());
        assert!(rx.is_empty(), "pending performance blocks both profile actions");
        refresh(&snap, Refresh { performance: Some(4), ..Default::default() });
        assert!(!k.get_profile_busy());
        k.invoke_set_int("kbd.brightness".into(), 45, true);
        assert!(rx.is_empty(), "keyboard changes wait for Apply");
        k.invoke_apply_profile("studio".into());
        k.invoke_save_profile("daily".into());
        k.invoke_set_text("kbd.effect".into(), "wave".into());
        k.invoke_set_color_hex("logo.color".into(), "#00ff00".into());
        k.invoke_set_int("battery.charge_limit".into(), 80, true);
        assert!(rx.is_empty(), "edits stay local and block profile changes");

        snap.state.insert("fan.cpu.rpm".into(), Value::Int(2100));
        snap.state.insert("mode".into(), Value::str("turbo"));
        refresh(&snap, Refresh::default());
        assert_eq!(k.get_live_mode(), "turbo");
        assert_eq!(k.get_fan_cpu_rpm(), 2100);
        assert_eq!(k.get_kbd_brightness(), 45);
        assert!(k.get_kbd_uses_speed() && k.get_kbd_uses_direction() && !k.get_kbd_uses_color());
        assert_eq!(k.get_logo_color(), Color::from_rgb_u8(0, 255, 0));
        assert_eq!(k.get_charge_limit(), 80);
        assert_eq!(k.get_live_charge_limit(), 100, "status displays the active limit");
        assert!(k.invoke_valid_hex("#00fF00".into()));
        assert!(!k.invoke_valid_hex("#00gg00".into()));
        assert!(k.get_kbd_pending() && k.get_logo_pending() && k.get_battery_pending());

        k.invoke_cancel_page(2);
        assert_eq!(k.get_logo_color(), Color::from_rgb_u8(255, 0, 0));
        assert!(!k.get_logo_pending());
        k.invoke_apply_page(1);
        k.invoke_apply_page(1);
        assert_eq!(k.get_applying_page(), 1);
        assert_eq!(
            rx.try_recv(),
            Ok(Command::ApplyPage {
                profile: Some("daily".into()),
                settings: Settings::from([
                    ("kbd.brightness".into(), Value::Int(45)),
                    ("kbd.effect".into(), Value::str("wave")),
                ]),
            })
        );
        assert!(rx.is_empty());
        handle(&app, Event::SettingFailed("kbd.effect".into(), "denied".into()), &controls);
        snap.state.insert("kbd.brightness".into(), Value::Int(45));
        refresh(&snap, Refresh { page: Some(PageResult::Readback), ..Default::default() });
        assert_eq!(k.get_toasts().row_data(0).unwrap().key, "kbd.effect");
        assert_eq!(k.get_applying_page(), 0);
        assert!(k.get_kbd_pending());
        k.invoke_apply_page(1);
        assert_eq!(
            rx.try_recv(),
            Ok(Command::ApplyPage {
                profile: Some("daily".into()),
                settings: Settings::from([("kbd.effect".into(), Value::str("wave"))]),
            })
        );
        snap.state.insert("kbd.effect".into(), Value::str("wave"));
        refresh(&snap, Refresh { page: Some(PageResult::Readback), ..Default::default() });
        assert!(!k.get_kbd_pending());
        k.invoke_apply_profile("studio".into());
        assert_eq!(rx.try_recv(), Ok(Command::ApplyProfile("studio".into())), "battery is global");

        k.invoke_set_text("kbd.effect".into(), "static".into());
        k.invoke_set_color_hex("kbd.zone1".into(), "#000000".into());
        assert!(k.get_zones().row_data(0).unwrap().known);
        snap.active_profile = "studio".into();
        refresh(&snap, Refresh::default());
        assert!(!k.get_kbd_pending());
        assert!(!k.get_zones().row_data(0).unwrap().known);
        assert_eq!(k.get_toasts().row_data(1).map(|t| t.kind), Some(3));
        k.invoke_apply_page(3);
        assert_eq!(
            rx.try_recv(),
            Ok(Command::ApplyPage {
                profile: None,
                settings: Settings::from([("battery.charge_limit".into(), Value::Int(80))]),
            })
        );

        handle(&app, Event::Disconnected("service gone".into()), &controls);
        assert!(!k.get_connected());
        assert_eq!(k.get_applying_page(), 0);
        k.invoke_apply_page(3);
        refresh(&snap, Refresh::default());
        assert!(rx.is_empty(), "no automatic replay after reconnect");
        assert!(k.get_battery_pending(), "an interrupted Apply can be retried");
        k.invoke_apply_page(3);
        assert!(matches!(rx.try_recv(), Ok(Command::ApplyPage { profile: None, .. })));
        snap.state.insert("battery.charge_limit".into(), Value::Int(80));
        refresh(&snap, Refresh { page: Some(PageResult::Readback), ..Default::default() });
        assert_eq!(k.get_live_charge_limit(), 80);
        assert!(!k.get_battery_pending());
    }
}
