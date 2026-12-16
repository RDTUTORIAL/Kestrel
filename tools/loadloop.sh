#!/usr/bin/env bash
# Load and unload kestrel_wmi N times. Fails if dmesg gains warnings or
# the visible state changes between loads. Run as root.
set -uo pipefail

n=${1:-20}
P=/sys/devices/platform/kestrel-wmi

snapshot() {
	{
		cat $P/logo_effect $P/kbd_effect $P/kbd_timeout 2>/dev/null
		cat $P/kbd_speed $P/kbd_direction $P/kbd_effect_color $P/usb_charging 2>/dev/null
		cat /sys/class/leds/kestrel::logo/multi_intensity 2>/dev/null
		cat /sys/class/leds/kestrel::logo/brightness 2>/dev/null
		cat /sys/class/leds/kestrel::kbd_backlight/brightness 2>/dev/null
		cat /sys/class/power_supply/BAT1/charge_control_end_threshold 2>/dev/null
	} | md5sum
}

modprobe -r kestrel_wmi 2>/dev/null
before=$(dmesg --level=warn,err | grep -ci kestrel)
modprobe kestrel_wmi || exit 1
first=$(snapshot)
for i in $(seq 2 "$n"); do
	modprobe -r kestrel_wmi || { echo "unload $i failed"; exit 1; }
	modprobe kestrel_wmi || { echo "load $i failed"; exit 1; }
	[[ $(snapshot) == "$first" ]] || { echo "state changed on load $i"; exit 1; }
done
after=$(dmesg --level=warn,err | grep -ci kestrel)
[[ $after -eq $before ]] || { echo "dmesg gained $((after - before)) warnings"; exit 1; }
echo "ok: $n loads, state stable, no new warnings"
