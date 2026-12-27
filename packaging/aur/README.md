# Kestrel for Arch Linux

Prebuilt packages for x86_64 are available on [GitHub Releases](https://github.com/RDTUTORIAL/Kestrel/releases/latest). The desktop entry is **Kestrel**. Run
`kestrel-acer` as your desktop user. The unrelated `kestrel` executable
belongs to a different project.

## Before installing

The package includes DKMS sources. Install headers matching each kernel
that needs the driver (for example `linux-headers` or `linux-lts-headers`).
With Secure Boot, check DKMS key enrollment. Mode-only access needs no
Kestrel module. Missing headers may cause the Arch DKMS hook to skip a kernel.

For a manual Kestrel installation, close the app, finish any calibration
and back up /etc/kestrel first. Follow the [manual removal guide](https://github.com/RDTUTORIAL/Kestrel/blob/v0.1.1/docs/compatibility.md#deployment-and-recovery)
from the matching checkout, without --purge. Only remove the old GUI if
it belongs to your manual installation. Check for leftover unowned files
in /usr/src/kestrel-wmi-0.2.1 and /usr/share/licenses/kestrel-gui.
Stop on file conflicts. Never force overwrites or mix installers.

For a prebuilt package, verify its .sha256 file and install the matching
.pkg.tar.zst with `sudo pacman -U`. To build from the recipe instead,
review PKGBUILD and the check script, install base-devel and run
`makepkg -si` as an ordinary user in a copy of this directory. Neither
method enables the daemon. Do not run the upstream install.sh.

## Check support

Run `kestrel-acer-check` without sudo. Stop if it fails. Verify `dkms status`
for your running kernel before full or RGB activation. Approval checks the
exact model and scope again, and may load the module. Starting the service
can apply saved settings. Review existing profiles before starting it.

### Experimental access

Only approve the exact code and scope printed on your own laptop. For
example, **only** on an AN515-57 reporting rgb, run:

```sh
sudo kestrel-acer-check --approve AN515-57 rgb
```

A combined rgb+mode candidate can request mode alone to skip RGB probing.
If your hardware capabilities change, check again before reapproving.
Limited mode leaves desktop power management in place. Do not perform the
full handover below. No fan, logo or battery control is granted.

### Full access on the Predator PHN16-72

Kestrel will manage desktop power profiles. First record the current active
and enabled states of power-profiles-daemon.service. Resolve active tuned,
tuned-ppd or TLP installations before proceeding. Only if replacing an
installed power-profiles-daemon, run `sudo systemctl mask --now power-profiles-daemon.service`.
If any step fails, follow the recovery steps below immediately.

```sh
sudo kestrel-acer-check --approve PHN16-72 full
sudo mkdir -p /etc/dbus-1/system.d
sudo ln -s /usr/lib/kestrel-acer/power.conf /etc/dbus-1/system.d/kestrel-acer-power.conf
sudo systemctl reload dbus.service
```

### Start after approval

```sh
sudo systemctl enable --now kestreld.service
systemctl is-active kestreld.service
kestrelctl status
```

On failure, inspect `journalctl -b -u kestreld.service` and recover before
retrying. After a kernel or driver upgrade check DKMS and reboot to use
the new module. A stale driver will block activation.

## Recovery and removal

Close Kestrel and finish any calibration. Run
`sudo systemctl disable --now kestreld.service` and remove the package
approval with `sudo rm -f /etc/kestrel/hardware-access`.
For a full handover only, remove the symlink you created above,
reload dbus.service and undo your own mask with
`sudo systemctl unmask power-profiles-daemon.service`. Start that service
again if it was previously active. Preserve pre-existing masks.
Use `sudo pacman -R kestrel-acer` to remove the package and reboot to clear
any loaded module. Profiles are retained. Do not use the manual uninstaller
for package-owned files.
