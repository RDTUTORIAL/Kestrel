#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
source tools/compatibility.sh
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
sys=$tmp/sys
dmi=$sys/class/dmi/id
fan=$sys/class/hwmon/hwmon7
wmi=$sys/bus/wmi/devices
mkdir -p "$dmi" "$fan" "$wmi" "$sys/firmware/acpi"
echo Acer > "$dmi/sys_vendor"
echo 'Predator PHN16-72' > "$dmi/product_name"
echo PRIVATE > "$dmi/product_serial"
echo acer > "$fan/name"
touch "$fan"/{fan1_input,fan2_input,pwm1,pwm2,pwm1_enable,pwm2_enable}
echo balanced > "$sys/firmware/acpi/platform_profile"
echo 'quiet balanced performance' > "$sys/firmware/acpi/platform_profile_choices"
for guid in 7A4DDFE7-5B5D-40B4-8595-4408E0CC7F56 61EF69EA-865C-4BC3-A502-A0DEBA0CB531 79772EC5-04B1-4BFD-843C-61E7F77B6CC9; do
    mkdir "$wmi/$guid-12"
done
expect() {
    local code=0
    check_hardware "$sys" > "$tmp/report" || code=$?
    if [[ $code != "$1" ]] || ! grep -Fq "$2" "$tmp/report" || grep -q PRIVATE "$tmp/report"; then
        cat "$tmp/report"
        exit 1
    fi
}
expect 0 'PHN16-72'
for name in 'Predator PHN16-720' 'Predator PH315-52' ''; do
    echo "$name" > "$dmi/product_name"
    expect 1 'untested'
done
echo 'Predator PHN16-72' > "$dmi/product_name"
echo OtherAcer > "$dmi/sys_vendor"
expect 1 'untested'
echo Acer > "$dmi/sys_vendor"
for path in "$wmi"/* "$fan/pwm2_enable" "$sys/firmware/acpi/platform_profile"; do
    mv "$path" "$tmp/missing"
    expect 1 'missing'
    mv "$tmp/missing" "$path"
done
for pair in arch:pacman debian:apt ubuntu:apt fedora:dnf unknown:DKMS; do
    hint=$(dependencies "${pair%:*}" 6.12)
    [[ $hint == *"${pair#*:}"* ]]
done
echo 'Hardware gates and distribution hints passed'
./install.sh --list | grep -F 'Acer Predator PHN16-72'
if ./install.sh --force >"$tmp/out" 2>&1; then exit 1; fi
grep -q Usage "$tmp/out"
if ./install.sh --check extra >"$tmp/out" 2>&1; then exit 1; fi
echo 'Installer arguments passed'

mkdir -p "$sys/module/facer"
expect 1 'facer'
rmdir "$sys/module/facer"
echo 'Legacy driver conflict detected'

# Exercise file staging without access to the host service manager.
source tools/deploy.sh
mkdir -p "$tmp/pkg/target/release"
ln -s "$PWD"/{data,crates,LICENSE-GPL-3.0} "$tmp/pkg/"
touch "$tmp/pkg"/target/release/{kestrel,kestreld,kestrelctl}
(
    cd "$tmp/pkg"
    install_files "$tmp/usr"
)
for bin in kestrel kestreld kestrelctl; do [[ -x $tmp/usr/bin/$bin ]]; done
for path in lib/systemd/system/kestreld.service share/applications/org.kestrel.Kestrel.desktop \
    share/icons/hicolor/scalable/apps/org.kestrel.Kestrel.svg \
    share/polkit-1/actions/org.kestrel.policy share/dbus-1/system.d/org.kestrel.Daemon1.conf \
    share/dbus-1/system-services/org.kestrel.Daemon1.service share/licenses/kestrel-gui/LICENSE-GPL-3.0; do
    [[ -s $tmp/usr/$path ]]
done
echo 'Staged desktop, CLI, service and policy files passed'

# Simulate only the service manager. Never start/stop a real service in tests.
(
    systemctl() {
        echo "$*" >> "$tmp/services"
        [[ $* != 'restart kestreld.service' || $fail_restart == no ]]
    }
    fail_restart=yes
    if activate_services; then exit 1; fi
    grep -qx 'start power-profiles-daemon.service' "$tmp/services"
    if grep -q '^mask ' "$tmp/services"; then exit 1; fi
    fail_restart=no
    activate_services
    grep -qx 'enable kestreld.service' "$tmp/services"
    grep -qx 'mask power-profiles-daemon.service' "$tmp/services"
)
echo 'Power service takeover and restart failure recovery passed'
