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
    check_hardware "$sys" "${kernel_for_test:-7.2.4}" > "$tmp/report" || code=$?
    if [[ $code != "$1" ]] || ! grep -Fq "$2" "$tmp/report" || grep -q PRIVATE "$tmp/report"; then
        cat "$tmp/report"
        exit 1
    fi
}
expect 0 'PHN16-72'
for name in 'Predator PHN16-720' 'Predator PH315-520' ''; do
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
scope=full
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

# Fixed expectations independent of driver/models.h.
mkdir -p "$sys/class/platform-profile/platform-profile-0"
echo acer-wmi > "$sys/class/platform-profile/platform-profile-0/name"
rm -rf "$fan" "$wmi"/{61EF*,7977*}
kernel_for_test=7.2.4
check_group() {
    local expected=$1 model
    shift
    for model; do
        if [[ $model == AN* ]]; then echo "Nitro $model"; else echo "Predator $model"; fi > "$dmi/product_name"
        if [[ $expected == blocked ]]; then expect 1 'diagnostic only'; else expect 0 "limited: $expected"; fi
    done
}
check_group rgb+mode PH315-52 PH315-53 PH315-54 PH317-53 PHN18-71 PT315-51 PT316-51 PT515-51
check_group rgb AN515-45 AN515-55 AN515-56 AN515-57 AN515-58 AN517-41 PT314-51 PT314-51s PT516-52s PH517-61
check_group mode PH315-55 PT314-52s PT316-51s
check_group blocked PH317-54 PH517-51 PH517-52 PH717-71 PH717-72 PT315-52 PT515-52 PT917-71
kernel_for_test=6.13.9
check_group blocked PH315-55
kernel_for_test=6.14.0
check_group mode PH315-55
mkdir "$sys/class/platform-profile/platform-profile-1"
check_group blocked PH315-55
check_group rgb PH315-52
rm -rf "$wmi"
check_group blocked AN515-58
echo 'All 29 legacy model gates and reduced feature sets passed'

(
    scope=mode
    model_code=PH315-55
    systemctl() { echo "$*" >> "$tmp/limited-services"; }
    activate_services
    if grep -q 'power-profiles-daemon' "$tmp/limited-services"; then exit 1; fi
    (cd "$tmp/pkg" && install_files "$tmp/limited")
    if grep -q 'Conflicts=power-profiles-daemon' "$tmp/limited/lib/systemd/system/kestreld.service"; then exit 1; fi
    confirm_scope <<<"PH315-55"
    if confirm_scope <<<"yes"; then exit 1; fi
    if confirm_scope <<<"PH315-54"; then exit 1; fi
    if verify_approval PH315-55 rgb+mode; then exit 1; fi
    if verify_approval PH315-54 mode; then exit 1; fi
    verify_approval PH315-55 mode
)
echo 'Limited service isolation and exact approval passed'

(
    scope=rgb+mode
    model_code=PH315-52
    rmdir "$sys/class/platform-profile/platform-profile-1"
    if grep -q 'PowerProfiles' "$tmp/limited/share/dbus-1/system.d/org.kestrel.Daemon1.conf"; then
        echo 'Limited package must leave the power policy alone'
        exit 1
    fi
    narrow_after_probe "$sys"
    [[ $scope == mode ]]
    scope=rgb
    if narrow_after_probe "$sys"; then exit 1; fi
    mkdir -p "$sys/devices/platform/kestrel-wmi" "$sys/module/kestrel_wmi/parameters"
    echo "$model_code" > "$sys/module/kestrel_wmi/parameters/legacy_rgb"
    echo '[static] wave' > "$sys/devices/platform/kestrel-wmi/kbd_effect"
    narrow_after_probe "$sys"
    [[ $scope == rgb ]]
)
echo 'Failed RGB probe narrows the approved subset or stops installation'
