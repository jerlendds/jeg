#!/usr/bin/env bash
set -euo pipefail

root=$(cd -- "$(dirname -- "$0")" && pwd -P)
data=${XDG_DATA_HOME:-"$HOME/.local/share"}
apps="$data/applications"
entry="$apps/jeg-local.desktop"

usage() {
    echo "Usage: $0 [path/to/jeg | --uninstall]"
}

if (( $# > 1 )); then usage >&2; exit 2; fi
case ${1:-} in
    --help|-h) usage; exit 0 ;;
    --uninstall)
        rm -f -- "$entry"
        echo "Removed $entry"
        ;;
    *)
        editor=${1:-"$root/zed/target/release/jeg"}
        if (( $# == 0 )) && [[ ! -x $editor ]]; then
            editor="$root/zed/target/debug/jeg"
        fi
        if [[ ! -f $editor || ! -x $editor ]]; then
            echo "No executable at $editor. Run ./dev/build.sh first or pass the path to Jeg." >&2
            exit 1
        fi
        editor=$(realpath -s -- "$editor")
        icon="$root/logo.png"
        if [[ ! -f $icon ]]; then icon="$root/zed/crates/zed/resources/app-icon.png"; fi
        if [[ ! -f $icon ]]; then icon=accessories-text-editor; fi

        # Exec uses desktop string escaping followed by argument quoting.
        exec_path=$(printf '%s' "$editor" | sed 's/\\/\\\\\\\\/g; s/["$`]/\\\\&/g; s/%/%%/g')
        mkdir -p -- "$apps"
        tmp=$(mktemp --suffix=.desktop "$apps/.jeg-local-XXXXXXXX")
        trap 'rm -f -- "$tmp"' EXIT
        cat > "$tmp" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Jeg
GenericName=Text Editor
Exec="$exec_path" %F
Icon=${icon//\\/\\\\}
Terminal=false
Categories=Development;IDE;
Keywords=zed;code;
MimeType=text/plain;application/x-zerosize;
DESKTOP
        if command -v desktop-file-validate >/dev/null; then
            desktop-file-validate "$tmp"
        fi
        chmod 644 "$tmp"
        mv -fT -- "$tmp" "$entry"
        trap - EXIT
        echo "Installed $entry for $editor"
        ;;
esac

if [[ -d $apps ]] && command -v update-desktop-database >/dev/null; then
    update-desktop-database "$apps"
fi
