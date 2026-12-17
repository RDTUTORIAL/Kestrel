#!/usr/bin/env bash
# Build and install kestreld and kestrelctl, and replace power-profiles-daemon.
# Run as your normal user: it builds with cargo, then re-runs itself with sudo.
set -euo pipefail
cd "$(dirname "$0")/.."

if [[ $EUID -ne 0 ]]; then
	cargo build --release --locked -p kestreld -p kestrelctl
	exec sudo "$0" "$@"
fi

for f in target/release/kestreld target/release/kestrelctl; do
	[[ -x $f ]] || { echo "$f is missing; run this script as your normal user"; exit 1; }
done

install -Dm755 target/release/kestreld /usr/bin/kestreld
install -Dm755 target/release/kestrelctl /usr/bin/kestrelctl
install -Dm644 data/kestreld.service /usr/lib/systemd/system/kestreld.service
install -Dm644 data/org.kestrel.Daemon1.conf /usr/share/dbus-1/system.d/org.kestrel.Daemon1.conf
install -Dm644 data/org.kestrel.Daemon1.service \
	/usr/share/dbus-1/system-services/org.kestrel.Daemon1.service
install -Dm644 data/org.kestrel.policy /usr/share/polkit-1/actions/org.kestrel.policy

systemctl daemon-reload
systemctl reload dbus.service 2>/dev/null || true
if systemctl list-unit-files power-profiles-daemon.service >/dev/null 2>&1; then
	systemctl disable --now power-profiles-daemon.service 2>/dev/null || true
	systemctl mask power-profiles-daemon.service
fi
systemctl enable kestreld.service
systemctl restart kestreld.service
systemctl --no-pager --lines=5 status kestreld.service
