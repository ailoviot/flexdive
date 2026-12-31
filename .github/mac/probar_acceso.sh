#!/bin/bash
# install.sh en un Mac: la pregunta del escritorio, contestada en una terminal de verdad (script), sin contestar y desde un agente. Solo en GitHub.
[ "$GITHUB_ACTIONS" = true ] || { echo "solo en GitHub"; exit 1; }
w=$PWD/acceso; mkdir -p "$w" ~/Desktop; curl -fsSL -o "$w/flexDive-Mac.dmg" "$DE/flexDive-Mac.dmg"; (cd "$w"; shasum -a 256 flexDive-Mac.dmg > SHA256SUMS.txt)
export FLEXDIVE_FROM=file://$w FLEXDIVE_NO_OPEN=1; L=$HOME/Desktop/flexDive; A=/Applications/flexDive.app; mal=0; I=$PWD/install.sh
ver() { h=no; [ -L "$L" ] && [ -d "$L/Contents" ] && h=si; if [ -d $A ] && [ $h = "$2" ] && [ "$(grep -c 'shortcut\|acceso directo' s.txt)" = "$3" ]; then echo "bien · $1: acceso $h (${SECONDS} s)"; else mal=1; echo "MAL · $1: acceso $h"; cat s.txt; fi; SECONDS=0; }
quitar() { cat "$I" | bash -s -- --remove >/dev/null; if [ -L "$L" ] || [ -d $A ]; then mal=1; echo "MAL · quitar"; else echo "bien · quitado"; fi; SECONDS=0; }
con() { (sleep 2; [ -z "$1" ] || printf "$1"; sleep "$2") | script -q /dev/null bash -c "cat '$I' | bash" > s.txt 2>&1; }
quitar; con '\r' 25; ver "contesta Enter" si 1; con '' 25; ver "encima, ya lo tenía" si 0; quitar
con n 25; ver "contesta n" no 1; cat "$I" | bash > s.txt 2>&1; ver "agente" no 0; cat "$I" | FLEXDIVE_DESKTOP=1 bash > s.txt 2>&1; ver "agente con =1" si 0; quitar
con '' 60; ver "no contesta" no 1; exit $mal
