# Kestrel

Linux controls for Acer gaming laptops: keyboard RGB, lid logo, keyboard
timeout and battery care. Fans and performance modes are already handled by
the kernel's own `acer_wmi` driver; Kestrel adds the rest and runs next to it.

Not affiliated with Acer. "Predator" is a trademark of Acer Inc.

## Supported laptops

| Model | Status |
|---|---|
| Acer Predator Helios Neo 16 PHN16-72 | tested |

Other Acer gaming models may work with `modprobe kestrel_wmi force=1`. The
driver only reads from firmware when it loads, and only exposes what it finds.

## Install (driver)

Needs `dkms` and the headers for your kernel.

```sh
sudo tools/dkms-install.sh
```

The module then loads automatically at boot on supported models.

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

Settings are not kept across reboots yet; a user-space daemon will do that.

## Development

```sh
make -C tests check     # unit tests for the payload encoders
make -C driver          # build against the running kernel
sudo tools/hwtest.sh    # interactive hardware test (module loaded)
```

Before `insmod` of a local build, run `modprobe led-class-multicolor`
(modprobe/DKMS handle this automatically).

Hardware notes: `docs/hardware/acer-gaming-wmi.md`.

## License

GPL-2.0. See `LICENSE`.
