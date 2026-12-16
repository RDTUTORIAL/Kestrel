#!/usr/bin/env bash
# Install or reinstall kestrel_wmi through DKMS. Run as root.
set -euo pipefail

ver=$(sed -n 's/^PACKAGE_VERSION="\(.*\)"/\1/p' "$(dirname "$0")/../driver/dkms.conf")
src=/usr/src/kestrel-wmi-$ver
root=$(cd "$(dirname "$0")/.." && pwd)

dkms remove "kestrel-wmi/$ver" --all 2>/dev/null || true
rm -rf "$src"
install -d "$src"
cp "$root"/driver/{Kbuild,Makefile,dkms.conf} "$root"/driver/*.c "$root"/driver/*.h "$src"/
dkms install "kestrel-wmi/$ver"
modprobe kestrel_wmi
echo "installed kestrel-wmi $ver"
