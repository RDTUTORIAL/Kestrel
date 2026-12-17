# Bash library. Call from the checkout root. No writes or privilege escalation.
tested_models() {
    sed -nE 's/^KESTREL_MODEL\("([^"]+)", "([^"]+)"\)$/\1|\2/p' driver/models.h
}

check_hardware() {
    local sys=$1 vendor product maker model kind guid dir file failed=0 tested=no fans=no
    vendor=$(cat "$sys/class/dmi/id/sys_vendor" 2>/dev/null || true)
    product=$(cat "$sys/class/dmi/id/product_name" 2>/dev/null || true)
    while IFS='|' read -r maker model; do
        if [[ -n $maker && -n $model && $vendor == "$maker" && $product == "$model" ]]; then
            tested=yes
        fi
    done < <(tested_models)
    printf 'DMI  %s %s\n' "${vendor:-unknown}" "${product:-unknown}" | tr -d '[:cntrl:]'
    if [[ $tested == no ]]; then
        echo '  [untested model, installation blocked]'
        failed=1
    else
        echo '  [tested model]'
    fi
    if [[ -d $sys/module/facer ]]; then
        echo 'Conflicting legacy driver facer is loaded. Restore stock acer_wmi before installing.'
        failed=1
    fi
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
    for cmd in dkms modprobe gcc g++ make pkg-config systemctl pkcheck sudo; do
        if ! command -v "$cmd" >/dev/null; then
            echo "Missing $cmd"
            failed=1
        fi
    done
    if [[ ! -r /lib/modules/$kernel/build/Makefile ]]; then
        echo 'Missing matching kernel headers'
        failed=1
    fi
    if (( EUID != 0 )); then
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
        if systemctl is-active --quiet "$unit.service" 2>/dev/null; then
            echo "Conflicting service $unit is active. Resolve power management first."
            failed=1
        fi
    done
    if grep -Eq '\[(integrity|confidentiality)\]' /sys/kernel/security/lockdown 2>/dev/null ||
        grep -q '^Y' /sys/module/module/parameters/sig_enforce 2>/dev/null; then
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
    for file in "${driver_files[@]}"; do
        if [[ ! -f $file || ! -r $file ]]; then
            echo "Missing driver source $file"
            failed=1
        fi
    done
    check_hardware /sys || failed=1
    check_system || failed=1
    if (( failed )); then
        echo 'BLOCKED. No system changes made. See docs/compatibility.md.'
        return 1
    fi
    echo 'Preflight passed. Build, module loading and firmware features still require verification.'
}

# Exclude generated *.mod.c files even after a local kernel build.
driver_files=(driver/{Kbuild,Makefile,dkms.conf,encode.h,kestrel.h,models.h,core.c,wmi.c,encode.c,logo.c,kbd.c,battery.c})
