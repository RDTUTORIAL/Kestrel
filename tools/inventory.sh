# Shared by the user-side check and the privileged file installer.
# Keep destinations relative to /usr so packaging tests can stage them.
package_files=(
    'kestreld|bin/kestreld|target/release/kestreld'
    'kestrelctl|bin/kestrelctl|target/release/kestrelctl'
    'kestrel-gui|bin/kestrel|target/release/kestrel'
    'service|lib/systemd/system/kestreld.service|data/kestreld.service'
    'service|share/dbus-1/system.d/org.kestrel.Daemon1.conf|data/org.kestrel.Daemon1.conf'
    'service|share/dbus-1/system-services/org.kestrel.Daemon1.service|data/org.kestrel.Daemon1.service'
    'service|share/polkit-1/actions/org.kestrel.policy|data/org.kestrel.policy'
    'shortcut|share/applications/org.kestrel.Kestrel.desktop|data/org.kestrel.Kestrel.desktop'
    'icon|share/icons/hicolor/scalable/apps/org.kestrel.Kestrel.svg|crates/kestrel-gui/ui/assets/emblem.svg'
)

missing_files() {
    local prefix=$1 entry group dest
    missing=()
    packages=()
    need_service=no
    need_shortcut=no
    need_icon=no
    for entry in "${package_files[@]}"; do
        IFS='|' read -r group dest _ <<< "$entry"
        if [[ -f $prefix/$dest && -s $prefix/$dest ]]; then
            if [[ $dest != bin/* || -x $prefix/$dest ]]; then continue; fi
        fi
        missing+=("$entry")
        case $group in
            service) need_service=yes ;;
            shortcut) need_shortcut=yes ;;
            icon) need_icon=yes ;;
            kestreld) need_service=yes; packages+=("$group") ;;
            *) packages+=("$group") ;;
        esac
    done
}

inspect_install() {
    local root=${1%/} modules path unit
    missing_files "$root/usr"
    modules=$root/lib/modules/$(uname -r)
    need_driver=yes
    for path in "$modules"/{updates/dkms,extra,weak-updates}/kestrel_wmi.ko{,.xz,.zst,.gz}; do
        if [[ -s $path ]]; then need_driver=no; break; fi
    done
    if [[ -z $root && $need_driver == yes ]] && modinfo -n kestrel_wmi >/dev/null 2>&1; then
        need_driver=no
    fi
    unit=$root/usr/lib/systemd/system/kestreld.service
    installed_modes_only=no
    missing_grant=no
    if ! grep -qs '^Conflicts=power-profiles-daemon' "$unit"; then
        if [[ -s $root/etc/kestrel/hardware-access ]]; then
            # Only root can read the grant. Mode-only installs have no RGB option.
            if [[ ! -e $root/etc/modprobe.d/kestrel-legacy.conf ]]; then
                installed_modes_only=yes
                need_driver=no
            fi
        elif [[ -s $unit ]]; then
            missing_grant=yes
        fi
    fi
    state=partial
    if (( ${#missing[@]} == 0 )) && [[ $need_driver == no && $missing_grant == no ]]; then
        state=complete
    elif (( ${#missing[@]} == ${#package_files[@]} )) && [[ $need_driver == yes ]]; then
        state=new
    fi
}

# Bind confirmation to the exact missing destinations, independently recomputed under sudo.
install_plan() {
    local entry dest
    printf '%s' "$state/$need_driver/$need_service/$need_shortcut/$need_icon/$installed_modes_only/$missing_grant"
    for entry in "${missing[@]}"; do
        IFS='|' read -r _ dest _ <<< "$entry"
        printf '|%s' "$dest"
    done
}
