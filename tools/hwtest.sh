#!/usr/bin/env bash
# Interactive hardware test for kestrel_wmi. Run as root on the target laptop
# with the module loaded. Settings are restored, except
# keyboard zone colours and lighting, which are left white/static.
set -uo pipefail

P=/sys/devices/platform/kestrel-wmi
L=/sys/class/leds
B=/sys/class/power_supply/BAT1
pass=0 fail=0 skip=0

[[ $EUID -eq 0 ]] || { echo "run as root"; exit 2; }
[[ -d $P ]] || { echo "kestrel_wmi is not loaded"; exit 2; }

ok()   { echo "PASS  $1"; pass=$((pass + 1)); }
bad()  { echo "FAIL  $1"; fail=$((fail + 1)); }
skp()  { echo "SKIP  $1"; skip=$((skip + 1)); }
ask()  { local a; read -r -p "      $1 [y/n] " a; [[ $a == y* ]]; }
wr()   { echo "$2" > "$1"; }
eq()   { [[ $(cat "$1") == "$2" ]] && ok "$3" || bad "$3 (read $(cat "$1"), want $2)"; }
active() { sed -n 's/.*\[\(.*\)\].*/\1/p' "$1"; }

if [[ -d $L/kestrel::logo ]]; then
	o_col=$(cat $L/kestrel::logo/multi_intensity) o_br=$(cat $L/kestrel::logo/brightness)
	o_eff=$(active $P/logo_effect)
	wr $L/kestrel::logo/multi_intensity "0 0 255"; wr $L/kestrel::logo/brightness 100
	ask "Is the lid logo blue?" && ok "logo colour" || bad "logo colour"
	wr $P/logo_effect breathing
	ask "Is the lid logo breathing?" && ok "logo effect" || bad "logo effect"
	wr $P/logo_effect static; wr $L/kestrel::logo/brightness 0
	ask "Is the lid logo off?" && ok "logo off" || bad "logo off"
	if [[ -f $P/logo_speed ]]; then
		o_ls=$(cat $P/logo_speed)
		wr $P/logo_speed 2 && eq $P/logo_speed 2 "logo speed"
		wr $P/logo_speed "$o_ls"
	fi
	wr $L/kestrel::logo/multi_intensity "$o_col"; wr $P/logo_effect "$o_eff"
	wr $L/kestrel::logo/brightness "$o_br"
else
	skp "lid logo"
fi

if [[ -d $L/kestrel::kbd_zone1 ]]; then
	o_br=$(cat $L/kestrel::kbd_backlight/brightness)
	cols=("255 0 0" "0 255 0" "0 0 255" "255 255 255")
	for z in 1 2 3 4; do wr $L/kestrel::kbd_zone$z/multi_intensity "${cols[z-1]}"; done
	ask "Keyboard zones left to right: red, green, blue, white?" && ok "zones" || bad "zones"
	wr $L/kestrel::kbd_backlight/brightness 20
	ask "Keyboard dimmer, same colours?" && ok "brightness" || bad "brightness"
	wr $L/kestrel::kbd_backlight/brightness 100
	wr $P/kbd_effect wave; wr $P/kbd_direction left
	ask "Rainbow wave moving left?" && ok "wave" || bad "wave"
	wr $P/kbd_effect static
	o_ec=$(cat $P/kbd_effect_color) o_ks=$(cat $P/kbd_speed)
	wr $P/kbd_effect_color "255 0 0" && eq $P/kbd_effect_color "255 0 0" "effect colour"
	wr $P/kbd_effect_color "$o_ec"
	wr $P/kbd_speed 3 && eq $P/kbd_speed 3 "kbd speed"
	wr $P/kbd_speed "$o_ks"
	eq $P/kbd_effect "[static] breathing neon wave shifting zoom meteor twinkling" "effect read-back"
	for z in 1 2 3 4; do wr $L/kestrel::kbd_zone$z/multi_intensity "255 255 255"; done
	wr $L/kestrel::kbd_backlight/brightness "$o_br"
	echo "      zones left white (their colours before the test cannot be read back)"
else
	skp "keyboard lighting"
fi

if [[ -f $P/kbd_timeout ]]; then
	o_to=$(cat $P/kbd_timeout)
	wr $P/kbd_timeout 30 && eq $P/kbd_timeout 30 "timeout 30"
	if echo 15 > $P/kbd_timeout 2>/dev/null; then bad "timeout 15 accepted"; else ok "timeout 15 rejected"; fi
	wr $P/kbd_timeout "$o_to"
else
	skp "keyboard timeout"
fi

if [[ -f $B/charge_control_end_threshold ]]; then
	o_th=$(cat $B/charge_control_end_threshold)
	wr $B/charge_control_end_threshold 80 && eq $B/charge_control_end_threshold 80 "limit 80"
	wr $B/charge_control_end_threshold 100 && eq $B/charge_control_end_threshold 100 "limit 100"
	wr $B/charge_control_end_threshold "$o_th"
else
	skp "charge limit"
fi

if [[ -w $P/usb_charging ]]; then
	o_usb=$(cat $P/usb_charging)
	wr $P/usb_charging 20 && eq $P/usb_charging 20 "usb charging 20"
	wr $P/usb_charging "$o_usb"
elif [[ -f $P/usb_charging ]]; then
	cat $P/usb_charging >/dev/null && ok "usb charging read" || bad "usb charging read"
else
	skp "usb charging"
fi

if [[ ${1:-} == --suspend ]]; then
	has_th=0 has_z=0
	[[ -f $B/charge_control_end_threshold ]] && has_th=1
	[[ -d $L/kestrel::kbd_zone1 ]] && has_z=1
	if ((has_th)); then
		o_th=$(cat $B/charge_control_end_threshold)
		wr $B/charge_control_end_threshold 80
	fi
	if ((has_z)); then
		for z in 1 2 3 4; do wr $L/kestrel::kbd_zone$z/multi_intensity "0 0 255"; done
	fi
	rtcwake -m mem -s 20
	((has_th)) && eq $B/charge_control_end_threshold 80 "limit after resume"
	if ((has_z)); then
		ask "Keyboard blue after resume?" && ok "lighting after resume" || bad "lighting after resume"
	fi
	((has_th)) && wr $B/charge_control_end_threshold "$o_th"
	if ((has_z)); then
		for z in 1 2 3 4; do wr $L/kestrel::kbd_zone$z/multi_intensity "255 255 255"; done
	fi
fi

echo "pass=$pass fail=$fail skip=$skip"
[[ $fail -eq 0 ]]
