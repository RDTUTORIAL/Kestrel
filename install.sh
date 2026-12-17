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
    --list) list_models; exit ;;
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
echo 'This builds and installs the daemon, CLI and desktop app. Profiles are kept.'
echo 'Close Kestrel first. Only proceed if you trust this checkout.'
if ! confirm_scope; then
    echo 'Cancelled. No changes made.'
    exit 0
fi

# Check the actual kernel API before installing any DKMS sources.
if [[ $scope != mode ]]; then
    build=$(mktemp -d)
    trap 'rm -rf "$build"' EXIT
    cp "${driver_files[@]}" "$build/"
    make -C "$build" -j4
fi
cargo build --locked --release --target-dir target -p kestreld -p kestrelctl -p kestrel-gui
sudo -- bash tools/deploy.sh "$model_code" "$scope"
