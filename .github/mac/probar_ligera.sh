#!/bin/bash
# La versión ligera, recién instalada: baja su oído a la biblioteca de la persona, queda atenta y no toca la aplicación. Solo en GitHub.
[ "$GITHUB_ACTIONS" = true ] || { echo "solo en GitHub"; exit 1; }
set -e; F=$PWD/fotos-app; mkdir -p "$F"; D="$HOME/Library/Application Support/flexDive"; A=/Applications/flexDive.app
V=$(hdiutil attach -nobrowse "$1" | sed -n 's/.*\(\/Volumes\/.*\)/\1/p' | tail -1); rm -rf "$A" "$D/voz" "$D/registro-de-acciones.txt"
cp -R "$V/flexDive.app" /Applications/; hdiutil detach -quiet "$V"; ls -la "$1"; ls "$A/Contents/Resources/voz"
mkdir -p "$D"; printf 'idioma = "es"\nasistente = "Luna"\nnombre_elegido = true\n[voz]\nhablar = false\n' > "$D/flexdive.toml"
python3 "$(dirname "$0")/servir_oidos.py" 8791 60 "$PWD/$2" & S=$!
for n in $(seq 1 90); do curl -sL -o /dev/null -m 2 http://127.0.0.1:8791/x && break; sleep 1; done
open --env FLEXDIVE_VERSIONES=http://127.0.0.1:8791 "$A"; sleep 6; screencapture -x "$F/ligera-bajando.png"
for n in $(seq 1 90); do [ -f "$D/voz/ggml-small-q5_1.bin" ] && break; sleep 1; done; sleep 5; screencapture -x "$F/ligera-lista.png"
pkill -x flexdive || true; kill $S; cut -c1-150 "$D/registro-de-acciones.txt"
for p in parakeet/{encoder.int8.onnx,decoder.int8.onnx,joiner.int8.onnx,tokens.txt} ggml-small-q5_1.bin; do cmp "$2/$p" "$D/voz/$p"; done; echo "los oídos son idénticos a los del completo"
grep -q "detector Silero\|atento a mi nombre" "$D/registro-de-acciones.txt"; codesign --verify --deep --strict "$A" && echo "la firma sigue intacta"; rm -rf "$D/voz"
