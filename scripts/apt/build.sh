#!/usr/bin/env bash
# Build a native package. Installation and publication are separate operations.
set -euo pipefail
umask 022
cd "$(dirname "$0")/../.."
[[ $# == 1 ]] || { echo "Usage: $0 DEBIAN_VERSION" >&2; exit 2; }
version=$1
dpkg --validate-version "$version"
[[ $version =~ ^[0-9][a-zA-Z0-9.+~-]*$ ]]
arch=$(dpkg --print-architecture)
out=$PWD/target/deb
dest=$out/fabric-gtk_${version}_$arch.deb
[[ ! -e $dest ]] || { echo "Refusing to replace $dest" >&2; exit 1; }
export FABRIC_GTK_BUILD="$version $(git describe --always --dirty --abbrev=12 --match='')"
export SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct)}
cargo build --locked --release --bin fabric-gtk --target-dir target
mkdir -p "$out"
tmp=$(mktemp -d "$out/.build.XXXXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
root=$tmp/pkg
id=rocks.ioa.Fabric
mkdir -p "$root/DEBIAN" "$root/usr/bin" "$tmp/debian"
strip -o "$root/usr/bin/fabric-gtk" target/release/fabric-gtk
chmod 0755 "$root/usr/bin/fabric-gtk"
[[ $("$root/usr/bin/fabric-gtk" --version) == "fabric-gtk $FABRIC_GTK_BUILD" ]]
desktop-file-validate "data/$id.desktop"
install -Dm644 "data/$id.desktop" "$root/usr/share/applications/$id.desktop"
install -Dm644 "data/$id.svg" "$root/usr/share/icons/hicolor/scalable/apps/$id.svg"
install -Dm644 LICENSE "$root/usr/share/doc/fabric-gtk/copyright"
echo 'Source: fabric-gtk' > "$tmp/debian/control"
deps=$(cd "$tmp" && dpkg-shlibdeps -O pkg/usr/bin/fabric-gtk)
[[ $deps == shlibs:Depends=?* ]]
cat > "$root/DEBIAN/control" <<CONTROL
Package: fabric-gtk
Version: $version
Architecture: $arch
Section: net
Priority: optional
Maintainer: IOA Fabric <root@localhost>
Homepage: https://github.com/ioa-rocks/fabric-gtk
Depends: ${deps#shlibs:Depends=}
Suggests: fabric-rs
Description: Fabric Desktop monitor for a local Rust Fabric node
 GTK 4 window and panel menu for inspecting connected devices,
 Vault replicas and Astral activity through local Unix sockets.
 The node and its workspace are configured separately.
CONTROL
dpkg-deb --build --root-owner-group -Zxz -z4 "$root" "$tmp/package.deb"
ln "$tmp/package.deb" "$dest"
echo "$dest"
