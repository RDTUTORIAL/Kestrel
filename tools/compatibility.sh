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
            echo "sudo pacman -S --needed base-devel dkms $headers polkit rustup"
            ;;
        debian|ubuntu|linuxmint|pop)
            echo "sudo apt install build-essential dkms linux-headers-$kernel pkg-config pkexec libxkbcommon0 libwayland-client0 libgl1"
            ;;
        fedora)
            echo "sudo dnf install gcc gcc-c++ make dkms kernel-devel-$kernel pkgconf-pkg-config polkit libxkbcommon wayland-libs libglvnd-glx"
            ;;
        *) echo 'Install DKMS, matching headers, C/C++ build tools, pkg-config, polkit and desktop libraries.' ;;
    esac
    echo 'Use matching headers for the running kernel and Rust >= 1.95 with Cargo.'
}
