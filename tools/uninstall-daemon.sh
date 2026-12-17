#!/usr/bin/env bash
# Remove kestreld and kestrelctl and give power profiles back to
# power-profiles-daemon. /etc/kestrel is kept unless --purge is given.
set -euo pipefail
[[ $EUID -eq 0 ]] || exec sudo "$0" "$@"

systemctl disable --now kestreld.service 2>/dev/null || true
rm -f /usr/bin/kestreld /usr/bin/kestrelctl \
	/usr/lib/systemd/system/kestreld.service \
	/usr/share/dbus-1/system.d/org.kestrel.Daemon1.conf \
	/usr/share/dbus-1/system-services/org.kestrel.Daemon1.service \
	/usr/share/polkit-1/actions/org.kestrel.policy
[[ ${1:-} == --purge ]] && rm -rf /etc/kestrel /var/lib/kestrel

systemctl daemon-reload
systemctl reload dbus.service 2>/dev/null || true
systemctl unmask power-profiles-daemon.service 2>/dev/null || true
if systemctl list-unit-files power-profiles-daemon.service >/dev/null 2>&1; then
	systemctl enable --now power-profiles-daemon.service
fi
echo "kestreld removed"
