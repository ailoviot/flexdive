"""flexDive-Windows.zip, lo que baja `install.ps1`: lo mismo que el instalador ligero, más la lista de archivos y cómo quitarlo.
paquete.py <carpeta con los programas> <carpeta de los modelos> <versión> <salida.zip>   (lo llama también armar.py)
paquete.py sumas <carpeta con lo que se publica>   escribe SHA256SUMS.txt"""
import hashlib, sys, zipfile
from pathlib import Path
AQUI = Path(__file__).resolve().parent
OIDOS = ("datos/voz/parakeet/", "datos/voz/ligero/")  # flexDive los baja solo


def armar_zip(pares, version, salida):
    """`pares`: (archivo, ruta dentro de la instalación)."""
    pares = sorted([(a, r) for a, r in pares if not r.startswith(OIDOS)] + [(AQUI / "desinstalar.ps1", "desinstalar.ps1")], key=lambda p: p[1])
    lista = [r.replace("/", "\\") for _, r in pares] + ["version.txt", "archivos.txt"]
    with zipfile.ZipFile(salida, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for a, r in pares: z.write(a, r)
        z.writestr("version.txt", version + "\r\n"); z.writestr("archivos.txt", "\r\n".join(lista) + "\r\n")
    print(f"{salida} · {len(lista)} archivos · {Path(salida).stat().st_size / 1e6:.0f} MB")


def sumas(carpeta):
    carpeta = Path(carpeta); lineas = []
    for a in sorted(p for p in carpeta.iterdir() if p.is_file() and p.name != "SHA256SUMS.txt"):
        with a.open("rb") as f: lineas.append(f"{hashlib.file_digest(f, 'sha256').hexdigest()}  {a.name}\n")
    (carpeta / "SHA256SUMS.txt").write_bytes("".join(lineas).encode()); print(len(lineas), "sumas")


if __name__ == "__main__":
    if sys.argv[1] == "sumas": sumas(sys.argv[2])
    else:
        programas, voz = Path(sys.argv[1]), Path(sys.argv[2])
        pares = [(p, p.relative_to(programas).as_posix()) for p in programas.rglob("*") if p.is_file()]
        pares += [(p, "datos/voz/" + p.relative_to(voz).as_posix()) for p in voz.rglob("*") if p.is_file()]
        armar_zip(pares, sys.argv[3], sys.argv[4])
