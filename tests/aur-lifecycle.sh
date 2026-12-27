#!/usr/bin/env bash
# Only inside a disposable rootless Podman Arch container with linux, matching
# headers and the package dependencies. Pass two archives in version order.
set -euo pipefail
[[ -f /run/.containerenv && $EUID == 0 && $(awk 'NR==1 {print $2}' /proc/self/uid_map) != 0 ]] ||
    { echo 'Requires a disposable rootless Podman container' >&2; exit 1; }
[[ $# == 2 && -f $1 && -f $2 && ! -e /etc/kestrel && ! -e /usr/bin/kestreld ]]
# The Arch container excludes documentation by default. Exercise the full payload.
config=$(mktemp)
trap 'rm -f "$config"' EXIT
sed '/^NoExtract[[:space:]]/s| usr/share/doc/\*||g' /etc/pacman.conf > "$config"
old=$(pacman -Qp "$1")
new=$(pacman -Qp "$2")
[[ $old == 'kestrel-acer '* && $new == 'kestrel-acer '* ]]
[[ $(vercmp "${new#* }" "${old#* }") == 1 ]]
echo manual > /usr/bin/kestreld
if pacman --config "$config" -U --noconfirm "$1" >/tmp/manual-conflict.log 2>&1; then exit 1; fi
grep -F '/usr/bin/kestreld' /tmp/manual-conflict.log
grep -qx manual /usr/bin/kestreld
rm /usr/bin/kestreld
mkdir /etc/kestrel
echo '# existing profile' > /etc/kestrel/kestrel.toml
for archive in "$@"; do
    pacman --config "$config" -U --noconfirm "$archive"
    [[ $(pacman -Q kestrel-acer) == "$(pacman -Qp "$archive")" ]]
    pacman --config "$config" -Qkk kestrel-acer
    test -s /usr/share/doc/kestrel-acer/README.md
    dkms status | grep -E '^kestrel-wmi/.*: installed$'
    kernel=$(cat /usr/lib/modules/*/build/include/config/kernel.release)
    modprobe -S "$kernel" -D kestrel_wmi | grep -F kestrel_wmi.ko
    automatic=$(modprobe -S "$kernel" -D -b 'dmi:svnAcer:pnPredatorPHN16-72:')
    [[ $automatic != *kestrel_wmi* ]]
    grep -qx '# existing profile' /etc/kestrel/kestrel.toml
    test ! -e /etc/kestrel/hardware-access
    test ! -L /etc/systemd/system/power-profiles-daemon.service
    test ! -L /etc/systemd/system/multi-user.target.wants/kestreld.service
    if kestrel-acer-check --start; then exit 1; fi
    kestreld --version
    # v0.1.1 connects before parsing --help. Use a private bus in the container.
    dbus-run-session -- bash -c 'DBUS_SYSTEM_BUS_ADDRESS=$DBUS_SESSION_BUS_ADDRESS kestrelctl --help' > /tmp/kestrel-help
    grep -q '^Usage: kestrelctl' /tmp/kestrel-help
    systemd-analyze verify kestreld.service
done
pacman -R --noconfirm kestrel-acer
test ! -e /usr/bin/kestrel-acer
test ! -e /usr/lib/systemd/system/kestreld.service
status=$(dkms status)
if grep -q '^kestrel-wmi/' <<<"$status"; then exit 1; fi
grep -qx '# existing profile' /etc/kestrel/kestrel.toml
echo 'Manual conflict, installation, upgrade, DKMS, removal and profile retention passed'
