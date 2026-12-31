"""Arma instalador/salida/flexDive-Instalador.exe (completo) y flexDive-Ligero.exe con lo ya compilado. python armar.py
Falla si un programa depende de algo que otro PC puede no tener o si trae la ruta o el usuario de quien lo compila."""
import getpass, re, subprocess, sys, tomllib
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent))
from actualizacion import SISTEMAS, empaquetar
from paquete import armar_zip
sys.stdout.reconfigure(encoding="utf-8")
AQUI = Path(__file__).resolve().parent; RAIZ = AQUI.parent
HUELLA = RAIZ.parent / "modelos-voz/huella.onnx"
if not HUELLA.is_file(): HUELLA = RAIZ.parent / "descargas/voz-propia/wespeaker_en_voxceleb_CAM++_LM.onnx"
guion = (AQUI / "flexDive.iss").read_text(encoding="utf-8-sig")
lugares = {"Programa": "../target/release", "Voz": "../../modelos-voz", "Huella": str(HUELLA), "Ligeros": "../../descargas/oidos-ligeros"}
archivos = [(AQUI / re.sub(r"\{#(\w+)\}", lambda m: lugares[m[1]], r).replace("\\", "/")).resolve() for r in re.findall(r'^Source: "([^"]+)"', guion, re.M)]
fallos = [f"falta {a}" for a in archivos if not a.is_file()]
fallos += [f"comodín en {r}" for r in re.findall(r'^Source: "([^"]*\*[^"]*)"', guion, re.M)]
for a in archivos:
    if a.suffix not in (".exe", ".dll") or not a.is_file(): continue
    b = a.read_bytes().lower()
    for d in (b"vcruntime140", b"msvcp140", b"vcomp140"):
        if d + b".dll" in b or d + b"_1.dll" in b: fallos.append(f"{a.name} necesita {d.decode()}")
    usuario = getpass.getuser().lower()
    if usuario not in ("user", "usuario") and any(f"users\\{usuario}".encode(c) in b for c in ("utf-8", "utf-16-le")): fallos.append(f"{a.name} lleva la carpeta de {usuario}")
if fallos: sys.exit("No se arma:\n- " + "\n- ".join(fallos))
version = tomllib.loads((RAIZ / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
print(f"{len(archivos)} archivos, {sum(a.stat().st_size for a in archivos) / 1e6:.0f} MB, versión {version}")
for nombre, opciones in (("flexDive-Ligero", ["/DLigero"]), ("flexDive-Instalador", [])):
    r = subprocess.run([str(RAIZ.parent / "inno/ISCC.exe"), "/Q", f"/DVersion={version}", f"/DHuella={HUELLA}", *opciones, str(AQUI / "flexDive.iss")])
    if r.returncode: sys.exit(r.returncode)
    s = AQUI / f"salida/{nombre}.exe"; print(f"{s} · {s.stat().st_size / 1e6:.0f} MB")
# Los mismos archivos, cada uno en su sitio, para quien ya lo tiene.
destinos = re.findall(r'^Source: "[^"]+"; DestDir: "\{app\}([^"]*)"(?:; DestName: "([^"]+)")?', guion, re.M)
assert len(destinos) == len(archivos)
pares = [(a, "/".join(p for p in (d.strip("\\").replace("\\", "/"), n or a.name) if p)) for a, (d, n) in zip(archivos, destinos)]
empaquetar(pares, "datos/voz", str(AQUI / "salida" / SISTEMAS["windows-x86_64"]))
armar_zip(pares, version, str(AQUI / "salida/flexDive-Windows.zip"))
