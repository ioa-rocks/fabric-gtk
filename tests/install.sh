#!/usr/bin/env bash
# Exercise the actual release installer with a disposable home and XDG paths.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
export CARGO_HOME=${CARGO_HOME:-$HOME/.cargo} RUSTUP_HOME=${RUSTUP_HOME:-$HOME/.rustup}
export HOME="$root/"'test "home" $value %U'
export XDG_DATA_HOME="$HOME/app data" XDG_CONFIG_HOME="$HOME/config"
bin=$HOME/.local/bin/fabric-gtk
entry=$XDG_DATA_HOME/applications/rocks.ioa.Fabric.desktop
icon=$XDG_DATA_HOME/icons/hicolor/scalable/apps/rocks.ioa.Fabric.svg
node=$XDG_DATA_HOME/fabric-rs
login=$XDG_CONFIG_HOME/autostart/rocks.ioa.Fabric.desktop
mkdir -p "$node" "$(dirname "$login")" "$(dirname "$bin")"
echo original > "$node/marker"
echo external > "$login"
echo unrelated > "$bin"
if ./install.sh; then exit 1; fi
grep -qx unrelated "$bin"
rm "$bin"

./install.sh
"$bin" --version
desktop-file-validate "$entry"
grep -Fxq 'Icon=rocks.ioa.Fabric' "$entry"
grep -Fxq 'StartupWMClass=fabric-gtk' "$entry"
cmp data/rocks.ioa.Fabric.svg "$icon"
./install.sh
cp "$entry" "$root/original"
echo '# edited' >> "$entry"
if ./install.sh --uninstall; then exit 1; fi
[[ -x $bin && -s $icon ]]
mv "$root/original" "$entry"
./install.sh --uninstall
[[ ! -e $entry && ! -e $bin && ! -e $icon ]]
grep -qx original "$node/marker"
grep -qx external "$login"
echo "Installation, update, file protection and removal passed."
