# Kestrel compatibility

Run `./install.sh --check` from a trusted checkout on the laptop as a regular
user. The check reads hardware and software information without loading a
module, writing firmware settings, contacting sudo or uploading a report.
It exits with 0 for a preflight pass, 1 for blockers, and 2 for invalid options.
Use `./install.sh --list` for the model list and maximum supported feature sets.

## Installation checks

Use `./install.sh --lang id` or `./install.sh --lang en` to select the language.
Place the language before any other option, as in `./install.sh --lang id --list`.
Technical diagnostics remain in English. Set `NO_COLOR=1` to disable terminal
colours. Redirected output is always plain text.

Setup looks for installed executables in `/usr/bin`, systemd, D-Bus and polkit
files, the application menu entry and icon, and a driver for the running
kernel where required. Running the app from a checkout does not install it.

- A complete installation exits without confirmation, compilation or sudo.
  If the service is inactive, check `systemctl status kestreld`.
- A partial installation lists missing components. For example, restoring a
  shortcut alone skips both Cargo and DKMS and leaves the service running.
- A new installation checks compatibility before asking for confirmation.
  Press Enter to cancel. Limited installations require the exact model code.

The check uses file presence, size and executable permissions. It does not
compare versions, verify binary integrity or automatically update software.
Use `--check` for hardware diagnostics even if setup reports a complete install.

## Tested hardware

| Laptop | Firmware and OS tested | Evidence |
|---|---|---|
| Acer Predator Helios Neo 16 PHN16-72 | V1.10, Arch Linux, kernel 7.2.4 | Physical laptop. Performance profiles, fan control, keyboard, lid logo and battery interfaces. See [hardware measurements](hardware/acer-gaming-wmi.md). |

The installer, driver and daemon share the exact DMI registry in
[models.h](../driver/models.h). Full PHN16-72 installations require the
Gaming, APGe and Battery WMI interfaces. The installer also requires platform
profiles and dual fan RPM and PWM controls supplied by the stock kernel.
A positive check cannot guarantee every firmware function, successful module
signing, or completion of a battery calibration cycle.

On another laptop, save `./install.sh --check > kestrel-check.txt`. Review the
output and include the model, kernel, distribution, available modes, fan and
WMI results when requesting verification. No serial, UUID or firmware dump is
needed. Adding a model requires hardware tests of the features it exposes.
Matching GUIDs alone cannot establish the format of a firmware command.

## Linux distributions

| Environment | Evidence from this revision |
|---|---|
| Arch Linux x86_64, 7.2.4-arch1-2 | Live hardware check, module and Rust release builds, staged install. Prior Kestrel stack running on the laptop. |
| Debian 13 x86_64 | Container checks and DKMS build and installation for 6.12.122+deb13-amd64. This kernel lacks the power supply extension API, so Kestrel omits its charge threshold extension. |
| Ubuntu 24.04 x86_64 | Container checks and staged file layout. Separate driver build with Ubuntu 6.8.0-155-generic headers and Arch GCC 16.2.1. BTF skipped without vmlinux. |
| Fedora 45 x86_64 | Container checks, staged file layout and driver build for 7.2.11-300.fc45.x86_64. BTF generation skipped without vmlinux. |
| Other systemd distributions | Capability checks only. No distro-specific verification. |

Container checks exercise the shell scripts, refusal paths and simulated
hardware. They share the host kernel. Compiling against distribution headers
does not load the module, start system services or test the desktop on that OS.
For full support the running kernel must expose Acer fans and platform profiles
even when the custom driver compiles. A newer distribution kernel may be
necessary. Systems without systemd or with an immutable /usr need other
packaging.

## Setup

