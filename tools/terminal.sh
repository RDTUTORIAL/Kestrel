# The installer and diagnostics use the same read-only inventory.
source tools/compatibility.sh
language=en
case ${LC_ALL:-${LC_MESSAGES:-${LANG:-C}}} in id*|C|C.*|POSIX) language=id ;; esac
accent='' green='' yellow='' red='' reset=''
if [[ -t 1 && ${TERM:-dumb} != dumb && ! -v NO_COLOR ]]; then
    accent=$'\e[1;36m'
    green=$'\e[1;32m'
    yellow=$'\e[1;33m'
    red=$'\e[1;31m'
    reset=$'\e[0m'
fi

say() {
    if [[ $language == id ]]; then printf '%s\n' "$1"; else printf '%s\n' "$2"; fi
}

stage() {
    printf '\n%s[%s/3]  %s%s\n' "$accent" "$1" "$(say "$2" "$3")" "$reset"
}

notice() {
    printf '  %s%s%s\n' "$1" "$(say "$2" "$3")" "$reset"
}

confirm_scope() {
    local answer prompt
    if [[ $scope == full ]]; then
        if [[ $state == partial ]]; then
            prompt=$(say 'Lengkapi instalasi?' 'Complete installation?')
        else
            prompt=$(say 'Pasang Kestrel?' 'Install Kestrel?')
        fi
        printf '\n%s%s %s%s ' "$accent" "$prompt" "$(say '[y = ya, Enter = batal]' '[y = yes, Enter = cancel]')" "$reset"
        read -r answer || return 1
        [[ ${answer,,} == y || ${answer,,} == ya || ${answer,,} == yes ]]
    else
        printf '\n%s%s%s ' "$accent" "$(say "Ketik $model_code untuk melanjutkan, atau Enter untuk batal." "Type $model_code to continue, or Enter to cancel.")" "$reset"
        read -r answer || return 1
        [[ -n $model_code && $answer == "$model_code" ]]
    fi
}

show_plan() {
    local package
    if [[ $need_driver == yes ]]; then notice "$accent" '+ Driver perangkat' '+ Hardware driver'; fi
    for package in "${packages[@]}"; do
        case "$package" in
            kestrel-gui) notice "$accent" '+ Aplikasi Kestrel' '+ Kestrel desktop app' ;;
            kestreld) notice "$accent" '+ Layanan latar belakang' '+ Background service' ;;
            kestrelctl) notice "$accent" '+ Alat terminal' '+ Command-line tool' ;;
        esac
    done
    if [[ $need_shortcut == yes ]]; then notice "$accent" '+ Pintasan di menu aplikasi' '+ Application menu shortcut'; fi
    if [[ $need_icon == yes ]]; then notice "$accent" '+ Ikon Kestrel' '+ Kestrel icon'; fi
    if [[ $scope != full && $missing_grant == yes ]]; then
        notice "$accent" '+ Izin akses perangkat' '+ Hardware access permission'
    fi
    if [[ $need_service == yes ]]; then
        if [[ $scope == full ]]; then
            notice "$yellow" 'Kestrel akan menggantikan layanan profil daya bawaan.' 'Kestrel will replace the desktop power profile service.'
        else
            notice "$accent" '+ Konfigurasi layanan Kestrel' '+ Kestrel service setup'
        fi
    fi
}

describe_scope() {
    local features
    case $scope in
        full) notice "$green" "$model_code · Dukungan penuh" "$model_code · Full support"; return ;;
        rgb) features=$(say 'RGB papan ketik' 'Keyboard RGB') ;;
        mode) features=$(say 'Mode daya' 'Power modes') ;;
        rgb+mode) features=$(say 'RGB papan ketik dan mode daya' 'Keyboard RGB and power modes') ;;
    esac
    notice "$yellow" "$model_code · Dukungan terbatas · $features" "$model_code · Limited support · $features"
    notice "$yellow" 'Fitur ini masih eksperimental. Layanan daya bawaan tetap aktif.' 'Experimental support. Desktop power management stays active.'
    if [[ $scope == rgb* ]]; then
        notice "$yellow" 'Driver akan memeriksa dukungan RGB saat dipasang.' 'The driver will verify RGB during installation.'
    fi
}

show_installed() {
    notice "$green" 'Kestrel sudah terpasang.' 'Kestrel is already installed.'
    if systemctl is-active --quiet kestreld.service 2>/dev/null; then
        notice '' 'Buka Kestrel dari menu aplikasi.' 'Open Kestrel from the application menu.'
    else
        notice "$yellow" 'Layanan belum aktif. Periksa dengan systemctl status kestreld' 'Service inactive. Check with systemctl status kestreld'
    fi
}

