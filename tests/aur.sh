#!/usr/bin/env bash
# Run from the checkout with a package archive built from packaging/aur.
set -euo pipefail
cd "$(dirname "$0")/.."
archive=$(realpath "${1:?pass the kestrel-acer .pkg.tar.zst}")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
# The CI checkout is mounted read-only.
(cd packaging/aur && BUILDDIR="$tmp" PKGDEST="$tmp" SRCDEST="$tmp" makepkg --printsrcinfo | diff -u .SRCINFO -)
bsdtar -xf "$archive" -C "$tmp"
usr=$tmp/usr
for bin in kestrel-acer kestrelctl kestreld; do test -x "$usr/bin/$bin"; done
test ! -e "$usr/bin/kestrel"
desktop=$usr/share/applications/org.kestrel.Kestrel.desktop
grep -qx Exec=kestrel-acer "$desktop"
desktop-file-validate "$desktop"
test ! -e "$tmp/.INSTALL"
test -x "$usr/bin/kestrel-acer-check"
grep -qx "blacklist kestrel_wmi" "$usr/lib/modprobe.d/kestrel-acer.conf"
test -r "$usr/lib/kestrel-acer/driver/models.h"
grep -q "PowerProfiles" "$usr/lib/kestrel-acer/power.conf"
if grep -q PowerProfiles "$usr/share/dbus-1/system.d/org.kestrel.Daemon1.conf"; then exit 1; fi
test ! -e "$usr/share/dbus-1/system-services/org.kestrel.Daemon1.service"
unit=$usr/lib/systemd/system/kestreld.service
grep -qx 'ExecStartPre=/usr/bin/kestrel-acer-check --start' "$unit"
if grep -q '^Conflicts=' "$unit"; then exit 1; fi
source tools/compatibility.sh
version=$(sed -n 's/^PACKAGE_VERSION="\([0-9.]*\)"$/\1/p' driver/dkms.conf)
for f in "${driver_files[@]}"; do cmp "$f" "$usr/src/kestrel-wmi-$version/${f##*/}"; done
echo 'Package inventory passed'
bash tests/aur-access.sh
