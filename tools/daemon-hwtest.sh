#!/usr/bin/env bash
# Hardware test for the installed kestreld service. Run as root on the target
# laptop with kestrel_wmi loaded and tools/install-daemon.sh done. The
# profile active at the start is applied again at the end.
set -uo pipefail

PP=/sys/firmware/acpi/platform_profile
AC=$(grep -l Mains /sys/class/power_supply/*/type 2>/dev/null | head -1 | xargs -r dirname)
pass=0 fail=0 skip=0

[[ $EUID -eq 0 ]] || { echo "run as root"; exit 2; }
systemctl is-active -q kestreld || { echo "kestreld is not running"; exit 2; }

ok()  { echo "PASS  $1"; pass=$((pass + 1)); }
bad() { echo "FAIL  $1"; fail=$((fail + 1)); }
skp() { echo "SKIP  $1"; skip=$((skip + 1)); }
ask() { local a; read -r -p "      $1 [y/n] " a; [[ $a == y* ]]; }
eq()  { [[ $(cat "$1") == "$2" ]] && ok "$3" || bad "$3 (read $(cat "$1"), want $2)"; }
# Waits up to $3 seconds for file $1 to read $2.
waitfor() { local i; for ((i = 0; i < $3 * 10; i++)); do [[ $(cat "$1") == "$2" ]] && return 0; sleep 0.1; done; return 1; }

profile() { kestrelctl status | sed -n 's/^profile:  \([^ ]*\).*/\1/p'; }

start=$(profile)
echo "active profile at start: $start"

kestrelctl profile save hwtest-a >/dev/null && ok "profile save" || bad "profile save"
kestrelctl set mode=turbo fan.cpu=max fan.gpu=max >/dev/null && ok "set mode and fan" || bad "set mode and fan"
eq $PP performance "mode written"
eq /sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference performance "EPP written"
ask "Do both fans (left and right) spin up to full speed?" && ok "fan max" || bad "fan max"
kestrelctl set kbd.zone1=#ff0000 kbd.zone2=#ff0000 kbd.zone3=#ff0000 kbd.zone4=#ff0000 >/dev/null
ask "Is the whole keyboard red?" && ok "zones via daemon" || bad "zones via daemon"
kestrelctl profile save hwtest-b >/dev/null

kestrelctl profile apply hwtest-a >/dev/null && ok "profile apply" || bad "profile apply"
ask "Are both fans back to their earlier speed?" && ok "apply restores" || bad "apply restores"

kestrelctl profile apply hwtest-b >/dev/null
systemctl restart kestreld && sleep 2
[[ $(profile) == hwtest-b ]] && ok "restart keeps profile" || bad "restart keeps profile"
eq $PP performance "restart re-applies mode"

if command -v powerprofilesctl >/dev/null; then
	powerprofilesctl set power-saver && eq $PP quiet "powerprofilesctl set"
	[[ $(powerprofilesctl get) == power-saver ]] && ok "powerprofilesctl get" || bad "powerprofilesctl get"
else
	skp "powerprofilesctl"
fi

if [[ -n $AC ]] && ask "Test the charger rules now (you will unplug and replug it)?"; then
	kestrelctl rules on_ac=hwtest-b on_battery=hwtest-a >/dev/null
	echo "      Unplug the charger."
	waitfor "$AC/online" 0 60 && sleep 3
	[[ $(profile) == hwtest-a ]] && ok "battery rule" || bad "battery rule (profile $(profile))"
	echo "      Plug the charger back in."
	waitfor "$AC/online" 1 60 && waitfor $PP performance 10 && ok "AC rule" || bad "AC rule"
	kestrelctl rules on_ac=none on_battery=none >/dev/null
else
	skp "charger rules"
fi

if [[ $(cat "$AC/online" 2>/dev/null) == 1 ]]; then
	kestrelctl mode turbo >/dev/null; sleep 1.5
	echo "      Press the mode key (Predator key) once."
	waitfor $PP quiet 30 && ok "mode key skips eco on AC" || bad "mode key skips eco on AC (read $(cat $PP))"
else
	skp "eco skip (needs the charger)"
fi

if ask "Test suspend and resume now?"; then
	kestrelctl set mode=turbo fan.cpu=max fan.gpu=max >/dev/null
	rtcwake -m mem -s 15 >/dev/null 2>&1 || systemctl suspend
	sleep 3
	eq $PP performance "mode after resume"
	eq "$(dirname "$(grep -l '^acer$' /sys/class/hwmon/*/name | head -1)")/pwm1_enable" 1 "fan mode after resume"
else
	skp "suspend"
fi

[[ -n $start && $start != - ]] && kestrelctl profile apply "$start" >/dev/null
kestrelctl profile delete hwtest-a >/dev/null; kestrelctl profile delete hwtest-b >/dev/null
echo "pass=$pass fail=$fail skip=$skip"
[[ $fail -eq 0 ]]
