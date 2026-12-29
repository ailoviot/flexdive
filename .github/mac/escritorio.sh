#!/bin/bash
# Las manos y la cápsula con TextEdit y Safari, en el Mac de prueba de GitHub (se borra al terminar). Nunca en el de una persona:
# le da a la prueba, sin preguntar, los permisos que en un Mac tuyo solo puedes dar tú.
[ "$GITHUB_ACTIONS" = true ] || { echo "solo en GitHub"; exit 1; }
cd "$(dirname "$0")/../.."; mkdir -p fotos app/datos
P=$(cargo test --locked -p plataforma -p cerebro -p nucleo -p voz -p manos -p flexdive --lib --bins --tests --no-run --message-format=json 2>/dev/null |
  python3 -c 'import json,sys
for l in sys.stdin:
    if l.startswith("{") and (d := json.loads(l)).get("executable") and d["target"]["name"] == "escritorio_mac": print(d["executable"])' | tail -1)
[ -x "$P" ] || { echo "no encuentro la prueba de escritorio"; exit 1; }
cp target/debug/{flexdive,manos} app/
printf 'idioma = "es"\nasistente = "Luna"\nnombre_elegido = true\natajo = "ctrl+alt+espacio"\n[voz]\nhablar = false\natento_al_nombre = false\n' > app/datos/flexdive.toml
permiso() {
  for s in kTCCServiceAccessibility kTCCServiceScreenCapture kTCCServicePostEvent kTCCServiceListenEvent kTCCServiceAudioCapture kTCCServiceMicrophone; do
    for b in "/Library/Application Support/com.apple.TCC/TCC.db" "$HOME/Library/Application Support/com.apple.TCC/TCC.db"; do
      sudo sqlite3 "$b" "INSERT OR REPLACE INTO access (service,client,client_type,auth_value,auth_reason,auth_version,indirect_object_identifier,flags,last_modified) VALUES ('$s','$1',1,2,4,1,'UNUSED',0,strftime('%s','now'));" 2>&1 | head -1
    done
  done
}
# Los avisos salen a nombre del programa de GitHub que lanza esto.
for a in $(ps -axo comm | grep -E 'hosted-compute-agent|Runner\.(Worker|Listener)|provisioner' | sort -u | tr ' ' '?'); do permiso "$a"; done
permiso "$P"; permiso "$PWD/app/flexdive"; permiso "$PWD/app/manos"
sw_vers; csrutil status
# Que TextEdit empiece con un documento y no eligiendo un archivo.
defaults write com.apple.TextEdit NSShowAppCentricOpenPanelInsteadOfUntitledFile -bool false
export FLEXDIVE_ESCRITORIO_DE_PRUEBA=1 FLEXDIVE_TECLADO_PRUEBA=1 PUERTO=8765 FLEXDIVE_FOTOS=$PWD/fotos FLEXDIVE_APP=$PWD/app/flexdive
python3 -m http.server $PUERTO --bind 127.0.0.1 --directory .github/mac/paginas >/dev/null 2>&1 & W=$!
echo "127.0.0.1 uno.localhost dos.localhost lienzo.localhost" | sudo tee -a /etc/hosts >/dev/null
mal=0
for n in ${PRUEBAS:-a_ b_ d_ e_ f_ y_muestra}; do
  echo "== $n"; mkdir -p fotos/$n
  # Para la documentación: una foto tras otra, con el nombre de su milisegundo, y la interfaz en inglés.
  if [ $n = y_muestra ]; then
    sed -i '' 's/^idioma = .*/idioma = "en"/' app/datos/flexdive.toml; mkdir -p cuadros
    python3 -c 'import subprocess,time
while True: subprocess.run(["screencapture","-x","-C","-t","jpg",f"cuadros/{int(time.time()*1000)}.jpg"])' & C=$!
  fi
  FLEXDIVE_FOTOS=$PWD/fotos/$n perl -e 'alarm 100; exec @ARGV' "$P" --ignored --test-threads=1 --nocapture $n > fotos/$n/salida.txt 2>&1 || mal=1
  # Si la prueba falló a mitad, la cápsula queda abierta.
  [ -z "$C" ] || { kill $C; ls cuadros | wc -l; mv cuadros fotos/$n/; C=; }
  pkill -x flexdive; cat fotos/$n/salida.txt
  grep -qE "test result: ok\. [1-9]" fotos/$n/salida.txt || { echo "$n: no se ejecutó o falló"; mal=1; }
done
echo "-- registro"; tail -25 app/datos/registro-de-acciones.txt
ls -R fotos | grep -c png; kill $W; exit $mal
