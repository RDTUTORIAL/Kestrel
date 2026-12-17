# Kestrel

Linux controls for Acer gaming laptops: performance modes, fans, keyboard RGB,
lid logo and battery care, with profiles that survive reboots and follow the
charger.

Kestrel has three parts:
- `kestrel_wmi`, a kernel driver for the lighting and battery features. Fans
  and performance modes stay with the kernel's own `acer_wmi` driver.
- `kestreld` and `kestrelctl`, a settings daemon and its command-line client.
  The daemon keeps profiles and replaces power-profiles-daemon only on full installations.
- `kestrel`, a Slint desktop app for the same daemon. It shows live temperatures
  and fan speeds and supports English and Indonesian.

Not affiliated with Acer. "Predator" is a trademark of Acer Inc.

## Check compatibility and install

The Acer Predator Helios Neo 16 **PHN16-72** is the only model verified on
hardware. Kestrel recognizes 29 older Acer models. Of these, 21 can qualify
for an experimental installation and eight receive diagnostics only.
See the [model list and Linux setup guide](docs/compatibility.md).

From a trusted checkout, use a regular user account on the laptop.

```sh
./install.sh --list    # show each model and its maximum scope
./install.sh --check   # read-only diagnosis, no sudo
./install.sh           # review and install missing components
./install.sh --lang id # use Indonesian (en for English)
```

