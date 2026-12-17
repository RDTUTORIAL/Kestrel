#!/usr/bin/env bash
# Invoked from install.sh after a successful unprivileged build.
set -Eeuo pipefail

install_files() {
    local prefix=$1 app=org.kestrel.Kestrel
    install -Dm755 target/release/{kestreld,kestrelctl,kestrel} -t "$prefix/bin"
    install -Dm644 data/kestreld.service -t "$prefix/lib/systemd/system"
    if [[ $scope != full ]]; then
        sed -i '/^Conflicts=power-profiles-daemon.service$/d' "$prefix/lib/systemd/system/kestreld.service"
    fi
    install -Dm644 data/org.kestrel.Daemon1.conf -t "$prefix/share/dbus-1/system.d"
    if [[ $scope != full ]]; then
        sed -i '/PowerProfiles/d' "$prefix/share/dbus-1/system.d/org.kestrel.Daemon1.conf"
    fi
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
    local args=()
    if [[ $scope != full ]]; then args+=("legacy_rgb=$model_code"); fi
    if modprobe kestrel_wmi "${args[@]}" && [[ -d /sys/devices/platform/kestrel-wmi/driver &&
          $(cat /sys/module/kestrel_wmi/version) == "$version" ]]; then
        if [[ $scope == full ]] || narrow_after_probe /sys; then return 0; fi
    elif [[ $scope == rgb+mode ]] && acer_modes /sys; then
        echo 'Driver failed to load. Continuing with kernel modes only.' >&2
        scope=mode
        return 0
    fi
    echo "Driver probe failed. Check dkms status. To remove this version: sudo dkms remove kestrel-wmi/$version --all" >&2
    return 1
}

narrow_after_probe() {
    local sys=$1 param=$1/module/kestrel_wmi/parameters/legacy_rgb
    if [[ -r $param && $(<"$param") == "$model_code" ]] &&
        grep -q '[a-z]' "$sys/devices/platform/kestrel-wmi/kbd_effect" 2>/dev/null; then
        return 0
    fi
    if [[ $scope == rgb+mode ]] && acer_modes "$sys"; then
        echo 'Keyboard probe failed. Continuing with the approved kernel modes only.'
        scope=mode
        return 0
    fi
    return 1
}

deploy() {
    local bin
    for bin in kestrel kestreld kestrelctl; do
        [[ -x target/release/$bin ]] || { echo "Missing release binary $bin"; return 1; }
    done
    if [[ $scope != mode ]]; then install_driver; fi
    if [[ $scope != full ]]; then
        if [[ $scope == *mode ]] && ! acer_modes /sys; then
            echo 'The Acer profile provider changed. Please run the check again.' >&2
            return 1
        fi
        mkdir -p /etc/kestrel /etc/modprobe.d
        if [[ $scope == rgb* ]]; then
            printf 'options kestrel_wmi legacy_rgb=%s\n' "$model_code" | install -m644 /dev/stdin /etc/modprobe.d/kestrel-legacy.conf
        else
            rm -f /etc/modprobe.d/kestrel-legacy.conf
        fi
        printf '%s %s\n' "$model_code" "$scope" | install -m600 /dev/stdin /etc/kestrel/hardware-access
    fi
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
    if [[ $scope != full ]]; then
        systemctl restart kestreld.service
        systemctl is-active --quiet kestreld.service
        systemctl enable kestreld.service
        return 0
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
    verify_approval "$@" || { echo 'Model or approved feature set changed. Run ./install.sh again.' >&2; exit 1; }
    trap 'echo "Deployment failed. Check dkms status and journalctl -u kestreld. See docs/compatibility.md for recovery." >&2' ERR
    deploy
fi
