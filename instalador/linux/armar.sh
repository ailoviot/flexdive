#!/bin/bash
# Arma flexDive-Linux-x86_64.tar.xz con lo ya compilado. Entra solo lo que está en esta lista.
# armar.sh <carpeta de flexdive y manos> <carpeta de los motores> <carpeta de los modelos> <huella.onnx> <carpeta de licencias> <salida> <carpeta de los modelos ligeros>
set -euo pipefail
aqui=$(cd "$(dirname "$0")" && pwd); raiz=$aqui/../..
t=$(mktemp -d); d=$t/flexDive; mkdir -p "$d/datos/voz/parakeet" "$d/datos/voz/natural" "$d/datos/voz/ligero"
for a in flexdive manos ligero; do strip -o "$d/$a" "$1/$a"; done
for a in oido escucha boca; do strip -o "$d/$a" "$2/$a"; done
cp "$2"/lib{onnxruntime,sherpa-onnx-c-api}.so "$d/"
cp "$3"/{ggml-silero-v5.1.2.bin,ggml-small-q5_1.bin} "$d/datos/voz/"; cp "$4" "$d/datos/voz/huella.onnx"
cp "$3"/parakeet/{encoder.int8.onnx,decoder.int8.onnx,joiner.int8.onnx,tokens.txt,README.md} "$d/datos/voz/parakeet/"
cp "$7"/{ar,hi-mr-ur,ja,ko}.tzf "$d/datos/voz/ligero/"
cp "$3"/natural/{duration_predictor,text_encoder,vector_estimator,vocoder}.int8.onnx "$3"/natural/{tts.json,unicode_indexer.bin,voice.bin,LICENSE} "$d/datos/voz/natural/"
cp -r "$5" "$d/licencias"; cp "$raiz/crates/app/assets/flexdive.png" "$d/"
for a in LICENCIAS CONDICIONES; do tr -d '\r' < "$raiz/instalador/$a.txt" > "$d/$a.txt"; done
# Estas se ven con ldd; las que se abren al arrancar (ventana y sonido) se agregan abajo y las busca instalar.sh.
paquetes=$(for a in flexdive manos ligero oido escucha boca; do LD_LIBRARY_PATH="$d" ldd "$d/$a"; done | awk '$3 ~ /^\/(usr\/)?lib/ {print $3}' | sort -u | while read -r l; do dpkg -S "$l" 2>/dev/null || dpkg -S "/usr$l" 2>/dev/null || true; done | cut -d: -f1 | sort -u | grep -vE '^(libc6|libgcc-s1|libstdc\+\+6)$' | tr '\n' ' ')
tr -d '\r' < "$aqui/instalar.sh" | sed "s/@PAQUETES@/$paquetes libx11-6 libxcursor1 libxi6 libxkbcommon0 libxkbcommon-x11-0 libpulse0/" > "$d/instalar.sh"
chmod 755 "$d"/{flexdive,manos,ligero,oido,escucha,boca,instalar.sh}; find "$d" -type f ! -perm -u+x -exec chmod 644 {} +
if LC_ALL=C grep -rlaE '/home/[a-z]+/|Users[\\/]+User' "$d"/{flexdive,manos,ligero,oido,escucha,boca}; then echo "aviso: esos programas llevan una ruta de quien los compiló"; fi
tar -C "$t" --owner=0 --group=0 -cf - flexDive | xz -T5 -1 > "$6"; python3 "$raiz/instalador/actualizacion.py" "$d" datos/voz "$(dirname "$6")/flexDive-Linux-actualizacion.tar.gz"
# El ligero: lo mismo sin los oídos, que flexDive baja solo.
rm -r "$d/datos/voz/parakeet" "$d/datos/voz/ligero" "$d/datos/voz/ggml-small-q5_1.bin"; tar -C "$t" --owner=0 --group=0 -cf - flexDive | xz -T5 -6 > "${6%.tar.xz}-ligero.tar.xz"; rm -r "$t"; ls -la "${6%.tar.xz}-ligero.tar.xz"
echo "paquetes: $paquetes"; ls -la "$6"
