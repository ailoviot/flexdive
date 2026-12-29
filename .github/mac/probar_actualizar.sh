#!/bin/bash
# Una flexDive «vieja» instalada se cambia sola por la recién armada: baja, comprueba la firma, pone y vuelve a abrir. Solo en GitHub.
[ "$GITHUB_ACTIONS" = true ] || { echo "solo en GitHub"; exit 1; }
set -e; L=$(cd "$1" && pwd); F=$PWD/fotos-app; mkdir -p "$F"; D="$HOME/Library/Application Support/flexDive"; A=/Applications/flexDive.app
nueva=$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -1); O=$(brew --prefix openssl@3)/bin/openssl
python3 instalador/actualizacion.py aviso "$L"
K=$(mktemp -d); $O genpkey -algorithm ed25519 -out $K/k.pem
$O pkeyutl -sign -inkey $K/k.pem -rawin -in "$L/actualizacion.json" | xxd -p -c 200 > "$L/actualizacion.json.firma"
# La vieja: el mismo código con otro número y la llave de esta prueba.
cp Cargo.toml $K/; sed -i '' "s/^version = \"$nueva\"/version = \"0.0.9\"/" Cargo.toml
FLEXDIVE_LLAVE_DE_PRUEBA=$($O pkey -in $K/k.pem -pubout -outform DER | tail -c 32 | xxd -p -c 64) MACOSX_DEPLOYMENT_TARGET=12.0 cargo build --release -p flexdive --bins 2>&1 | tail -2
rm -rf "$A"; cp -R "$L/flexDive.app" /Applications/; cp target/release/flexdive "$A/Contents/MacOS/"; cp $K/Cargo.toml Cargo.toml
sed -i '' "s/$nueva/0.0.9/g" "$A/Contents/Info.plist"; codesign --force --sign - "$A"; "$A/Contents/MacOS/flexdive" --version
printf 'idioma = "es"\nasistente = "Luna"\nnombre_elegido = true\n' > "$D/flexdive.toml"; rm -f "$D/registro-de-acciones.txt"
(cd "$L" && exec python3 -c '
import http.server,os,socketserver
class S(http.server.SimpleHTTPRequestHandler):
    def translate_path(s,p): return os.path.join(os.getcwd(),os.path.basename(p))
class T(http.server.ThreadingHTTPServer):
    # La de fábrica pregunta el nombre del equipo, y en un Mac eso puede tardar medio minuto.
    def server_bind(s): socketserver.TCPServer.server_bind(s); s.server_name,s.server_port="local",8777
T(("127.0.0.1",8777),S).serve_forever()') & S=$!
for n in $(seq 1 60); do curl -fsS -m 2 http://127.0.0.1:8777/actualizacion.json && break; sleep 1; done; echo "servidor listo en el intento $n"
open --env FLEXDIVE_VERSIONES=http://127.0.0.1:8777 --env FLEXDIVE_ACTUALIZAR=1 "$A"
es() { [ "$(/usr/libexec/PlistBuddy -c 'Print CFBundleShortVersionString' "$A/Contents/Info.plist")" = "$nueva" ] && [ ! -d "$D/actualizacion" ] && pgrep -x flexdive >/dev/null; }
for n in $(seq 1 90); do es && break; sleep 1; done; sleep 6; screencapture -x "$F/actualizada.png"; kill $S
cat "$D/registro-de-acciones.txt" | tee "$F/registro-actualizar.txt" | cut -c1-160
es || { echo "no se actualizó"; ls -R "$D/actualizacion" 2>/dev/null | head -20; exit 1; }
[ "$("$A/Contents/MacOS/flexdive" --version)" = "$nueva" ]; grep -q 'asistente = "Luna"' "$D/flexdive.toml"
codesign --verify --deep --strict "$A" && echo "actualizada a la $nueva, con su configuración y la firma intacta"; pkill -x flexdive || true