Use a graphical Linux installation with Bash, sudo, polkit, a system D-Bus
and systemd. Install a current Rust toolchain with Cargo (both 1.95 or later)
using your distribution or [rustup](https://rustup.rs/). The first build
downloads locked Rust dependencies. Check the output of `rustc --version`
and `cargo --version` as the user who will run the installer.

Run `./install.sh --check` for package suggestions when prerequisites are
missing. Choose only the command for your distribution and kernel.

```sh
# Arch, standard linux package. Use linux-lts-headers for linux-lts.
sudo pacman -S --needed base-devel dkms linux-headers polkit

# Debian or Ubuntu
sudo apt install build-essential dkms openssl linux-headers-$(uname -r) pkg-config polkitd libxkbcommon0 libwayland-client0 libgl1

# Fedora
sudo dnf install gcc gcc-c++ make dkms openssl kernel-devel-$(uname -r) pkgconf-pkg-config polkit libxkbcommon wayland-libs libglvnd-glx
```

If Secure Boot or kernel lockdown requires signed modules, follow the
distribution procedure to enroll a trusted DKMS signing key first. The check
can flag kernel enforcement but cannot establish key trust. The installer
does not change firmware security settings.

If the legacy facer module is loaded, the installer stops. Follow the
original project's removal instructions, restore stock acer_wmi and reboot
if you decide to switch. Before a full install, resolve active TuneD,
tuned-ppd or TLP conflicts. Only a full install replaces and masks
power-profiles-daemon when present.

## Limited installation

The [model table](#legacy-acer-models) describes evidence from the earlier
project. All 29 remain unverified on physical hardware with Kestrel.
The maximum eligible features are both RGB and mode for eight models, RGB
alone for ten, and mode alone for three. Eight get diagnostics only.
The probe can narrow those choices further.

- **rgb** requires Gaming WMI. This result is provisional until the driver
  successfully reads and parses a four-zone keyboard response. Some ECs
  accept commands without displaying the requested colour. PT314-51s is
  a known example in the earlier project. Kestrel makes no direct EC writes.
- **mode** requires the sole platform profile provider to be acer-wmi and
  offer both balanced and performance. The current profile must be readable.
  PH315-55 requires kernel 6.14 or later. The partial PH517-61 Turbo report
  does not qualify. These are Linux kernel profiles. There is no vendor Turbo
  button emulation or direct fan control.
- **rgb+mode** includes both. If the RGB driver cannot bind but modes remain
  available, installation may continue with modes only. If no feature
  qualifies, the installer stops before changing services. A failed probe
  can leave DKMS files behind.

Run the check and verify the exact code shown for your laptop. To opt in,
type that code at the install prompt. A generic yes cannot grant limited
access. The privileged step verifies the same code and feature set again.
The final grant is in `/etc/kestrel/hardware-access`. RGB also uses an exact
driver option in `/etc/modprobe.d/kestrel-legacy.conf`. Mode-only installation
skips the DKMS build and needs no kernel headers. Rerunning setup
keeps existing permissions.
It does not automatically grant newly available features.

The limited daemon leaves desktop power services in place. It never
automatically restores a mode at startup, when changing chargers or on resume.
Your desktop may still change it. Select Balanced or Kernel performance, or
apply a profile explicitly. In the existing CLI and saved profiles,
`mode=balanced` selects kernel balanced and `mode=turbo` selects kernel
performance. The older `mode=performance` value refers to balanced-performance
and stays blocked. Unsupported entries are reported and skipped when
applying profiles. Saving a profile keeps unavailable settings intact.
Fan, lid logo, keyboard timeout, charge limit, calibration, USB, power rules
and CPU energy preference writes are disabled.

## Deployment and recovery

**Installed with pacman?** Use the [Arch package recovery steps](../packaging/aur/README.md#recovery-and-removal).
The following instructions apply only to manual installations.

After a passing check, close the GUI, wait for any calibration to finish
and run `./install.sh`. Confirm only from a checkout you trust. The trial
kernel build and Cargo run as the desktop user. The privileged step repeats
hardware checks and verifies the list of missing components. It installs
missing files under /usr and activates the service when service setup is
needed. Driver installation also builds and loads the module using DKMS.
Profiles under /etc/kestrel are preserved.

If deployment fails, some files or a DKMS installation can remain. Check
`dkms status`, `journalctl -k -b`, and `journalctl -u kestreld -b`. Fix the
reported problem and rerun the installer to add missing files. If all files
are present but startup failed, inspect the service logs before restarting it.
If a previous driver is needed,
use its exact version from `dkms status` and your original sources. The
installer refuses to overwrite differing sources with the same version.

To remove the daemon and CLI and revoke limited access,
use `tools/uninstall-daemon.sh`. Full installs also restore the desktop power service when available. Without `--purge` it keeps profiles. The
launcher and driver are separate. After closing the GUI, stopping the daemon
and finishing calibration, remove this version with the following commands.
Skip the first two lines if you only installed kernel modes.

```sh
sudo modprobe -r kestrel_wmi
sudo dkms remove kestrel-wmi/0.2.1 --all
sudo rm -f /usr/bin/kestrel /usr/share/applications/org.kestrel.Kestrel.desktop \
    /usr/share/icons/hicolor/scalable/apps/org.kestrel.Kestrel.svg
```

## Legacy Acer models

These 29 machines appear in the [older project's compatibility table](https://github.com/JafarAkhondali/acer-predator-turbo-and-rgb-keyboard-linux-module/blob/e97bb6354e4366c0d97121bedec19d536323108d/README.md).
The groups describe test reports for that project's Turbo and keyboard RGB
features only. See [limited installation](#limited-installation) for the corresponding Kestrel controls.

| Legacy test evidence | Models |
|---|---|
| Turbo and RGB | PH315-52, PH315-53, PH315-54, PH317-53, PHN18-71, PT315-51, PT316-51, PT515-51 |
| RGB only | AN515-45, AN515-55, AN515-56, AN515-57, AN515-58, AN517-41, PT314-51, PT314-51s, PT516-52s |
| RGB and partial Turbo | PH517-61 |
| Turbo only | PH315-55 (kernel 6.14+), PT314-52s, PT316-51s |
| Neither feature marked tested | PH317-54, PH517-51, PH517-52, PH717-71, PH717-72, PT315-52, PT515-52, PT917-71 |
