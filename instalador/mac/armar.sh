#!/bin/bash
# Arma flexDive.app y flexDive-Mac.dmg (Mac con chip de Apple) con lo ya compilado. Solo en un Mac.
# armar.sh <carpeta de flexdive y manos> <carpeta de los motores> <carpeta de los modelos> <carpeta de licencias> <carpeta de salida>
set -euo pipefail
aqui=$(cd "$(dirname "$0")" && pwd); raiz=$aqui/../..; mkdir -p "$5"; salida=$(cd "$5" && pwd)
version=$(sed -n 's/^version *= *"\(.*\)"/\1/p' "$raiz/Cargo.toml" | head -1)
t=$(mktemp -d); app=$t/flexDive.app; c=$app/Contents; mkdir -p "$c/MacOS" "$c/Resources/voz"

for p in flexdive manos ligero; do cp "$1/$p" "$c/MacOS/"; done
for p in oido escucha boca; do cp "$2/$p" "$c/MacOS/"; done
cp -a "$2"/*.dylib "$c/MacOS/"
# Los modelos: los mismos archivos que en Windows y Linux.
cp -R "$3"/. "$c/Resources/voz/"; rm -f "$c/Resources/voz/ggml-small-q5_1.bin"
cp -R "$4" "$c/Resources/licencias"; cp "$raiz"/instalador/{LICENCIAS,CONDICIONES}.txt "$c/Resources/"

i=$t/flexDive.iconset; mkdir "$i"
for n in 16 32 128 256 512; do
  sips -z $n $n "$aqui/icono.png" --out "$i/icon_${n}x$n.png" >/dev/null
  sips -z $((n * 2)) $((n * 2)) "$aqui/icono.png" --out "$i/icon_${n}x$n@2x.png" >/dev/null
done
iconutil -c icns "$i" -o "$c/Resources/flexDive.icns"

# hdiutil a veces falla con «Resource busy» mientras el sistema revisa los archivos recién copiados: se reintenta.
imagen() {
  for n in 1 2 3 4 5; do hdiutil create -volname flexDive -srcfolder "$t" -format ULFO -ov "$1" && return; df -h "$t" | tail -1; sleep $((n * 5)); done
  return 1
}

# El Mac más viejo en el que arrancan todas sus piezas.
minimo=$(for f in "$c"/MacOS/*; do otool -l "$f" | awk '/LC_BUILD_VERSION/{b=1} b&&/minos/{print $2; b=0}'; done | sort -V | tail -1)
sed -e "s/@VERSION@/$version/g" -e "s/@MINIMO@/$minimo/" "$aqui/Info.plist" > "$c/Info.plist"
for l in es en; do mkdir "$c/Resources/$l.lproj"; cp "$aqui/$l.strings" "$c/Resources/$l.lproj/InfoPlist.strings"; done
plutil -lint "$c/Info.plist" "$c"/Resources/*.lproj/InfoPlist.strings

# Firma local (sin cuenta de Apple): sin ella, un Mac con chip de Apple no la abre. De dentro hacia fuera.
find "$c/MacOS" -type f ! -name flexdive -print0 | xargs -0 -n1 codesign --force --sign -
codesign --force --sign - "$app"; codesign --verify --deep --strict "$app"

ln -s /Applications "$t/Applications"; rm -rf "$i"
imagen "$salida/flexDive-Mac.dmg"
python3 "$raiz/instalador/actualizacion.py" "$c" Resources/voz "$salida/flexDive-Mac-actualizacion.tar.gz"
rm -rf "$salida/flexDive.app"; cp -a "$app" "$salida/"
# La ligera: la misma sin los oídos (flexDive los baja a la biblioteca de la persona) y vuelta a firmar.
rm -r "$c/Resources/voz/parakeet" "$c/Resources/voz/ligero"
codesign --force --sign - "$app"; codesign --verify --deep --strict "$app"
imagen "$salida/flexDive-Mac-ligero.dmg"; rm -rf "$t"
echo "macOS $minimo o más nuevo"; du -sh "$salida"/*; shasum -a 256 "$salida/flexDive-Mac.dmg"
