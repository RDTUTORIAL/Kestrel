#!/usr/bin/env bash
# Invoked from install.sh after a successful unprivileged build.
set -Eeuo pipefail

install_files() {
    local prefix=$1 app=org.kestrel.Kestrel
    install -Dm755 target/release/{kestreld,kestrelctl,kestrel} -t "$prefix/bin"
    install -Dm644 data/kestreld.service -t "$prefix/lib/systemd/system"
    install -Dm644 data/org.kestrel.Daemon1.conf -t "$prefix/share/dbus-1/system.d"
    install -Dm644 data/org.kestrel.Daemon1.service -t "$prefix/share/dbus-1/system-services"
    install -Dm644 data/org.kestrel.policy -t "$prefix/share/polkit-1/actions"
    install -Dm644 "data/$app.desktop" -t "$prefix/share/applications"
    install -Dm644 crates/kestrel-gui/ui/assets/emblem.svg "$prefix/share/icons/hicolor/scalable/apps/$app.svg"
    install -Dm644 LICENSE-GPL-3.0 crates/kestrel-gui/ui/assets/fonts/*-OFL.txt \
        -t "$prefix/share/licenses/kestrel-gui"
}

install_driver() {
    local version src kernel file
    version=$(sed -n 's/^PACKAGE_VERSION="\([0-9.]*\)"$/\1/p' driver/dkms.conf)
    [[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || return 1
    src=/usr/src/kestrel-wmi-$version
    kernel=$(uname -r)
    if [[ -d $src ]]; then
        for file in "${driver_files[@]}"; do
            if ! cmp -s "$file" "$src/${file##*/}"; then
                echo "Existing $src differs. Resolve the DKMS source conflict before retrying." >&2
                return 1
            fi
        done
    else
        install -Dm644 "${driver_files[@]}" -t "$src"
    fi
    if ! dkms status "kestrel-wmi/$version" -k "$kernel" | grep -q ': installed'; then
        dkms build "kestrel-wmi/$version" -k "$kernel"
        dkms install "kestrel-wmi/$version" -k "$kernel"
    fi
    if [[ -d /sys/module/kestrel_wmi ]] &&
        [[ $(cat /sys/module/kestrel_wmi/version 2>/dev/null || true) != "$version" ]]; then
        modprobe -r kestrel_wmi
    fi
    modprobe kestrel_wmi
    if [[ ! -d /sys/devices/platform/kestrel-wmi/driver ||
          $(cat /sys/module/kestrel_wmi/version) != "$version" ]]; then
        echo 'Kestrel driver did not bind or has the wrong version.' >&2
        return 1
    fi
}

deploy() {
    local bin
    for bin in kestrel kestreld kestrelctl; do
        [[ -x target/release/$bin ]] || { echo "Missing release binary $bin"; return 1; }
    done
    install_driver
    install_files /usr
    activate_services
    echo 'Kestrel installed. Open Kestrel from the application menu.'
}

activate_services() {
    local previous=no
    systemctl daemon-reload
    if ! systemctl reload dbus.service; then
        busctl call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus ReloadConfig
    fi
    if systemctl is-active --quiet power-profiles-daemon.service; then
        previous=yes
        systemctl stop power-profiles-daemon.service
    fi
    if ! systemctl restart kestreld.service || ! systemctl is-active --quiet kestreld.service; then
        if [[ $previous == yes ]]; then systemctl start power-profiles-daemon.service; fi
        return 1
    fi
    systemctl enable kestreld.service
    if systemctl cat power-profiles-daemon.service >/dev/null 2>&1; then
        systemctl mask power-profiles-daemon.service
    fi
}

if [[ ${BASH_SOURCE[0]} == "$0" ]]; then
    (( EUID == 0 )) || { echo 'Run ./install.sh as a regular user.' >&2; exit 1; }
    cd "$(dirname "$0")/.."
    export PATH=/usr/sbin:/usr/bin:/sbin:/bin
    source tools/compatibility.sh
    preflight
    trap 'echo "Deployment failed. Check dkms status and journalctl -u kestreld. See docs/compatibility.md for recovery." >&2' ERR
    deploy
fi
