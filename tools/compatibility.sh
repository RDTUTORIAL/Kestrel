# Bash library. Call from the checkout root. No writes or privilege escalation.
source tools/inventory.sh
model_registry() {
    sed -nE 's/^KESTREL_MODEL\("([^"]+)", "([^"]+)", ([A-Z0-9]+)\)$/\1|\2|\3/p' driver/models.h
}

list_models() {
    model_registry | awk -F'|' -v lang="${language:-en}" 'BEGIN {
        label["FULL"]="tested"; label["RGB"]="limited RGB"; label["BOTH"]="limited RGB + mode";
        label["MODE"]="limited mode"; label["MODE614"]="limited mode (6.14+)"; label["NONE"]="diagnostic only"
        if (lang == "id") {
            label["FULL"]="teruji"; label["RGB"]="RGB terbatas"; label["BOTH"]="RGB + mode terbatas"
            label["MODE"]="mode terbatas"; label["MODE614"]="mode terbatas (6.14+)"; label["NONE"]="hanya pemeriksaan"
        }
    } { print $1, $2, "-", label[$3] }'
}

# Use the same choices and provider as the runtime access check.
acer_modes() {
    local sys=$1 profile=$1/firmware/acpi/platform_profile choices
    local providers=("$sys"/class/platform-profile/platform-profile-*)
    [[ ${#providers[@]} == 1 && -r ${providers[0]}/name &&
       $(<"${providers[0]}/name") == acer-wmi ]] || return 1
    grep -Eq '^[a-z-]+$' "$profile" 2>/dev/null || return 1
    choices=$(cat "${profile}_choices" 2>/dev/null) || return 1
    [[ " $choices " == *" balanced "* && " $choices " == *" performance "* ]]
}

gaming_guid() {
    awk '$2 == "KESTREL_GUID_GAMING" {gsub(/"/,"",$3); print $3}' driver/kestrel.h
}

limited_features() {
    local sys=$1 kernel=$2 evidence=$3 guid
    guid=$(gaming_guid)
    if [[ $evidence == RGB || $evidence == BOTH ]]; then
        if [[ $guid =~ ^[A-F0-9-]{36}$ ]] && compgen -G "$sys/bus/wmi/devices/$guid-*" >/dev/null; then
            scope=rgb
            echo 'RGB candidate. Driver must confirm the keyboard protocol.'
        else
            echo 'RGB unavailable (Gaming WMI missing)'
        fi
    fi
    if [[ $evidence == MODE614 && $kernel =~ ^([0-9]+)\.([0-9]+) ]] &&
        (( BASH_REMATCH[1] > 6 || (BASH_REMATCH[1] == 6 && BASH_REMATCH[2] >= 14) )); then
        evidence=MODE
    fi
    if [[ $evidence == MODE || $evidence == BOTH ]]; then
        if acer_modes "$sys"; then
            scope="${scope:+rgb+}mode"
        else
            echo 'Mode unavailable (need a single acer-wmi provider with balanced and performance)'
        fi
    elif [[ $evidence == MODE614 ]]; then
        echo 'PH315-55 requires kernel 6.14+'
    fi
    if [[ -z $scope ]]; then
        echo 'Legacy model, diagnostic only. No eligible feature detected.'
        return 1
    fi
    echo "Legacy model, limited: $scope. No fan, logo or battery controls."
}

check_hardware() {
    local sys=$1 kernel=${2:-$(uname -r)} vendor product maker model kind guid dir file failed=0 evidence='' fans=no group
    scope=
    model_code=
    vendor=$(cat "$sys/class/dmi/id/sys_vendor" 2>/dev/null || true)
    product=$(cat "$sys/class/dmi/id/product_name" 2>/dev/null || true)
    while IFS='|' read -r maker model group; do
        if [[ -n $maker && -n $model && $vendor == "$maker" && $product == "$model" ]]; then
            evidence=$group
            model_code=${model##* }
            break
        fi
    done < <(model_registry)
    printf 'DMI  %s %s' "${vendor:-unknown}" "${product:-unknown}" | tr -d '[:cntrl:]'
    echo
    if [[ -d $sys/module/facer ]]; then
        echo 'Conflicting legacy driver facer is loaded. Restore stock acer_wmi before installing.'
        return 1
    fi
    case $evidence in
        FULL) echo '[tested model]'; scope=full ;;
        '') echo '[untested model, installation blocked]'; failed=1 ;;
        *) limited_features "$sys" "$kernel" "$evidence"; return $? ;;
    esac
    for kind in GAMING APGE BATT; do
        guid=$(awk -v key="KESTREL_GUID_$kind" '$2 == key {gsub(/"/,"",$3); print $3}' driver/kestrel.h)
        if [[ $guid =~ ^[A-F0-9-]{36}$ ]] && compgen -G "$sys/bus/wmi/devices/$guid-*" >/dev/null; then
            echo "WMI  $kind available"
        else
            echo "WMI  $kind missing"
            failed=1
        fi
    done
    for file in platform_profile platform_profile_choices; do
        if ! grep -q '[[:alnum:]]' "$sys/firmware/acpi/$file" 2>/dev/null; then
            echo "ACPI $file missing (check acer_wmi)"
            failed=1
        fi
    done
    for dir in "$sys"/class/hwmon/hwmon*; do
        [[ -r $dir/name && $(<"$dir/name") == acer ]] || continue
        for file in fan1_input fan2_input pwm1 pwm2 pwm1_enable pwm2_enable; do
            [[ -e $dir/$file ]] || continue 2
        done
        fans=yes
    done
    if [[ $fans == no ]]; then
        echo 'Fans missing Acer dual fan controls (check acer_wmi and kernel support)'
        failed=1
    fi
    if [[ -r $sys/firmware/acpi/platform_profile_choices ]]; then
        printf 'Modes  %s\n' "$(<"$sys/firmware/acpi/platform_profile_choices")"
    fi
    if [[ $fans == yes ]]; then echo 'Fans   Acer CPU and GPU controls present'; fi
    (( failed == 0 )) && echo 'Hardware checks passed (runtime features depend on firmware)'
    return "$failed"
}

