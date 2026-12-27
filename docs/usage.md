# Using Kestrel

[Install Kestrel](../README.md#installation) · [Check compatibility](compatibility.md) · [Remove Kestrel](compatibility.md#deployment-and-recovery)

Open **Kestrel** from the application menu. In a terminal, use `kestrel-acer`
for the Arch package or `kestrel` for a source installation.
The features below describe full support on the PHN16-72. For older laptops,
see [experimental support](compatibility.md#limited-installation).

## Desktop app

The app follows the system language until you choose **ID** (Indonesian) or **EN** (English)
in the top bar. The choice takes effect immediately and is remembered in
your user configuration directory. The app uses the
same system D-Bus and polkit checks as the CLI. Never run the GUI with sudo.

On **Performance**, mode and fan changes take effect immediately. Choose
Auto, Manual or Max for each supported fan. Manual reveals a speed slider.
Quiet and Eco return both fans to firmware control. RPM can still vary with
temperature. The mode key preference also takes effect immediately.

### Applying changes

**Keyboard**, **Logo** and **Battery** each keep a separate draft as you
navigate. **Apply** sends changes on the current page. **Cancel** restores
its last reading. Battery thresholds persist separately. Calibration requires
its own confirmation and starts independently of Apply. The Battery page
reads the calibration flag from the driver. Keep the charger connected.
The percentage indicates charge level. The driver provides no cycle progress
or reason for a cycle ending.

### Lighting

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

### Profiles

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
| Setup says the laptop is unsupported | Run `./install.sh --lang en --check`. Compare the exact model code with the [model list](compatibility.md#legacy-acer-models). |
| Fan sliders are locked | Quiet and Eco use automatic cooling. On a fully supported laptop, select Balanced, Performance or Turbo, then Manual. |
| The app cannot reach the service | Run `systemctl status kestreld` and `journalctl -u kestreld -b`. |
| The driver fails to load | Check `dkms status`, matching kernel headers and module signing. See [deployment and recovery](compatibility.md#deployment-and-recovery). |

To report a compatibility issue, run
`./install.sh --lang en --check > kestrel-check.txt` and review the file
before [opening an issue](https://github.com/RDTUTORIAL/Kestrel/issues).
The installer excludes serial numbers and UUIDs and never uploads the report.
