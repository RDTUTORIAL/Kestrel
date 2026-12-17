// SPDX-License-Identifier: GPL-3.0-or-later
//! The only layer that knows both the Slint controls and the daemon protocol.
use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use kestrel_core::{
    Rgb, Settings, Value,
    keys::{DIRECTIONS, KBD_EFFECTS, LOGO_EFFECTS},
};
use kestrel_hw::Hw;
use slint::{Color, ComponentHandle, Model, SharedString, Timer, TimerMode, VecModel};
use tokio::sync::mpsc::UnboundedSender;

use crate::{
    App, Kestrel, ProfileView, ToastView, Ui, ZoneView,
    bridge::{self, Bus, Command, Event, RuleValue},
    performance::Performance,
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
        cards.push(ProfileView {
            name: name.as_str().into(),
            summary: snapshot::profile_summary(values).into(),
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

fn render_performance(k: &Kestrel<'_>, p: &Performance) {
    k.set_live_mode(p.live_mode().into());
    k.set_mode(p.mode().into());
    k.set_fans_locked(p.locked());
    k.set_pending(p.pending());
    k.set_applying(p.applying);
    let (cpu, cpu_percent) = p.fan("fan.cpu");
    let (gpu, gpu_percent) = p.fan("fan.gpu");
    k.set_fan_cpu_mode(cpu as i32);
    k.set_fan_cpu_percent(cpu_percent as i32);
    k.set_fan_gpu_mode(gpu as i32);
    k.set_fan_gpu_percent(gpu_percent as i32);
}

fn render(k: &Kestrel<'_>, s: &Snapshot) {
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
    let int = |key| s.int(key).unwrap_or_default() as i32;
    let choice = |key, list: &[&str]| list.iter().position(|v| Some(*v) == s.text(key)).unwrap_or(0) as i32;
    k.set_fan_cpu_rpm(s.int("fan.cpu.rpm").unwrap_or(-1) as i32);
    k.set_fan_gpu_rpm(s.int("fan.gpu.rpm").unwrap_or(-1) as i32);
    k.set_kbd_brightness(int("kbd.brightness"));
    k.set_kbd_speed(int("kbd.speed"));
    k.set_kbd_direction(choice("kbd.direction", DIRECTIONS));
    k.set_kbd_timeout(int("kbd.timeout") == 30);
    k.set_kbd_effect(choice("kbd.effect", KBD_EFFECTS));
    let effect = s.text("kbd.effect").unwrap_or("static");
    k.set_kbd_uses_speed(snapshot::effect_uses_speed(effect));
    k.set_kbd_uses_direction(snapshot::effect_uses_direction(effect));
    k.set_kbd_uses_color(snapshot::effect_uses_color(effect));
    let read_color = |key: &str| snapshot::color_of(s.state.get(key)).map(color).unwrap_or_default();
    k.set_kbd_color(read_color("kbd.color"));
    let zones = (0..4).map(|i| zone(snapshot::zone_color(s, i, s.written_zones[i]))).collect::<Vec<_>>();
    k.set_zones(VecModel::from_slice(&zones));
    k.set_logo_color(read_color("logo.color"));
    k.set_logo_brightness(int("logo.brightness"));
    k.set_logo_effect(choice("logo.effect", LOGO_EFFECTS));
    k.set_logo_speed(int("logo.speed"));
    k.set_charge_limit(int("battery.charge_limit"));
    k.set_usb_floor(int("battery.usb_floor"));
    profiles(k, s);
    k.set_connected(true);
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
    k.set_battery_percent(reading.battery.as_ref().map_or(-1, |b| b.percent as i32));
    k.set_battery_status(reading.battery.map(|b| b.status).unwrap_or_default().into());
}

fn handle(app: &App, event: Event, performance: &Mutex<Performance>) {
    let k = app.global::<Kestrel>();
    let toast = match event {
        Event::Snapshot(s, refresh) => {
            let mut p = performance.lock().unwrap();
            let stale = p.refresh(&s, refresh);
            render_performance(&k, &p);
            drop(p);
            render(&k, &s);
            if !stale {
                return;
            }
            ToastView { kind: 3, ..Default::default() }
        }
        Event::Disconnected(reason) => {
            app.global::<Ui>().set_dialog(0);
            let mut p = performance.lock().unwrap();
            *p = Performance::default();
            render_performance(&k, &p);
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

fn edit(key: &str, value: Value, done: bool) -> Command {
    let settings = Settings::from([(key.to_owned(), value)]);
    if done { Command::Set(settings) } else { Command::SetSoon(settings) }
}

fn change_color(app: &App, key: &str, c: Color) {
    let k = app.global::<Kestrel>();
    match key {
        "logo.color" => k.set_logo_color(c),
        "kbd.color" => k.set_kbd_color(c),
        _ => {
            if let Some(i) = ZONES.iter().position(|z| *z == key) {
                let mut zones: Vec<_> = k.get_zones().iter().collect();
                zones[i] = ZoneView { known: true, color: c };
                k.set_zones(VecModel::from_slice(&zones));
            }
        }
    }
}

fn callbacks(app: &App, tx: UnboundedSender<Command>, performance: &Arc<Mutex<Performance>>) {
    let k = app.global::<Kestrel>();
    let sender = || {
        let tx = tx.clone();
        move |cmd| {
            let _ = tx.send(cmd);
        }
    };
    let editor = || {
        let weak = app.as_weak();
        let performance = performance.clone();
        move |edit: &dyn Fn(&mut Performance)| {
            if let Some(app) = weak.upgrade() {
                let mut p = performance.lock().unwrap();
                edit(&mut p);
                render_performance(&app.global::<Kestrel>(), &p);
            }
        }
    };
    let update = editor();
    k.on_set_mode(move |mode| update(&|p| p.set_mode(&mode)));
    let update = editor();
    k.on_set_fan(move |fan, index, percent| {
        update(&|p| p.set_fan(&fan, FanMode::from_index(index), percent.into()));
    });
    let update = editor();
    k.on_cancel_performance(move || update(&Performance::cancel));
    let update = editor();
    let send = sender();
    k.on_apply_performance(move || {
        update(&|p| {
            if let Some(apply) = p.apply() {
                send(Command::ApplyPerformance(apply));
            }
        });
    });
    let send = sender();
    k.on_set_int(move |key, value, done| send(edit(&key, Value::Int(value.into()), done)));
    let send = sender();
    k.on_set_text(move |key, value| send(edit(&key, Value::str(value.as_str()), true)));
    let weak = app.as_weak();
    let send = sender();
    k.on_set_color(move |key, c, done| {
        if let Some(app) = weak.upgrade() {
            change_color(&app, &key, c);
            send(edit(&key, Value::str(Rgb(c.red(), c.green(), c.blue()).to_hex()), done));
        }
    });
    let weak = app.as_weak();
    k.on_set_color_hex(move |key, hex| {
        if let (Some(app), Some(rgb)) = (weak.upgrade(), Rgb::parse_hex(&hex)) {
            app.global::<Kestrel>().invoke_set_color(key, color(rgb), true);
        }
    });
    let send = sender();
    k.on_set_all_zones(move |c| {
        let value = Value::str(Rgb(c.red(), c.green(), c.blue()).to_hex());
        send(Command::Set(ZONES.map(|key| (key.to_owned(), value.clone())).into()));
    });
    let send = sender();
    k.on_set_skip_eco(move |on| send(Command::SetRule("skip_eco_on_ac".into(), RuleValue::Flag(on))));
    let send = sender();
    k.on_set_rule(move |key, name| {
        send(Command::SetRule(key.to_string(), RuleValue::Name(name.to_string())))
    });
    let profile_sender = || {
        let performance = performance.clone();
        let send = sender();
        move |cmd| {
            if !performance.lock().unwrap().pending() {
                send(cmd);
            }
        }
    };
    let send = profile_sender();
    k.on_apply_profile(move |name| send(Command::ApplyProfile(name.to_string())));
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
    let performance = Arc::<Mutex<Performance>>::default();
    let state = performance.clone();
    let tx = bridge::spawn(bus_address.map_or(Bus::System, Bus::Address), move |event| {
        let state = state.clone();
        let _ = weak.upgrade_in_event_loop(move |app| handle(&app, event, &state));
    });
    callbacks(app, tx.clone(), &performance);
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
    use crate::Kestrel;
    use slint::ComponentHandle;

    #[test]
    fn performance_controls_stay_local_until_apply() {
        i_slint_backend_testing::init_integration_test_with_system_time();
        let app = App::new().unwrap();
        let _timer = attach(&app, Some("unix:path=/nonexistent/kestrel".into()), Path::new("/nonexistent"));
        let k = app.global::<Kestrel>();
        assert!(!k.get_connected());
        let performance = Arc::<Mutex<Performance>>::default();
        let refresh = |s: &Snapshot| {
            handle(
                &app,
                Event::Snapshot(Box::new(s.clone()), crate::performance::Refresh::Poll),
                &performance,
            )
        };
        let mut snap = Snapshot::default();
        snap.state.insert("fan.gpu.rpm".into(), Value::Int(0));
        refresh(&snap);
        assert_eq!(k.get_fan_cpu_rpm(), -1, "sensor missing");
        assert_eq!(k.get_fan_gpu_rpm(), 0, "fan stopped");

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        callbacks(&app, tx, &performance);
        snap.capabilities = vec!["mode".into(), "fan.cpu".into()];
        snap.state.insert("mode".into(), Value::str("balanced"));
        snap.state.insert("fan.cpu".into(), Value::str("auto"));
        refresh(&snap);
        k.invoke_set_mode("turbo".into());
        k.invoke_set_fan("cpu".into(), 1, 34);
        k.invoke_set_fan("cpu".into(), 1, 70);
        k.invoke_apply_profile("studio".into());
        k.invoke_save_profile("daily".into());
        assert!(rx.is_empty(), "edits stay local and block profile changes");
        snap.state.insert("fan.cpu.rpm".into(), Value::Int(2100));
        refresh(&snap);
        assert_eq!(k.get_fan_cpu_rpm(), 2100);
        assert_eq!(k.get_mode(), "turbo");
        assert_eq!(k.get_fan_cpu_percent(), 70);
        k.invoke_set_int("kbd.brightness".into(), 45, true);
        assert_eq!(rx.try_recv(), Ok(edit("kbd.brightness", Value::Int(45), true)));
        assert_eq!(k.get_live_mode(), "balanced");
        k.invoke_apply_performance();
        k.invoke_apply_performance();
        assert!(k.get_applying());
        let Command::ApplyPerformance(apply) = rx.try_recv().unwrap() else { panic!("expected Apply") };
        assert_eq!(
            apply.settings,
            Settings::from([("mode".into(), Value::str("turbo")), ("fan.cpu".into(), Value::Int(70)),])
        );
        assert!(rx.is_empty());
        handle(&app, Event::SettingFailed("fan.cpu".into(), "denied".into()), &performance);
        snap.state.insert("mode".into(), Value::str("turbo"));
        handle(
            &app,
            Event::Snapshot(Box::new(snap.clone()), crate::performance::Refresh::Applied),
            &performance,
        );
        assert_eq!(k.get_toasts().row_data(0).unwrap().key, "fan.cpu");
        assert!(!k.get_applying());
        assert!(k.get_pending());
        k.invoke_cancel_performance();
        assert_eq!(k.get_mode(), "turbo");
        assert_eq!(k.get_fan_cpu_mode(), 0);
        assert!(!k.get_pending());
        k.invoke_set_mode("balanced".into());
        snap.active_profile = "studio".into();
        refresh(&snap);
        assert!(!k.get_pending());
        assert_eq!(k.get_toasts().row_data(1).map(|t| t.kind), Some(3));
    }
}
