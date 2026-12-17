# Kestrel compatibility

Run `./install.sh --check` from a trusted checkout on the laptop as a regular
user. The check reads hardware and software information without loading a
module, writing firmware settings, contacting sudo or uploading a report.
It exits with 0 for a preflight pass, 1 for blockers, and 2 for invalid options.
Use `./install.sh --list` for the current hardware allowlist.

## Tested hardware

| Laptop | Firmware and OS tested | Evidence |
|---|---|---|
| Acer Predator Helios Neo 16 PHN16-72 | V1.10, Arch Linux, kernel 7.2.4 | Physical laptop. Performance profiles, fan control, keyboard, lid logo and battery interfaces. See [hardware measurements](hardware/acer-gaming-wmi.md). |

The installer and driver share exact DMI vendor and product names in
[models.h](../driver/models.h). Only tested pairs qualify. Both require the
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
The running kernel must expose both Acer fan controls and platform profiles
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

Remove a conflicting legacy facer installation using its own uninstall
instructions, restore the stock acer_wmi configuration and reboot. Resolve
active TuneD, tuned-ppd or TLP power management conflicts before installing.
The installer does not disable those services. It takes over the power
profiles interface and masks power-profiles-daemon when present.

## Deployment and recovery

After a passing check, close the GUI, wait for any calibration to finish
and run `./install.sh`. Confirm only from a checkout you trust. The trial
kernel build and Cargo run as the desktop user. The privileged step repeats
hardware checks, installs DKMS sources under /usr/src, loads the module,
installs the files under /usr and starts the service. DKMS also compiles the
module during installation. Profiles under /etc/kestrel are preserved.

If deployment fails, some files or a DKMS installation can remain. Check
`dkms status`, `journalctl -k -b`, and `journalctl -u kestreld -b`. Fix the
reported problem and rerun the installer. If a previous driver is needed,
use its exact version from `dkms status` and your original sources. The
installer refuses to overwrite differing sources with the same version.

To remove the daemon, CLI and restore power-profiles-daemon when available,
use `tools/uninstall-daemon.sh`. Without `--purge` it keeps profiles. The
launcher and driver are separate. After closing the GUI, stopping the daemon
and finishing calibration, remove this version with the following commands.

```sh
sudo modprobe -r kestrel_wmi
sudo dkms remove kestrel-wmi/0.1.1 --all
sudo rm -f /usr/bin/kestrel /usr/share/applications/org.kestrel.Kestrel.desktop \
    /usr/share/icons/hicolor/scalable/apps/org.kestrel.Kestrel.svg
```

## Legacy Acer models

These 29 machines appear in the [older project's compatibility table](https://github.com/JafarAkhondali/acer-predator-turbo-and-rgb-keyboard-linux-module/blob/e97bb6354e4366c0d97121bedec19d536323108d/README.md).
The groups describe test reports for that project's Turbo and keyboard RGB
features only. **All 29 are unverified for Kestrel and blocked by this installer.**

| Legacy test evidence | Models |
|---|---|
| Turbo and RGB | PH315-52, PH315-53, PH315-54, PH317-53, PHN18-71, PT315-51, PT316-51, PT515-51 |
| RGB only | AN515-45, AN515-55, AN515-56, AN515-57, AN515-58, AN517-41, PT314-51, PT314-51s, PT516-52s |
| RGB and partial Turbo | PH517-61 |
| Turbo only | PH315-55 (kernel 6.14+), PT314-52s, PT316-51s |
| Neither feature marked tested | PH317-54, PH517-51, PH517-52, PH717-71, PH717-72, PT315-52, PT515-52, PT917-71 |
