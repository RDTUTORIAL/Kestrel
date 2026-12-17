#!/usr/bin/env bash
# Build as the current user. DESTDIR stages the same files without sudo.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release --locked -p kestrel-gui

prefix="${DESTDIR:-}/usr"
installer=(install)
if [[ -z ${DESTDIR:-} && $EUID -ne 0 ]]; then
    installer=(sudo install)
fi
app_id=org.kestrel.Kestrel
"${installer[@]}" -Dm755 "${CARGO_TARGET_DIR:-target}/release/kestrel" "$prefix/bin/kestrel"
"${installer[@]}" -Dm644 "data/$app_id.desktop" "$prefix/share/applications/$app_id.desktop"
"${installer[@]}" -Dm644 crates/kestrel-gui/ui/assets/emblem.svg \
    "$prefix/share/icons/hicolor/scalable/apps/$app_id.svg"
"${installer[@]}" -Dm644 LICENSE-GPL-3.0 crates/kestrel-gui/ui/assets/fonts/*-OFL.txt \
    -t "$prefix/share/licenses/kestrel-gui"
