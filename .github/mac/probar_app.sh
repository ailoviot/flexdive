#!/bin/bash
# Instala flexDive como lo haría una persona (abrir el .dmg y copiarla a Aplicaciones), la abre y mira qué cuenta. Solo en GitHub.
[ "$GITHUB_ACTIONS" = true ] || { echo "solo en GitHub"; exit 1; }
F=$PWD/fotos-app; mkdir -p "$F"; D="$HOME/Library/Application Support/flexDive"
V=$(hdiutil attach -nobrowse "$1" | sed -n 's/.*\(\/Volumes\/.*\)/\1/p' | tail -1); ls -la "$V"
cp -R "$V/flexDive.app" /Applications/; hdiutil detach -quiet "$V"
A=/Applications/flexDive.app; ID=io.github.ailoviot.flexdive
codesign -dv "$A" 2>&1 | grep -E "Identifier|Signature"; spctl -a -vv "$A" 2>&1 | head -3
for s in kTCCServiceAccessibility kTCCServiceScreenCapture kTCCServiceMicrophone kTCCServiceAudioCapture kTCCServiceListenEvent kTCCServicePostEvent; do
  for b in "/Library/Application Support/com.apple.TCC/TCC.db" "$HOME/Library/Application Support/com.apple.TCC/TCC.db"; do
    sudo sqlite3 "$b" "INSERT OR REPLACE INTO access (service,client,client_type,auth_value,auth_reason,auth_version,indirect_object_identifier,flags,last_modified) VALUES ('$s','$ID',0,2,4,1,'UNUSED',0,strftime('%s','now'));" 2>&1 | head -1
  done
done
t=$(python3 -c 'import time;print(time.time())')
open "$A"; for n in $(seq 1 100); do pgrep -x flexdive >/dev/null && break; sleep .1; done
python3 -c "import time;print('arranca a los', round(time.time()-$t,1), 's')"
sleep 12; screencapture -x "$F/bienvenida.png"
P=$(pgrep -x flexdive) || { echo "se cerró sola"; ls -t ~/Library/Logs/DiagnosticReports | head; exit 1; }
# Segunda vez con el nombre ya elegido y la voz puesta, como un día cualquiera.
kill "$P"; sleep 2; cat "$D/flexdive.toml" > "$F/fabrica.toml"
printf 'idioma = "es"\nasistente = "Luna"\nnombre_elegido = true\n[voz]\nhablar = true\natento_al_nombre = true\n' > "$D/flexdive.toml"
open "$A"; sleep 20; screencapture -x "$F/atenta.png"
echo "-- procesos (MB, %CPU)"; ps -axo pid,rss,pcpu,comm | awk '/flexDive.app/{printf "%s %d %s %s\n",$1,$2/1024,$3,$4}'
echo "-- registro"; cat "$D/registro-de-acciones.txt" | tee "$F/registro.txt" | tail -40
find "$A" -newer "$F/fabrica.toml" | head -3
pgrep -x flexdive >/dev/null || { echo "se cerró sola"; exit 1; }
codesign --verify --deep --strict "$A" && echo "la firma sigue intacta"
pkill -x flexdive; sleep 2; pgrep -f flexDive.app && echo "quedaron procesos" ; true
