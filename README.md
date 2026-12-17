# Kestrel

Control performance, cooling, RGB lighting and battery settings on supported
Acer Predator and Nitro laptops running Linux. Use the desktop app in English
or Indonesian, or manage the same settings from the command line.

[Check compatibility](#will-it-work-on-my-laptop) · [Install](#install-kestrel) · [Use the app](#desktop-app) · [Troubleshoot](#troubleshooting) · [Remove Kestrel](docs/compatibility.md#deployment-and-recovery)

![Kestrel Performance page showing temperatures, Turbo mode and independent CPU and GPU fan sliders](docs/images/performance.png)

*The desktop app running with sample readings. Available controls depend on the laptop and its firmware.*

## Will it work on my laptop?

The **Acer Predator Helios Neo 16 (PHN16-72)** is the only model tested
directly with Kestrel. The installer also recognises 29 older Acer models
based on reports from the [earlier Acer Linux project](https://github.com/JafarAkhondali/acer-predator-turbo-and-rgb-keyboard-linux-module).

| Laptop | What the installer offers |
| --- | --- |
| PHN16-72 | Full installation after hardware checks. Includes performance modes, both fans, keyboard lighting, lid logo and battery controls. |
| 21 eligible older models | Experimental keyboard RGB, Linux power modes, or both. Each feature must pass its own checks. |
| 8 other listed models and any unknown model | A diagnostic report only. Installation is blocked. |

[Find your model code](docs/compatibility.md#legacy-acer-models) or run `./install.sh --lang en --list` after cloning.
On experimental models, mode changes require a user action. Fan, lid logo,
keyboard timeout and battery controls stay disabled.

Kestrel has been tested on a physical laptop running **Arch Linux**.
**Debian 13, Ubuntu 24.04 and Fedora 45** have container and build coverage.
See [Linux distributions](docs/compatibility.md#linux-distributions) for the
kernels and checks used on each system.

## Install Kestrel

### 1. Check your laptop

Open a terminal as your regular user. You need Git and Bash for this step.

```sh
git clone https://github.com/RDTUTORIAL/Kestrel.git
cd Kestrel
./install.sh --lang en --check
```

The check reads your laptop model, kernel and available hardware interfaces.
It does not ask for a password, load a driver or change settings.
If the model is unsupported, you can stop here.

### 2. Install any missing requirements

Follow the [package instructions for your distribution](docs/compatibility.md#setup)
and run the check again. A fresh build needs Rust and Cargo 1.95 or later,
C/C++ build tools, systemd, the system D-Bus, polkit and sudo.
Full and RGB installations also need DKMS and headers for the running kernel.
If Secure Boot requires signed modules, check your DKMS signing key first.

### 3. Review and confirm

Close any running Kestrel window and let battery calibration finish before
installing a driver. Start the installer **without sudo**.

```sh
./install.sh --lang en
```

Review the components listed for your laptop. Press **Enter** to cancel.
For full support, type **y** to continue. For experimental support, type
the exact model code displayed. The first build downloads dependencies
and can take several minutes. Setup requests administrator access when it
is ready to install the files.

> **Power management**
>
> A full installation replaces and masks `power-profiles-daemon` when present.
> Experimental installations leave the desktop power service running.

Open **Kestrel** from the application menu or run `kestrel` in a terminal.
Use `--lang id` for Indonesian installer instructions.

**Already installed?** Setup exits without rebuilding, prompting for a password
or restarting services when all components are present. A partial installation
offers to add only missing components. Existing versions and saved profiles
are preserved. Rerunning setup does not upgrade Kestrel.

## Desktop app

The app follows the system language until you choose **ID** (Indonesian) or **EN** (English)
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

## Command line

Inspect the current state without changing settings.

```sh
kestrelctl status
kestrelctl get
kestrelctl profile list
```

On a fully supported laptop, you can save your current settings as `daily`,
create a second profile and switch between them when the charger changes.
These commands change live settings and overwrite any profiles with the same names.

```sh
kestrelctl profile save daily
kestrelctl mode turbo
kestrelctl set fan.cpu=max kbd.zone1=#ff0000 logo.brightness=0
kestrelctl profile save gaming
kestrelctl profile apply gaming
kestrelctl rules on_ac=gaming on_battery=daily
```

Settings live in `/etc/kestrel/kestrel.toml`, which can also be edited by hand
(`kestrelctl reload`). On AC the mode key skips Eco, as the Windows app does.
Turn that off with `kestrelctl rules skip_eco_on_ac=false`.

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| Setup says the laptop is unsupported | Run `./install.sh --lang en --check`. Compare the exact model code with the [model list](docs/compatibility.md#legacy-acer-models). |
| Fan sliders are locked | Quiet and Eco use automatic cooling. On a fully supported laptop, select Balanced, Performance or Turbo, then Manual. |
| The app cannot reach the service | Run `systemctl status kestreld` and `journalctl -u kestreld -b`. |
| The driver fails to load | Check `dkms status`, matching kernel headers and module signing. See [deployment and recovery](docs/compatibility.md#deployment-and-recovery). |

To report a compatibility issue, run
`./install.sh --lang en --check > kestrel-check.txt` and review the file
before [opening an issue](https://github.com/RDTUTORIAL/Kestrel/issues).
The installer excludes serial numbers and UUIDs and never uploads the report.

## How Kestrel works

The Rust desktop app (`kestrel`) uses Slint. Both the app and `kestrelctl`
talk to `kestreld` over the system D-Bus. The daemon checks permissions
through polkit and manages profiles. The stock Linux `acer_wmi` driver
provides fan and performance controls. Kestrel's `kestrel_wmi` module
handles lighting and battery features.

<details>
<summary>Driver interfaces for developers</summary>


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

</details>

## Development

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

The interactive tests in [hwtest.sh](tools/hwtest.sh) and
[daemon-hwtest.sh](tools/daemon-hwtest.sh) require root and change real
hardware settings. Read the [hardware notes](docs/hardware/acer-gaming-wmi.md)
before using them.

## License

The driver is licensed under [GPL-2.0](LICENSE). The Rust crates are
licensed under [GPL-3.0-or-later](LICENSE-GPL-3.0).

Kestrel is an independent project and is not affiliated with Acer. Predator is a trademark of Acer Inc.
