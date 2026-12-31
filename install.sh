#!/bin/bash
# Installs flexDive on Linux or Mac for the current user, without sudo. It only asks whether you want a desktop
# shortcut, and does not wait for an answer when no person is at the terminal.
#   curl -fsSL https://raw.githubusercontent.com/ailoviot/flexdive/main/install.sh | bash
# To remove it (your settings stay):
#   curl -fsSL https://raw.githubusercontent.com/ailoviot/flexdive/main/install.sh | bash -s -- --remove
# FLEXDIVE_DESKTOP=1 creates the desktop shortcut without asking (0: no shortcut).
# FLEXDIVE_NO_OPEN=1 does not open it when done (Mac).
set -euo pipefail

# Everything in a function: a download cut in half runs nothing.
main() {
    case "${LC_ALL:-${LANG:-}}" in es*) es=1 ;; *) es= ;; esac
    from=${FLEXDIVE_FROM:-https://github.com/ailoviot/flexdive/releases/latest/download}
    [ "$(id -u)" != 0 ] || fail "Ejecútalo sin sudo: se instala solo en tu usuario." "Run it without sudo: it installs for your user only."
    case "$(uname -s)-$(uname -m)" in
        Linux-x86_64) name=flexDive-Linux.tar.xz ;;
        Darwin-arm64) name=flexDive-Mac.dmg ;;
        *) fail "Todavía no hay flexDive para este equipo: $(uname -sm)" "There is no flexDive for this computer yet: $(uname -sm)" ;;
    esac
    if [ "${1:-}" = --remove ]; then "remove_$(uname -s)"; return; fi

    ask_desktop
    # /var/tmp and not /tmp: on many Linux systems /tmp lives in memory.
    tmp=$(mktemp -d "${TMPDIR:-/var/tmp}/flexdive.XXXXXX"); volume=
    trap '[ -z "$volume" ] || hdiutil detach -quiet "$volume" || true; rm -rf "$tmp"' EXIT
    say "Descargando flexDive (0,17 GB)…" "Downloading flexDive (0.17 GB)…"
    curl -fsSL --retry 3 -o "$tmp/sums" "$from/SHA256SUMS.txt"
    curl -fL --retry 3 --progress-bar -o "$tmp/$name" "$from/$name"
    good=$(awk -v n="$name" '$2 == n {print $1}' "$tmp/sums")
    if command -v sha256sum >/dev/null; then got=$(sha256sum "$tmp/$name"); else got=$(shasum -a 256 "$tmp/$name"); fi
    [ -n "$good" ] && [ "${got%% *}" = "$good" ] || fail "La descarga llegó dañada. Repite el comando." "The download is damaged. Run the command again."
    "install_$(uname -s)"
}
say() { if [ -n "$es" ]; then echo "$1"; else echo "$2"; fi; }
fail() { say "$1" "$2" >&2; exit 1; }

# Asked before the download, so you can walk away. The answer comes from the terminal: with «curl | bash», stdin is this script.
ask_desktop() {
    [ -z "${FLEXDIVE_DESKTOP:-}" ] || return 0
    export FLEXDIVE_DESKTOP=0
    # Already there: it is kept, no need to ask again.
    d=$(xdg-user-dir DESKTOP 2>/dev/null || true); d=${d:-$HOME/Desktop}
    if [ -L "$HOME/Desktop/flexDive" ] || [ -e "$d/flexdive.desktop" ]; then FLEXDIVE_DESKTOP=1; return 0; fi
    if [ -t 1 ] && { exec 3</dev/tty; } 2>/dev/null; then
        printf '%s' "$(say "¿Crear un acceso directo en el escritorio? [S/n] " "Create a desktop shortcut? [Y/n] ")"
        # No key in 30 seconds means no; Enter means yes.
        if read -r -n 1 -t 30 key <&3; then case "$key" in ''|[sSyY]) FLEXDIVE_DESKTOP=1 ;; esac; fi
        exec 3<&-; echo
    fi
}

install_Linux() {
    tar -C "$tmp" -xf "$tmp/$name"; rm "$tmp/$name"
    "$tmp/flexDive/instalar.sh"
}
remove_Linux() {
    d=${XDG_DATA_HOME:-$HOME/.local/share}/flexDive
    [ -x "$d/instalar.sh" ] || fail "flexDive no está instalado." "flexDive is not installed."
    # A copy: the script deletes itself.
    t=$(mktemp); cp "$d/instalar.sh" "$t"; bash "$t" --quitar; rm -f "$t"
}

mac_app() { if [ -d "$HOME/Applications/flexDive.app" ] || [ ! -w /Applications ]; then echo "$HOME/Applications/flexDive.app"; else echo /Applications/flexDive.app; fi; }
is_open() { pgrep -f "^$1/Contents/MacOS/flexdive" >/dev/null; }
install_Darwin() {
    app=$(mac_app); mkdir -p "$(dirname "$app")"
    ! is_open "$app" || fail "flexDive está abierto. Ciérralo con su botón de apagar y repite el comando." "flexDive is open. Close it with its power button and run the command again."
    volume=$tmp/volume; mkdir "$volume"
    hdiutil attach -quiet -nobrowse -readonly -mountpoint "$volume" "$tmp/$name"
    # Copied next to its place and then swapped, so a failed copy leaves the old one alone.
    rm -rf "$app.new"; cp -R "$volume/flexDive.app" "$app.new"; codesign --verify --deep --strict "$app.new"
    rm -rf "$app"; mv "$app.new" "$app"
    say "Listo. flexDive está en $app" "Done. flexDive is in $app"
    [ "$FLEXDIVE_DESKTOP" != 1 ] || { [ -e "$HOME/Desktop/flexDive" ] && [ ! -L "$HOME/Desktop/flexDive" ]; } || ln -sfn "$app" "$HOME/Desktop/flexDive"
    say "Al abrirlo, acepta los permisos de micrófono, accesibilidad y grabación de pantalla." "When it opens, allow microphone, accessibility and screen recording."
    [ -n "${FLEXDIVE_NO_OPEN:-}" ] || open "$app"
}
remove_Darwin() {
    app=$(mac_app); [ -d "$app" ] || fail "flexDive no está instalado." "flexDive is not installed."
    ! is_open "$app" || fail "Primero cierra flexDive con su botón de apagar." "Close flexDive first with its power button."
    [ ! -L "$HOME/Desktop/flexDive" ] || rm -f "$HOME/Desktop/flexDive"
    rm -rf "$app"; say "flexDive ya no está. Tu configuración se conserva." "flexDive is gone. Your settings were kept."
}

main "$@"
