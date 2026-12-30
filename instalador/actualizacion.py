"""El paquete ligero con que flexDive se actualiza solo: los programas y, de los modelos, los que cambiaron desde la 0.1.0.
actualizacion.py <carpeta de una instalación> <carpeta de los modelos, desde ella> <salida.tar.gz>
actualizacion.py aviso <carpeta con los paquetes>   escribe actualizacion.json (se firma con plataforma/examples/firmar.rs)"""
import hashlib, json, re, sys, tarfile, tomllib
from pathlib import Path
AQUI = Path(__file__).resolve().parent
SISTEMAS = {"windows-x86_64": "flexDive-Windows-actualizacion.tar.gz", "linux-x86_64": "flexDive-Linux-actualizacion.tar.gz", "darwin-aarch64": "flexDive-Mac-actualizacion.tar.gz"}


def resumen(archivo):
    with open(archivo, "rb") as f: return hashlib.file_digest(f, "sha256").hexdigest()


def empaquetar(pares, voz, salida):
    """`pares`: (archivo, ruta dentro de la instalación). Quien venga de cualquier versión ya tiene los modelos de `modelos-base.txt`,
    y flexDive baja solo el de `modelos-ligeros.txt` que use."""
    base = {r: h for h, r in (l.split("  ", 1) for f in ("modelos-base.txt", "modelos-ligeros.txt") for l in (AQUI / f).read_text(encoding="utf-8").splitlines() if l)}
    # Con otra llave (la de una prueba) quien instale esto ya no recibiría versiones nuevas.
    llave = re.search(r'None => "([0-9a-f]{64})"', (AQUI.parent / "crates/nucleo/src/actualizacion.rs").read_text(encoding="utf-8"))[1]
    programa = next(a for a, r in pares if Path(r).stem == "flexdive" and Path(r).suffix in ("", ".exe"))
    if llave.encode() not in Path(programa).read_bytes(): sys.exit(f"{programa} no lleva la llave de publicar")
    def limpio(i):
        i.uid = i.gid = 0; i.uname = i.gname = ""; return i
    van = 0
    with tarfile.open(salida, "w:gz", compresslevel=9) as t:
        for archivo, ruta in sorted(pares, key=lambda p: p[1]):
            de_voz = ruta.removeprefix(voz + "/") if ruta.startswith(voz + "/") else None
            if de_voz and base.get(de_voz) == resumen(archivo): continue
            t.add(archivo, ruta, recursive=False, filter=limpio); van += 1
    print(f"{salida} · {van} archivos · {Path(salida).stat().st_size / 1e6:.1f} MB")


def aviso(carpeta):
    carpeta = Path(carpeta); version = tomllib.loads((AQUI.parent / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
    hay = {s: {"archivo": a, "sha256": resumen(carpeta / a), "bytes": (carpeta / a).stat().st_size} for s, a in SISTEMAS.items() if (carpeta / a).is_file()}
    f = carpeta / "actualizacion.json"; f.write_bytes((json.dumps({"version": version, "sistemas": hay}, indent=1) + "\n").encode())
    print(version, *hay)


if __name__ == "__main__":
    if sys.argv[1] == "aviso": aviso(*sys.argv[2:])
    else:
        raiz = Path(sys.argv[1])
        empaquetar([(p, p.relative_to(raiz).as_posix()) for p in raiz.rglob("*") if p.is_symlink() or p.is_file()], sys.argv[2], sys.argv[3])
