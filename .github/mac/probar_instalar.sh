#!/bin/bash
# install.sh en un equipo limpio: instala, abre, reinstala, rechaza una descarga alterada y se quita. Solo en GitHub.
[ "$GITHUB_ACTIONS" = true ] || { echo "solo en GitHub"; exit 1; }
set -e; p=$PWD/publicado; mkdir "$p" "$p/mala"; export FLEXDIVE_FROM=file://$p FLEXDIVE_NO_OPEN=1
if [ "$(uname)" = Darwin ]; then n=flexDive-Mac.dmg; a=/Applications/flexDive.app; bin=$a/Contents/MacOS/flexdive
else n=flexDive-Linux.tar.xz; a=$HOME/.local/share/flexDive; bin=$a/flexdive; fi
curl -fsSL -o "$p/$n" "$DE/$n"; (cd "$p"; python3 -c "import hashlib,sys;print(hashlib.file_digest(open(sys.argv[1],'rb'),'sha256').hexdigest()+'  '+sys.argv[1])" $n > SHA256SUMS.txt)
if [ "$(uname)" = Linux ]; then
  echo "== sin las bibliotecas tiene que decir cuáles faltan"; bash install.sh > sin.txt 2>&1 && echo "ya estaban todas" || { cat sin.txt; o=$(grep -o 'apt install.*' sin.txt); sudo apt-get update -qq; sudo apt-get install -y -qq ${o#apt install } xvfb >/dev/null; }
fi
echo "== instalar, leído de la entrada como en «curl | bash»"; cat install.sh | bash; ls "$a"; [ -x "$bin" ]
echo "== encima"; cat install.sh | bash
echo "== descarga alterada"; cp "$p/SHA256SUMS.txt" "$p/mala/"; echo roto > "$p/mala/$n"; if FLEXDIVE_FROM=file://$p/mala bash install.sh; then echo "MAL: la aceptó"; exit 1; fi; [ -x "$bin" ]
echo "== abrir"; if [ "$(uname)" = Darwin ]; then xattr -l "$a"; codesign --verify --deep --strict "$a"; open "$a"; else (cd "$a"; xvfb-run -a ./flexdive >/dev/null 2>&1 &) ; fi
sleep 12; pgrep -f "[f]lexDive.*flexdive\$|^./flexdive" ; echo "abierto y sigue vivo"; pkill -x flexdive; sleep 3
echo "== quitar"; cat install.sh | bash -s -- --remove; [ ! -e "$bin" ]; echo TODO BIEN
