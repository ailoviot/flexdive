"""Reúne en una carpeta los textos de licencia que hay que entregar con flexDive.
python licencias.py <metadatos de cargo> <carpeta de textos descargados> <carpeta de salida>"""
import collections, json, shutil, sys
from pathlib import Path
RAIZ = Path(__file__).resolve().parent.parent
MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
"""


def leer(p):
    return Path(p).read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip() + "\n"


def bibliotecas(metadatos):
    """Los textos de cada biblioteca de Rust, sin repetir los iguales; las que no traen el suyo dicen cuál es y de quién."""
    textos, sin = collections.defaultdict(list), []
    for p in sorted(json.loads(leer(metadatos))["packages"], key=lambda p: p["name"]):
        if not p["source"] and "vendor" not in Path(p["manifest_path"]).parts:
            continue  # las propias
        nombre, carpeta = f'{p["name"]} {p["version"]}', Path(p["manifest_path"]).parent
        suyos = sorted(a for a in carpeta.iterdir() if a.is_file() and a.name.upper().startswith(("LICEN", "COPYING", "NOTICE", "UNLICENSE", "COPYRIGHT")))
        for a in suyos:
            textos[leer(a)].append(nombre)
        if not suyos:
            sin.append(f'- {nombre}: {p["license"]}. {", ".join(p["authors"]) or "sus autores / its authors"}. {p["repository"] or ""}')
    raya = "=" * 78
    partes = [f"{raya}\n{', '.join(n)}\n{raya}\n\n{t}" for t, n in sorted(textos.items(), key=lambda x: -len(x[1]))]
    return ("Bibliotecas de Rust que lleva flexDive / Rust libraries included in flexDive\n\nEstas no traen el texto y usan el de su licencia, que está más abajo "
            "/ These ship no text and use that of their license, found below:\n" + "\n".join(sin) + f"\n\n{raya}\nMIT\n{raya}\n\n{MIT}\n" + "\n".join(partes))


if __name__ == "__main__":
    metadatos, bajados, salida = map(Path, sys.argv[1:4])
    salida.mkdir(parents=True, exist_ok=True)
    for a in ("SUPERTONIC-3.txt", "SLINT-GPL-3.0.txt", "SHERPA-ONNX.txt", "ONNXRUNTIME.txt", "ONNXRUNTIME-TERCEROS.txt"):
        shutil.copyfile(bajados / a, salida / a)
    (salida / "FLEXDIVE-AGPL-3.0.txt").write_text(leer(RAIZ / "LICENSE"), encoding="utf-8")
    (salida / "WHISPER-Y-SILERO.txt").write_text(
        "whisper.cpp / ggml\n\n" + leer(RAIZ / "oido/whisper.cpp/LICENSE") + "\nWhisper (modelo / model)\n\nMIT License\n\nCopyright (c) 2022 OpenAI\n\n" + MIT
        + "\nSilero VAD (modelo / model)\n\nMIT License\n\nCopyright (c) 2020-present Silero Team\n\n" + MIT, encoding="utf-8")
    texto = bibliotecas(metadatos)
    assert "Apache License" in texto and "MIT License" in texto
    (salida / "BIBLIOTECAS-RUST.txt").write_text(texto, encoding="utf-8")
    print(*(f"{a.name} {a.stat().st_size // 1024 + 1} KB" for a in sorted(salida.iterdir())), sep="\n")
