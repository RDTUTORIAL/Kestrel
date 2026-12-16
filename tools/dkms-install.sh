#!/usr/bin/env bash
# Install or reinstall kestrel_wmi through DKMS. Run as root.
set -euo pipefail

ver=$(sed -n 's/^PACKAGE_VERSION="\(.*\)"/\1/p' "$(dirname "$0")/../driver/dkms.conf")
src=/usr/src/kestrel-wmi-$ver
[[ -n $ver ]] || { echo "could not read PACKAGE_VERSION from driver/dkms.conf" >&2; exit 1; }
root=$(cd "$(dirname "$0")/.." && pwd)

dkms remove "kestrel-wmi/$ver" --all 2>/dev/null || true
rm -rf "$src"
install -d "$src"
cp "$root"/driver/{Kbuild,Makefile,dkms.conf} "$root"/driver/*.c "$root"/driver/*.h "$src"/
modprobe -r kestrel_wmi 2>/dev/null || true
dkms install "kestrel-wmi/$ver"
if ! modprobe kestrel_wmi; then
	echo "installed, but the module did not bind on this machine (unsupported model?)" >&2
	exit 1
fi
echo "installed kestrel-wmi $ver"