run_installer() {
    local root=$1 action=${2:-install} package plan
    printf '\n%s  KESTREL%s  /  %s\n' "$accent" "$reset" "$(say 'Pemasangan Linux' 'Linux setup')"
    inspect_install "$root"
    if [[ $state == complete ]]; then
        show_installed
        if [[ $action == check ]]; then check_hardware /sys || return 1; fi
        return 0
    fi
    if (( EUID == 0 )) && [[ $action != check ]]; then
        notice "$red" 'Jalankan ./install.sh tanpa sudo.' 'Run ./install.sh without sudo.'
        return 1
    fi
    if [[ $action == check ]]; then
        printf '\n%s\n' "$(say 'Pemeriksaan tanpa perubahan' 'Read-only check')"
    else
        stage 1 'Periksa laptop' 'Check laptop'
    fi
    if [[ $state == partial ]]; then
        notice "$yellow" 'Kestrel terpasang sebagian.' 'Kestrel is partially installed.'
    else
        notice '' 'Kestrel belum terpasang.' 'Kestrel is not installed yet.'
    fi
    workdir=$(mktemp -d)
    trap 'rm -rf "$workdir"' EXIT
    local log=$workdir/setup.log
    if ! preflight "$action" >"$log" 2>&1; then
        notice "$red" 'Pemasangan belum bisa dilanjutkan.' 'Setup cannot continue yet.'
        if [[ -z $scope ]]; then
            notice '' 'Laptop ini belum didukung atau fitur yang diperlukan tidak terdeteksi.' 'This laptop is unsupported or required features were not detected.'
        else
            notice '' 'Periksa persyaratan berikut, lalu jalankan ulang ./install.sh' 'Check the requirements below, then run ./install.sh again.'
        fi
        if [[ $action == check ]]; then
            cat "$log"
        else
            grep -E '^(DMI |Missing |Conflicting |sudo |PH315-55 requires|Use matching)' "$log" || true
            notice '' 'Lihat rincian dengan ./install.sh --check' 'Run ./install.sh --check for details.'
        fi
        return 1
    fi
    describe_scope
    if [[ $action == check ]]; then
        show_plan
        cat "$log"
        return 0
    fi
    stage 2 'Tinjau pemasangan' 'Review installation'
    show_plan
    if [[ $state == partial ]]; then
        notice '' 'Komponen yang sudah ada dan profilmu akan dipertahankan.' 'Existing components and profiles will be kept.'
    fi
    if grep -q 'Module signing enforced' "$log"; then
        notice "$yellow" 'Pastikan kunci DKMS sudah terdaftar untuk Secure Boot.' 'Verify your DKMS signing key is enrolled for Secure Boot.'
    fi
    if [[ $need_driver == yes && $(cat /sys/devices/platform/kestrel-wmi/battery_calibration 2>/dev/null || true) == 1 ]]; then
        notice "$yellow" 'Kalibrasi aktif. Tunggu sampai selesai sebelum mengganti driver.' 'Calibration active. Wait for it to finish before replacing the driver.'
    fi
    notice '' 'Lanjutkan hanya jika kamu memercayai sumber paket ini.' 'Continue only if you trust the source of this package.'
    if ! confirm_scope; then
        printf '\n'
        notice '' 'Dibatalkan. Tidak ada perubahan.' 'Cancelled. No changes made.'
        return 0
    fi
    stage 3 'Pasang komponen' 'Install components'
    if [[ $need_driver == yes ]]; then
        notice "$accent" 'Menyiapkan driver…' 'Preparing driver…'
        local build=$workdir/driver
        mkdir "$build"
        cp "${driver_files[@]}" "$build/"
        if ! make -C "$build" -j4 >"$log" 2>&1; then
            notice "$red" 'Driver gagal dibuat. Periksa header kernel.' 'Driver build failed. Check your kernel headers.'
            tail -12 "$log"
            return 1
        fi
    fi
    if (( ${#packages[@]} )); then
        notice "$accent" 'Menyiapkan aplikasi. Proses pertama bisa beberapa menit…' 'Building software. The first build can take a few minutes…'
        local args=()
        for package in "${packages[@]}"; do args+=(-p "$package"); done
        if ! cargo build --locked --release --target-dir target "${args[@]}" >"$log" 2>&1; then
            notice "$red" 'Aplikasi gagal dibuat. Belum ada perubahan sistem.' 'Build failed. No system changes made.'
            tail -12 "$log"
            return 1
        fi
    fi
    notice "$accent" 'Memasang berkas. Masukkan kata sandi jika diminta.' 'Installing files. Enter your password if prompted.'
    plan=$(install_plan)
    if ! { sudo -- bash tools/deploy.sh "$model_code" "$scope" "$plan"; } >"$log"; then
        notice "$red" 'Pemasangan gagal. Periksa pesan berikut dan panduan pemulihan.' 'Installation failed. See the messages below and the recovery guide.'
        tail -12 "$log"
        return 1
    fi
    if grep -q 'Continuing with the approved kernel modes' "$log"; then
        notice "$yellow" 'RGB tidak terdeteksi. Hanya mode daya yang diaktifkan.' 'RGB unavailable. Only power modes were enabled.'
    fi
    inspect_install "$root"
    if [[ $state != complete ]]; then
        notice "$yellow" 'Pemasangan belum lengkap. Jalankan ./install.sh --check' 'Setup is incomplete. Run ./install.sh --check'
        return 1
    fi
    notice "$green" 'Selesai.' 'Done.'
    show_installed
}