dependencies() {
    local distro=$1 kernel=$2 headers=linux-headers
    case "$distro" in
        arch|endeavouros|manjaro)
            case "$kernel" in
                *-lts) headers=linux-lts-headers ;;
                *-zen*) headers=linux-zen-headers ;;
                *-hardened*) headers=linux-hardened-headers ;;
            esac
            echo "sudo pacman -S --needed base-devel dkms $headers polkit"
            ;;
        debian|ubuntu|linuxmint|pop)
            echo "sudo apt install build-essential dkms openssl linux-headers-$kernel pkg-config polkitd libxkbcommon0 libwayland-client0 libgl1"
            ;;
        fedora)
            echo "sudo dnf install gcc gcc-c++ make dkms openssl kernel-devel-$kernel pkgconf-pkg-config polkit libxkbcommon wayland-libs libglvnd-glx"
            ;;
        *) echo 'Install DKMS, matching headers, C/C++ build tools, pkg-config, polkit and desktop libraries.' ;;
    esac
    echo 'Use matching headers for the running kernel and Rust >= 1.95 with Cargo.'
}

check_system() {
    local kernel distro cmd release unit failed=0
    kernel=$(uname -r)
    distro=$(sed -n 's/^ID=//p' /etc/os-release 2>/dev/null | tr -d '"\047' || true)
    printf 'Linux %s  %s  %s\n' "$kernel" "$(uname -m)" "${distro:-unknown}"
    if [[ ! -d /run/systemd/system || ! -S /run/dbus/system_bus_socket ]]; then
        echo 'Missing running systemd or system D-Bus'
        failed=1
    fi
    local tools=(systemctl pkcheck sudo)
    if (( ${#packages[@]} )); then tools+=(gcc g++ make pkg-config); fi
    if [[ $need_driver == yes ]]; then tools+=(dkms modprobe gcc make); fi
    for cmd in "${tools[@]}"; do
        if ! command -v "$cmd" >/dev/null; then
            echo "Missing $cmd"
            failed=1
        fi
    done
    if [[ $need_driver == yes && ! -r /lib/modules/$kernel/build/Makefile ]]; then
        echo 'Missing matching kernel headers'
        failed=1
    fi
    if (( EUID != 0 && ${#packages[@]} )); then
        for cmd in rustc cargo; do
            release=$("$cmd" --version 2>/dev/null || true)
            if [[ ! $release =~ ^[a-z]+\ ([0-9]+)\.([0-9]+)\. ]] ||
                (( BASH_REMATCH[1] < 1 || (BASH_REMATCH[1] == 1 && BASH_REMATCH[2] < 95) )); then
                echo "Missing $cmd >= 1.95"
                failed=1
            fi
        done
    fi
    for unit in tuned tuned-ppd tlp; do
        [[ $scope == full && $need_service == yes ]] || break
        if systemctl is-active --quiet "$unit.service" 2>/dev/null; then
            echo "Conflicting service $unit is active. Resolve power management first."
            failed=1
        fi
    done
    if [[ $need_driver == yes ]] && { grep -Eq '\[(integrity|confidentiality)\]' /sys/kernel/security/lockdown 2>/dev/null ||
        grep -q '^Y' /sys/module/module/parameters/sig_enforce 2>/dev/null; }; then
        echo 'Module signing enforced. Verify DKMS key enrollment before continuing.'
        if ! command -v openssl >/dev/null; then
            echo "Missing openssl for DKMS key generation"
            failed=1
        fi
    fi
    if (( failed )); then
        dependencies "$distro" "$kernel"
    fi
    return "$failed"
}

preflight() {
    local file failed=0
    check_hardware /sys || failed=1
    if [[ $installed_modes_only == yes ]]; then
        if [[ $scope == *mode ]]; then scope=mode; else failed=1; fi
    fi
    if [[ $scope == mode ]]; then need_driver=no; fi
    for file in "${driver_files[@]}"; do
        [[ $need_driver == yes ]] || break
        if [[ ! -f $file || ! -r $file ]]; then
            echo "Missing driver source $file"
            failed=1
        fi
    done
    if (( failed == 0 )) || [[ ${1:-} == check ]]; then check_system || failed=1; fi
    if (( failed )); then
        echo 'BLOCKED. No system changes made. See docs/compatibility.md.'
        return 1
    fi
    echo 'Preflight passed. Build, module loading and firmware features still require verification.'
}

# Exclude generated *.mod.c files even after a local kernel build.
driver_files=(driver/{Kbuild,Makefile,dkms.conf,encode.h,kestrel.h,models.h,core.c,wmi.c,encode.c,logo.c,kbd.c,battery.c})

verify_approval() {
    [[ $# == 2 && -n $model_code && $1 == "$model_code" && $2 == "$scope" ]]
}