Setup checks your laptop, shows what it will add and waits for confirmation.
Press Enter to cancel. A complete installation exits immediately without a
build, a password prompt or a service restart. Setup preserves existing
versions. It does not perform upgrades. See the [installation checks](docs/compatibility.md#installation-checks)
for details.

Unknown models receive a report and cannot install. Save a report with
`./install.sh --check > kestrel-check.txt`. Review it before sharing.
No information is uploaded. The report excludes serial numbers and UUIDs.

The source build needs Rust and Cargo 1.95+ and C/C++ tools. Full and RGB
installations also need DKMS and matching headers. Deployment requires
sudo, systemd, system D-Bus and polkit. It keeps existing profiles.

For a limited install, check the feature list and type the exact model code
when prompted. Keyboard RGB and kernel modes are evaluated independently.
The desktop power service stays active. Fan, logo, keyboard timeout and
battery controls are unavailable. Mode changes require a deliberate action.
The full-feature instructions below apply to the PHN16-72.
Before driver installation, close Kestrel and wait for battery calibration to finish.

## Desktop app

Open **Kestrel** from the application menu or run `kestrel`. The app follows
the system language until you choose **ID** (Indonesian) or **EN** (English)
in the top bar. The choice takes effect immediately and is remembered in
your user configuration directory. The app uses the
same system D-Bus and polkit checks as the CLI. Never run the GUI with sudo.

On **Performance**, mode and fan changes take effect immediately. Choose
Auto, Manual or Max for each supported fan. Manual reveals a speed slider.
Quiet and Eco return both fans to firmware control. RPM can still vary with
temperature. The mode key preference also takes effect immediately.

**Keyboard**, **Logo** and **Battery** each keep a separate draft as you
navigate. **Apply** sends changes on the current page. **Cancel** restores
its last reading. Battery thresholds persist separately. Calibration requires
its own confirmation and starts independently of Apply. The Battery page
reads the calibration flag from the driver. Keep the charger connected.
The percentage indicates charge level. The driver provides no cycle progress
or reason for a cycle ending.

Choose **Static** to edit the four keyboard zones individually or copy one
colour to all zones. Aurora, Sunset and Ocean fill all four zones at once.
Hatching indicates unknown colours. Pick a hue on the spectrum, then drag
in the colour field to set saturation and brightness. Swatches, RGB sliders
and hex input (such as `#00e5ff`) are also available. **Wave** offers Right
and Left on this keyboard. The other effects use firmware-defined motion. Logo
supports Static, Breathing and Neon. **Copy keyboard effect** copies a
Breathing or Neon preview once, scaling the speed to the logo’s range.
Apply each page separately. Animated previews approximate the
effects locally. Pausing a preview leaves the hardware running.

Use **Profiles → New profile** to name a snapshot of the applied mode,
both fans, keyboard (including known zone colours) and logo. **Save profile**
updates the active profile. Applying a profile restores its settings together.
Battery controls stay global. Apply or cancel lighting drafts before saving or
switching profiles. Use the matching daemon build
for enforcement outside the GUI, including the mode key, command line and
resume. Older Quiet and Eco profiles load with automatic cooling.

## Usage

```sh
kestrelctl status
kestrelctl mode turbo                        # eco quiet balanced performance turbo
kestrelctl set fan.cpu=max kbd.zone1=#ff0000 logo.brightness=0
kestrelctl profile save gaming
kestrelctl profile apply gaming
kestrelctl rules on_ac=gaming on_battery=daily
kestrelctl set battery.charge_limit=80
kestrelctl get                               # every key and its current value
```

Settings live in `/etc/kestrel/kestrel.toml`, which can also be edited by hand
(`kestrelctl reload`). On AC the mode key skips Eco, as the Windows app does;
turn that off with `kestrelctl rules skip_eco_on_ac=false`.

## Interface

| What | Where | Values |
|---|---|---|
| Keyboard brightness | `/sys/class/leds/kestrel::kbd_backlight/brightness` | 0–100 |
| Keyboard zone colour | `/sys/class/leds/kestrel::kbd_zone{1..4}/multi_intensity` | `R G B`, 0–255 each; zone 1 is leftmost; reads `0 0 0` until written |
| Keyboard effect | `/sys/devices/platform/kestrel-wmi/kbd_effect` | static breathing neon wave shifting zoom meteor twinkling |
| Effect speed | `…/kbd_speed` | 1–9 |
| Wave direction | `…/kbd_direction` | right left up down |
| Effect colour | `…/kbd_effect_color` | `R G B`; read from firmware at load, white if none |
| Keyboard idle timeout | `…/kbd_timeout` | 0 (always on) or 30 seconds |
| Lid logo colour | `/sys/class/leds/kestrel::logo/multi_intensity` | `R G B` |
| Lid logo brightness | `/sys/class/leds/kestrel::logo/brightness` | 0 (off)–100 |
| Lid logo effect | `…/logo_effect`, `…/logo_speed` | static breathing neon; 1–5 |
| Charge limit | `/sys/class/power_supply/BAT1/charge_control_end_threshold` | 80 or 100 |
| Battery calibration | `…/battery_calibration` | 1 start, 0 stop (keep the charger connected) |
| Power-off USB charging floor | `…/usb_charging` | 10, 20, 30 (% battery; this firmware does not allow turning it off) |

Fans: `/sys/class/hwmon/hwmon*/pwm{1,2}` and `pwm{1,2}_enable` from `acer_wmi`.
Modes: `/sys/firmware/acpi/platform_profile`.

These files are the driver's interface; with the daemon installed, use
`kestrelctl` instead so profiles stay in step.

## Development

```sh
bash tests/installer.sh # compatibility fixtures and simulated installation
bash tests/terminal-installer.sh # partial installation and repeat runs
make -C tests check     # unit tests for the payload encoders
make -C driver          # build against the running kernel
sudo tools/hwtest.sh    # interactive hardware test (module loaded)
cargo build --locked -p kestreld  # binary for the isolated GUI integration test
cargo test --locked --workspace  # needs dbus-daemon, no display or real hardware
cargo run --locked -p kestrel-gui --example screenshot -- target/screens id small
cargo clippy --workspace --all-targets -- -D warnings
sudo tools/daemon-hwtest.sh   # interactive test of the installed daemon
```

Before `insmod` of a local build, run `modprobe led-class-multicolor`
(modprobe/DKMS handle this automatically).

Hardware notes: `docs/hardware/acer-gaming-wmi.md`.

## License

The driver is GPL-2.0 (`LICENSE`). The Rust crates are
GPL-3.0-or-later (`LICENSE-GPL-3.0`).
