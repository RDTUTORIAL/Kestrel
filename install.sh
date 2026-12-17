#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$PATH:/usr/sbin:/sbin"
source tools/compatibility.sh

usage() {
    echo 'Usage: ./install.sh [--check | --list | --help]'
    echo 'Without options, check this laptop and ask before building and installing Kestrel.'
}

if (( $# > 1 )); then usage >&2; exit 2; fi
case ${1-} in
    --list) echo 'Kestrel tested models'; tested_models | tr '|' ' '; exit ;;
    --check) preflight; exit ;;
    -h|--help) usage; exit ;;
    '') ;;
    *) usage >&2; exit 2 ;;
esac
if (( EUID == 0 )); then
    echo 'Start ./install.sh without sudo. Only deployment needs root.' >&2
    exit 1
fi
preflight
if [[ $(cat /sys/devices/platform/kestrel-wmi/battery_calibration 2>/dev/null || true) == 1 ]]; then
    echo "Calibration is active. Wait for it to finish before upgrading the driver."
fi
echo 'This builds Kestrel and installs a DKMS driver, system daemon, CLI and desktop app.'
echo 'It replaces power-profiles-daemon (if present) and restarts Kestrel. Profiles are kept.'
echo 'Close the GUI before upgrading. Only proceed if you trust this checkout.'
read -r -p 'Build and install? [y/N] ' answer || exit 1
case $answer in
    y|Y|yes|YES) ;;
    *) echo 'Cancelled. No changes made.'; exit 0 ;;
esac

# Keep all build commands outside sudo. Check the actual kernel API before DKMS.
build=$(mktemp -d)
trap 'rm -rf "$build"' EXIT
cp "${driver_files[@]}" "$build/"
make -C "$build" -j4
cargo build --locked --release --target-dir target -p kestreld -p kestrelctl -p kestrel-gui
sudo -- bash tools/deploy.sh
