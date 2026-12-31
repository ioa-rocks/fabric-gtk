#!/usr/bin/env bash
# Install the desktop monitor for this account. No node or service changes.
set -euo pipefail
die() { printf '%s\n' "$*" >&2; exit 1; }
usage() { echo 'Usage: ./install.sh [--uninstall]'; }
(( $# <= 1 )) || { usage; exit 2; }
case ${1:-} in
    --help|-h) usage; exit 0 ;;
    --uninstall|'') ;;
    *) usage; exit 2 ;;
esac
(( EUID != 0 )) || die "Run as your desktop user without sudo."
cd -- "$(dirname -- "$0")"
data=${XDG_DATA_HOME:-$HOME/.local/share}
id=rocks.ioa.Fabric
bin=$HOME/.local/bin/fabric-gtk
entry=$data/applications/$id.desktop
theme=$data/icons/hicolor
icon=$theme/scalable/apps/$id.svg
receipt=$data/$id/install.sha256
paths=("$bin" "$icon" "$entry")
for path in "${paths[@]}" "$receipt"; do
    [[ $path == /* && $path != *[[:cntrl:]]* ]] || die "Expected absolute HOME and XDG_DATA_HOME paths without control characters."
    [[ ! -L $path && ( ! -e $path || -f $path ) ]] || die "Unexpected file type at $path"
done

# Verify our exact files before replacing or removing a previous installation.
if [[ -f $receipt ]]; then
    sha256sum -- "${paths[@]}" | cmp -s - "$receipt" ||
        die "Installed files changed or missing. Check $receipt before proceeding."
elif [[ ${1:-} == --uninstall ]]; then
    die "No installation receipt at $receipt"
else
    for path in "${paths[@]}"; do
        [[ ! -e $path ]] || die "Refusing to overwrite an existing file at $path"
    done
fi
if [[ ${1:-} == --uninstall ]]; then
    rm -- "${paths[@]}" "$receipt"
    touch -c -- "$theme"
    echo "Removed Fabric Desktop for this user."
    exit 0
fi

command -v cargo >/dev/null || die "Install Rust and Cargo first. See README.md."
pkg-config --exists 'gtk4 >= 4.14' 'libadwaita-1 >= 1.5' ||
    die "Install pkg-config, GTK 4.14+ and libadwaita 1.5+ development files. See README.md."
cargo build --locked --release --target-dir target
target/release/fabric-gtk --version

# Desktop entries unescape values once before parsing the quoted Exec argument.
# Use the full path because graphical sessions may omit ~/.local/bin from PATH.
exec_path=$(printf '%s' "$bin" | sed 's/["$`\\]/\\&/g; s/\\/\\\\/g; s/%/%%/g')
stage=$(mktemp -d)
trap 'rm -f -- "$stage/$id.desktop" "$stage/receipt"; rmdir -- "$stage"' EXIT
while IFS= read -r line; do
    if [[ $line == Exec=* ]]; then
        printf 'Exec="%s"\n' "$exec_path"
    else
        printf '%s\n' "$line"
    fi
done < "data/$id.desktop" > "$stage/$id.desktop"
if command -v desktop-file-validate >/dev/null; then
    desktop-file-validate "$stage/$id.desktop"
fi
# Replace by rename so an open window can finish using the previous executable.
place() {
    local tmp
    mkdir -p -- "$(dirname -- "$2")"
    tmp=$(mktemp "$2.XXXXXXXX")
    if ! install -m "$3" -- "$1" "$tmp" || ! mv -fT -- "$tmp" "$2"; then
        rm -f -- "$tmp"
        die "Could not install $2"
    fi
}
place target/release/fabric-gtk "$bin" 755
place "data/$id.svg" "$icon" 644
# Invalidate old icon caches before the shell sees the launcher.
touch -c -- "$theme"
place "$stage/$id.desktop" "$entry" 644
sha256sum -- "${paths[@]}" > "$stage/receipt"
place "$stage/receipt" "$receipt" 644
echo "Open Fabric Desktop from Applications or run $bin"
