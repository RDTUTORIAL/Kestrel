#!/usr/bin/env bash
# Run as an unprivileged Arch user, in a fresh directory with the source archive.
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
tag=${1:?expected vX.Y.Z}
[[ $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Expected vX.Y.Z" >&2; exit 1; }
version=${tag#v}
source_file=Kestrel-$version-linux-source.tar.gz
manifest=$(bsdtar -xOf "$source_file" "Kestrel-$version/Cargo.toml")
grep -Fxq "version = \"$version\"" <<< "$manifest" || { echo 'Tag and workspace version differ' >&2; exit 1; }

# The release commit cannot contain its own archive digest. Only adapt the
# temporary recipe. Keep both checked-in helper checksums enforced by makepkg.
cp "$repo"/packaging/aur/{PKGBUILD,README.md,kestrel-acer-check} .
digest=$(sha256sum "$source_file" | cut -d' ' -f1)
sed -i -E "s/^pkgver=.*/pkgver=$version/; s/^(sha256sums=\\(')[[:xdigit:]]{64}'/\\1$digest'/" PKGBUILD
makepkg --noconfirm
pkg=$(makepkg --packagelist)
[[ -f $pkg && ${pkg##*/} == kestrel-acer-"$version"-*-x86_64.pkg.tar.zst ]]
bash "$repo/tests/aur.sh" "$pkg"
mkdir dist
cp "$pkg" dist/
cd dist
sha256sum "${pkg##*/}" > "${pkg##*/}.sha256"
