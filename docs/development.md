# Kestrel developer guide

[Back to Kestrel](../README.md) · [User guide](usage.md) · [Build requirements](compatibility.md#setup)

## How Kestrel works

The Rust desktop app (`kestrel`) uses Slint. Both the app and `kestrelctl`
talk to `kestreld` over the system D-Bus. The daemon checks permissions
through polkit and manages profiles. The stock Linux `acer_wmi` driver
provides fan and performance controls. Kestrel's `kestrel_wmi` module
handles lighting and battery features.

## Build and test

Run these commands from the repository root. The installer tests and the
Rust test suite use simulated hardware. The driver build needs matching
headers for the running kernel. See [setup](compatibility.md#setup) for
distribution packages.

```sh
bash tests/installer.sh # compatibility fixtures and simulated installation
bash tests/terminal-installer.sh # partial installation and repeat runs
make -C tests check     # unit tests for the payload encoders
make -C driver          # build against the running kernel
cargo build --locked -p kestreld  # binary for the isolated GUI integration test
cargo test --locked --workspace  # needs dbus-daemon, no display or real hardware
cargo run --locked -p kestrel-gui --example screenshot -- target/screens id small
cargo clippy --workspace --all-targets -- -D warnings
```

Before `insmod` of a local build, run `modprobe led-class-multicolor`
(modprobe/DKMS handle this automatically).

The interactive tests in [hwtest.sh](../tools/hwtest.sh) and
[daemon-hwtest.sh](../tools/daemon-hwtest.sh) require root and change real
hardware settings. Read the [hardware notes](hardware/acer-gaming-wmi.md)
before using them.

## Driver interfaces

| What | Where | Values |
|---|---|---|
| Keyboard brightness | `/sys/class/leds/kestrel::kbd_backlight/brightness` | 0–100 |
| Keyboard zone colour | `/sys/class/leds/kestrel::kbd_zone{1..4}/multi_intensity` | `R G B`, 0–255 each; zone 1 is leftmost. Reads `0 0 0` until written |
| Keyboard effect | `/sys/devices/platform/kestrel-wmi/kbd_effect` | static breathing neon wave shifting zoom meteor twinkling |
| Effect speed | `…/kbd_speed` | 1–9 |
| Wave direction | `…/kbd_direction` | right left up down |
| Effect colour | `…/kbd_effect_color` | `R G B`. Read from firmware at load, white if none |
| Keyboard idle timeout | `…/kbd_timeout` | 0 (always on) or 30 seconds |
| Lid logo colour | `/sys/class/leds/kestrel::logo/multi_intensity` | `R G B` |
| Lid logo brightness | `/sys/class/leds/kestrel::logo/brightness` | 0 (off)–100 |
| Lid logo effect | `…/logo_effect`, `…/logo_speed` | static breathing neon, 1–5 |
| Charge limit | `/sys/class/power_supply/BAT1/charge_control_end_threshold` | 80 or 100 |
| Battery calibration | `…/battery_calibration` | 1 start, 0 stop (keep the charger connected) |
| Power-off USB charging floor | `…/usb_charging` | 10, 20, 30 (% battery, this firmware does not allow turning it off) |

The `acer_wmi` driver exposes fan controls through
`/sys/class/hwmon/hwmon*/pwm{1,2}` and `pwm{1,2}_enable`. Linux exposes
performance modes through `/sys/firmware/acpi/platform_profile`.

With the daemon installed, use
`kestrelctl` instead so profiles stay in step.

## Licensing

The kernel driver uses [GPL-2.0](../LICENSE). The Rust crates use
[GPL-3.0-or-later](../LICENSE-GPL-3.0).
