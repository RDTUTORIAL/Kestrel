# Testing the Arch package locally

Use an unprivileged Arch build account with base-devel and the dependencies
listed in [PKGBUILD](aur/PKGBUILD). The release tarball is fetched from
GitHub. Check the release SHA-256 independently before updating it.
The package directory intentionally contains only the AUR inputs.
See [activation and recovery](aur/README.md) for the target laptop.

## Build and inspect

From the repository root, use a fresh build directory for a clean run.
These commands do not install the package.

```sh
mkdir -p target/aur
cp packaging/aur/{PKGBUILD,README.md,kestrel-acer-check} target/aur/
(cd target/aur && makepkg --verifysource && makepkg)
pkg=target/aur/kestrel-acer-0.1.1-1-x86_64.pkg.tar.zst
namcap packaging/aur/PKGBUILD "$pkg"
bash tests/aur.sh "$pkg"
```

After editing local sources, refresh checksums in the build directory,
verify that the upstream digest hasn't changed, and copy PKGBUILD back.
Regenerate metadata with
`(cd packaging/aur && makepkg --printsrcinfo > .SRCINFO)`.
The access fixtures also run separately with `bash tests/aur-access.sh`.

## Disposable Arch lifecycle test

Use rootless Podman with an Arch base-devel image. This test installs
packages into the container and exercises DKMS with its kernel tree.
Build a synthetic upgrade from the same compiled sources by changing
only pkgrel in a temporary recipe. Never upload that test release.

```sh
(
    cd target/aur
    sed 's/^pkgrel=1$/pkgrel=1.1/' PKGBUILD > PKGBUILD.upgrade
    makepkg -R -p PKGBUILD.upgrade
)
podman run --rm -i -v "$PWD/target/aur:/pkg:ro" docker.io/library/archlinux:base-devel \
    bash -ec 'pacman -Syu --noconfirm --needed linux linux-headers dkms polkit dbus systemd fontconfig hicolor-icon-theme libglvnd libxkbcommon wayland
    bash -s -- /pkg/kestrel-acer-0.1.1-{1,1.1}-x86_64.pkg.tar.zst' < tests/aur-lifecycle.sh
```

The transaction test checks file conflicts, package ownership, DKMS status
and profile retention. The container does not boot systemd or load the
module. Separately test a real reboot, power service handover, kernel
upgrade and device behaviour on a dedicated laptop before publication.

## GitHub Releases

The [Arch workflow](../.github/workflows/arch-release.yml) builds published
stable tags named `vX.Y.Z`. The workspace version must match. Keep the
package recipe, helper checksums and .SRCINFO in sync. The workflow uses
the tagged Git archive as its source, setting the version and archive
checksum only in a temporary copy of PKGBUILD. It preserves pkgrel.

Use **Actions → Arch Linux package → Run workflow** with an existing tag
to test a build without publishing. The selected workflow branch supplies
the packaging files, so pick a revision compatible with that tag. The
result is the `arch-package` artifact. Only the release event uploads the
package and its .sha256 sidecar to a public release. Existing assets are
never overwritten. A release must allow adding assets after publication.
