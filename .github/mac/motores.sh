#!/bin/bash
# Compila en el Mac los tres motores de voz (oido, escucha y boca) y los prueba con los modelos de la versión publicada.
# motores.sh <carpeta donde dejarlos>
set -euo pipefail
raiz=$(pwd); mkdir -p "$1" motores-tmp; listo=$(cd "$1" && pwd); cd motores-tmp
bajar() { # <dirección> <sha256> <archivo>
  [ -f "$3" ] || curl -fsSL --retry 3 -o "$3" "$1"
  echo "$2  $3" | shasum -a 256 -c -
}
S=sherpa-onnx-v2.0.4-osx-arm64-shared-lib
bajar https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/$S.tar.bz2 9a4eed2cc5315d1de1edd5bba8c826605f1c2e319410c50c900f1b5df172751c sherpa.tar.bz2
tar xjf sherpa.tar.bz2; mkdir -p "$raiz/boca/sherpa/osx-arm64"
cp -a $S/lib/*.dylib "$raiz/boca/sherpa/osx-arm64/"; cp -a $S/lib/*.dylib "$listo/"
bajar https://raw.githubusercontent.com/k2-fsa/sherpa-onnx/v2.0.4/sherpa-onnx/c-api/c-api.h 584fab7e0a2e5efc2655fcf181f5949bf2fb506fbec0994c042cdf57b3ed277b c-api.h
cp c-api.h "$raiz/boca/sherpa/"
if [ ! -d "$raiz/oido/whisper.cpp" ]; then
  git clone -q --depth 1 -b v1.8.3 https://github.com/ggml-org/whisper.cpp "$raiz/oido/whisper.cpp"
  [ "$(git -C "$raiz/oido/whisper.cpp" rev-parse HEAD)" = 2eeeba56e9edd762b4b38467bab96c2517163158 ] || { echo "whisper.cpp no es la versión esperada"; exit 1; }
  patch -s -d "$raiz/oido/whisper.cpp" -p1 < "$raiz/oido/whisper.patch"
fi
cd "$raiz"; export MACOSX_DEPLOYMENT_TARGET=12.0
falla=0
for m in oido escucha boca; do
  if cmake -S $m -B motores-tmp/$m -DCMAKE_BUILD_TYPE=Release > motores-tmp/$m.log 2>&1 && cmake --build motores-tmp/$m -j 4 --target $m >> motores-tmp/$m.log 2>&1
  then cp "$(find motores-tmp/$m -type f -name $m -perm -u+x | head -1)" "$listo/"; echo "$m: compilado"
  else echo "$m: NO COMPILA"; grep -E 'error|Error|Undefined|symbol' motores-tmp/$m.log | head -30; falla=1; fi
done
[ $falla = 0 ] || exit 1
for m in oido escucha boca; do otool -L "$listo/$m" | tail -n +2; done | sort -u
