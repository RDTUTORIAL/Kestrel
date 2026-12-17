#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
source tools/deploy.sh
source tools/terminal.sh
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
sysroot=$tmp/system
mkdir -p "$tmp/build/target/release" "$sysroot"
ln -s "$PWD"/{data,crates,LICENSE-GPL-3.0} "$tmp/build/"
for binary in kestrel kestreld kestrelctl; do
    echo "new-$binary" > "$tmp/build/target/release/$binary"
    chmod +x "$tmp/build/target/release/$binary"
done
scope=full
inspect_install "$sysroot"
[[ $state == new && $need_driver == yes && ${#packages[@]} == 3 ]]
mkdir -p "$sysroot/usr/bin" "$sysroot/lib/modules/$(uname -r)/updates/dkms"
echo old-module > "$sysroot/lib/modules/$(uname -r)/updates/dkms/kestrel_wmi.ko.zst"
echo original > "$sysroot/usr/bin/kestreld"
chmod +x "$sysroot/usr/bin/kestreld"
inspect_install "$sysroot"
[[ $state == partial && $need_driver == no && ${#packages[@]} == 2 ]]
(cd "$tmp/build"; install_files "$sysroot/usr")
grep -qx original "$sysroot/usr/bin/kestreld"
inspect_install "$sysroot"
[[ $state == complete && ${#packages[@]} == 0 ]]
(
    # No commands that build, elevate, prompt or mutate services may run here.
    cargo() { exit 71; }
    sudo() { exit 72; }
    make() { exit 73; }
    preflight() { exit 74; }
    confirm_scope() { exit 75; }
    systemctl() { [[ $1 == is-active ]] || exit 76; }
    language=id
    run_installer "$sysroot" </dev/null > "$tmp/done"
    grep -q 'Kestrel sudah terpasang' "$tmp/done"
    language=en
    run_installer "$sysroot" </dev/null > "$tmp/done"
    grep -q 'Kestrel is already installed' "$tmp/done"
    if grep -q $'\033' "$tmp/done"; then exit 1; fi
)
rm "$sysroot/usr/share/applications/org.kestrel.Kestrel.desktop"
inspect_install "$sysroot"
[[ $state == partial && ${#packages[@]} == 0 && $need_service == no ]]
[[ $need_shortcut == yes && $need_icon == no ]]
approved=$(install_plan)
rm "$sysroot/usr/share/icons/hicolor/scalable/apps/org.kestrel.Kestrel.svg"
if (cd "$tmp/build"; install_files "$sysroot/usr" "$approved") 2>"$tmp/error"; then exit 1; fi
grep -q 'files changed' "$tmp/error"
[[ ! -e $sysroot/usr/share/applications/org.kestrel.Kestrel.desktop ]]
(cd "$tmp/build"; install_files "$sysroot/usr")
rm "$sysroot/usr/bin/kestrel"
inspect_install "$sysroot"
[[ $state == partial && ${packages[*]} == kestrel-gui && $need_service == no ]]
# Simulate the complete interaction without touching the system or running sudo.
if (( EUID != 0 )); then (
    cd "$tmp/build"
    preflight() { scope=full; model_code=PHN16-72; }
    cargo() {
        echo "$*" >> "$tmp/actions"
        [[ $* == *'-p kestrel-gui' && $* != *'kestreld'* && $* != *'kestrelctl'* ]]
    }
    sudo() {
        [[ $* == '-- bash tools/deploy.sh PHN16-72 full '* ]] || return 1
        echo sudo >> "$tmp/actions"
        install_files "$sysroot/usr"
    }
    systemctl() { [[ $1 == is-active ]] || exit 77; }
    make() { exit 78; }
    language=id
    (run_installer "$sysroot" </dev/null > "$tmp/cancelled")
    grep -q 'Dibatalkan' "$tmp/cancelled"
    [[ ! -e $tmp/actions ]]
    run_installer "$sysroot" <<<ya > "$tmp/first"
    grep -q 'Selesai' "$tmp/first"
    run_installer "$sysroot" </dev/null > "$tmp/second"
    grep -q 'sudah terpasang' "$tmp/second"
    [[ $(wc -l < "$tmp/actions") == 2 ]]
    grep -qx original "$sysroot/usr/bin/kestreld"
); fi
(cd "$tmp/build"; install_files "$sysroot/usr")
rm -r "$sysroot/lib/modules"
inspect_install "$sysroot"
[[ $state == partial && $need_driver == yes ]]
mkdir -p "$sysroot/etc/kestrel"
echo 'PH315-55 mode' > "$sysroot/etc/kestrel/hardware-access"
sed -i '/^Conflicts=/d' "$sysroot/usr/lib/systemd/system/kestreld.service"
inspect_install "$sysroot"
[[ $state == complete && $need_driver == no ]]
# A limited service alone cannot grant access. Missing permission needs review.
rm "$sysroot/etc/kestrel/hardware-access"
mkdir -p "$sysroot/lib/modules/$(uname -r)/updates/dkms"
echo module > "$sysroot/lib/modules/$(uname -r)/updates/dkms/kestrel_wmi.ko"
inspect_install "$sysroot"
[[ $state == partial ]]
./install.sh --lang id --list > "$tmp/list"
grep -q 'PHN16-72 - teruji' "$tmp/list"
./install.sh --lang en --list > "$tmp/list"
grep -q 'PHN16-72 - tested' "$tmp/list"
if ./install.sh --lang invalid > "$tmp/invalid" 2>&1; then exit 1; fi
echo 'Fresh, partial, complete, missing launcher, GUI-only and mode-only checks passed'
