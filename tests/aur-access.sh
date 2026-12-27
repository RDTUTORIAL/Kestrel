#!/usr/bin/env bash
# Synthetic sysfs. Never call the host's service manager or module loader.
set -euo pipefail
cd "$(dirname "$0")/.."
source tools/compatibility.sh
source packaging/aur/kestrel-acer-check
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
sys=$tmp/sys
dmi=$sys/class/dmi/id
platform=$sys/firmware/acpi
wmi=$sys/bus/wmi/devices
dev=$sys/devices/platform/kestrel-wmi
module=$sys/module/kestrel_wmi
fan=$sys/class/hwmon/hwmon1
provider=$sys/class/platform-profile/platform-profile-0
mkdir -p "$dmi" "$platform" "$wmi" "$provider" "$fan" "$module/parameters" "$dev/driver"
echo Acer > "$dmi/sys_vendor"
echo acer-wmi > "$provider/name"
echo balanced > "$platform/platform_profile"
echo 'quiet balanced performance' > "$platform/platform_profile_choices"
echo acer > "$fan/name"
touch "$fan"/{fan1_input,fan2_input,pwm1,pwm2,pwm1_enable,pwm2_enable}
sed -n 's/^PACKAGE_VERSION="\([0-9.]*\)"$/\1/p' driver/dkms.conf > "$module/version"
echo static > "$dev/kbd_effect"
for guid in $(awk '/^#define KESTREL_GUID_(GAMING|APGE|BATT)[[:space:]]/ {gsub(/"/,"",$3);print $3}' driver/kestrel.h); do
    mkdir "$wmi/$guid-00"
done
modprobe() { echo "$*" >> "$tmp/modules"; }
systemctl() { echo "$*" >> "$tmp/services"; [[ $1 == show ]] || return 3; echo "${power_state:-not-found}"; }
expect() {
    local result=0
    echo "$2" > "$dmi/product_name"
    : > "$tmp/modules"
    : > "$tmp/services"
    (validate_access "$sys" "$3") > "$tmp/log" 2>&1 || result=$?
    if [[ $result != "$1" ]]; then cat "$tmp/log"; echo "Unexpected result for $2 / $3"; exit 1; fi
    if [[ $3 != *" full" ]]; then test ! -s "$tmp/services"; fi
}
expect 1 'Predator PHN16-72' ''
expect 1 'Predator PHN16-720' 'PHN16-72 full'
expect 1 'Nitro AN515-57' 'AN515-57 full'
expect 1 'Nitro AN515-57' 'AN515-58 rgb'
expect 1 'Nitro AN515-57' 'AN515-57 rgb+mode'
expect 1 'Nitro AN515-57' 'AN515-57 rgb'
echo AN515-57 > "$module/parameters/legacy_rgb"
expect 0 'Nitro AN515-57' 'AN515-57 rgb'
grep -qx 'kestrel_wmi legacy_rgb=AN515-57' "$tmp/modules"
echo PH315-52 > "$module/parameters/legacy_rgb"
expect 0 'Predator PH315-52' 'PH315-52 rgb+mode'
expect 0 'Predator PH315-52' 'PH315-52 mode'
test ! -s "$tmp/modules"
expect 1 'Predator PH315-52' 'PH315-52 mode extra'
echo other > "$provider/name"
expect 1 'Predator PH315-52' 'PH315-52 mode'
expect 0 'Predator PHN16-72' 'PHN16-72 full'
power_state=loaded expect 1 'Predator PHN16-72' 'PHN16-72 full'
echo stale > "$module/version"
expect 1 'Predator PHN16-72' 'PHN16-72 full'
expect 1 'Predator PH315-52' 'PH315-52 rgb'
echo 'Full and limited package access checks passed'
