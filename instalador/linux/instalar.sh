#!/bin/bash
# Instala flexDive solo para ti, sin permisos de administrador. Uso: ./instalar.sh   (para quitarlo: ./instalar.sh --quitar)
set -eu
case "${LANG:-}" in es*) es=1 ;; *) es= ;; esac
di() { if [ -n "$es" ]; then echo "$1"; else echo "$2"; fi; }
aqui=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
[ "$(id -u)" != 0 ] || { di "Ejecútalo sin sudo: se instala solo en tu usuario." "Run it without sudo: it installs for your user only."; exit 1; }
base=${XDG_DATA_HOME:-$HOME/.local/share}
destino="$base/flexDive"; acceso="$base/applications/flexdive.desktop"; icono="$base/icons/hicolor/256x256/apps/flexdive.png"
escritorio=$(xdg-user-dir DESKTOP 2>/dev/null || true); escritorio=${escritorio:-$HOME/Desktop}; directo="$escritorio/flexdive.desktop"

if [ "${1:-}" = --quitar ]; then
    rm -f "$acceso" "$icono" "$directo"
    for a in flexdive manos ligero oido escucha boca libonnxruntime.so libsherpa-onnx-c-api.so LICENCIAS.txt CONDICIONES.txt instalar.sh; do rm -f "$destino/$a"; done
    di "flexDive ya no está. Tu configuración y sus modelos siguen en: $destino (bórrala si no los quieres)." \
       "flexDive is gone. Your settings and its models are still in: $destino (delete it if you don't want them)."
    exit 0
fi

[ "$(uname -m)" = x86_64 ] || { di "Este paquete es para PC de 64 bits (x86_64)." "This package is for 64-bit PCs (x86_64)."; exit 1; }
{ grep -qw avx /proc/cpuinfo && grep -qw f16c /proc/cpuinfo; } || { di "flexDive necesita un procesador con AVX y F16C (casi todos desde 2012)." "flexDive needs a processor with AVX and F16C (most since 2012)."; exit 1; }
falta=$(for p in flexdive manos ligero oido escucha boca; do LD_LIBRARY_PATH="$aqui" ldd "$aqui/$p" 2>&1 || true; done | grep -E 'not found' | sed 's/^[[:space:]]*//' | sort -u || true)
# Las de la ventana y el sonido se abren al arrancar: ldd no las ve.
hay=$( (ldconfig -p || /sbin/ldconfig -p) 2>/dev/null || true)
if [ -n "$hay" ]; then
    for l in libX11.so.6 libXcursor.so.1 libXi.so.6 libxkbcommon.so.0 libxkbcommon-x11.so.0 libpulse.so.0; do grep -q "$l" <<<"$hay" || falta="$falta${falta:+
}$l => not found"; done
fi
if [ -n "$falta" ]; then
    if grep -q GLIBC <<<"$falta"; then
        di "Tu Linux es anterior al que necesita flexDive (glibc 2.39: Ubuntu 24.04, Debian 13, Fedora 40 o más nuevos)." "Your Linux is older than flexDive needs (glibc 2.39: Ubuntu 24.04, Debian 13, Fedora 40 or newer)."
    else
        di "Faltan bibliotecas del sistema:" "Some system libraries are missing:"; echo "$falta"
        di "En Ubuntu o Debian:" "On Ubuntu or Debian:"; echo "  sudo apt install @PAQUETES@"
    fi
    exit 1
fi

pgrep -u "$(id -u)" -f "^$destino/flexdive" >/dev/null && { di "Cierra flexDive (botón de apagar) y vuelve a ejecutar esto." "Close flexDive (power button) and run this again."; exit 1; }
# En el escritorio, solo si lo pides: con la variable FLEXDIVE_DESKTOP (1 o 0) o contestando aquí. Sin respuesta en 30 segundos, no.
en_escritorio=${FLEXDIVE_DESKTOP:-}
if [ "$escritorio" = "$HOME" ] || [ ! -d "$escritorio" ]; then en_escritorio=0; fi
if [ -z "$en_escritorio" ] && [ -t 0 ] && [ -t 1 ] && [ ! -e "$directo" ]; then
    printf '%s' "$(di "¿Crear un acceso directo en el escritorio? [S/n] " "Create a desktop shortcut? [Y/n] ")"
    if read -r -n 1 -t 30 tecla; then case "$tecla" in ''|[sSyY]) en_escritorio=1 ;; esac; fi; echo
fi
di "Instalando en $destino…" "Installing to $destino…"
# Encima de lo que haya: tu configuración, lo aprendido y las voces no están en el paquete, así que se conservan.
mkdir -p "$destino" "$(dirname "$acceso")" "$(dirname "$icono")"
for a in "$aqui"/*; do [ "$(basename "$a")" = flexdive.png ] || cp -r --remove-destination "$a" "$destino/"; done
cp "$aqui/flexdive.png" "$icono"
cat > "$acceso" <<FIN
[Desktop Entry]
Type=Application
Name=flexDive
Comment=$(di "Háblale a tu computador" "Talk to your computer")
Exec="$destino/flexdive"
Path=$destino
Icon=flexdive
Terminal=false
Categories=Utility;Accessibility;
StartupNotify=false
FIN
if [ "$en_escritorio" = 1 ] || [ -e "$directo" ]; then
    # GNOME solo abre los que se marcan como de confianza.
    cp "$acceso" "$directo"; chmod 755 "$directo"; gio set "$directo" metadata::trusted true 2>/dev/null || true
fi
command -v update-desktop-database >/dev/null && update-desktop-database "$(dirname "$acceso")" 2>/dev/null || true
di "Listo. Busca «flexDive» en tus aplicaciones. Ya puedes borrar la carpeta que descomprimiste." "Done. Look for \"flexDive\" in your applications. You can delete the extracted folder now."
[ "${XDG_SESSION_TYPE:-}" != wayland ] || di "Con GNOME en Wayland: ábrelo una vez, cierra tu sesión y vuelve a entrar para que pueda manejar las ventanas." "With GNOME on Wayland: open it once, then log out and back in so it can control windows."
