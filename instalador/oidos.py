"""Prepara lo que se publica una sola vez en la versión «oidos-1»: los oídos que baja la versión ligera (nucleo::oidos).

Uso: python -I oidos.py <carpeta de voz> <salida>. Los comprimidos (gzip) son hasta un tercio menos que esperar.
"""
import os
import shutil
import sys
import zlib

PIEZAS = {
    "parakeet-README.md": "parakeet/README.md",
    "parakeet-tokens.txt": "parakeet/tokens.txt",
    "parakeet-joiner.int8.onnx": "parakeet/joiner.int8.onnx",
    "parakeet-decoder.int8.onnx": "parakeet/decoder.int8.onnx",
    "parakeet-encoder.int8.onnx.gz": "parakeet/encoder.int8.onnx",
    "tinyasr-ar.tzf.gz": "ligero/ar.tzf.gz",
    "tinyasr-hi-mr-ur.tzf.gz": "ligero/hi-mr-ur.tzf.gz",
    "tinyasr-ja.tzf.gz": "ligero/ja.tzf.gz",
    "tinyasr-ko.tzf.gz": "ligero/ko.tzf.gz",
    "tinyasr-zh.tzf.gz": "ligero/zh.tzf.gz",
}


def main():
    voz, salida = sys.argv[1:3]
    os.makedirs(salida, exist_ok=True)
    for nombre, ruta in PIEZAS.items():
        destino = os.path.join(salida, nombre)
        with open(os.path.join(voz, ruta), "rb") as de, open(destino, "wb") as a:
            if nombre.endswith(".gz") and not ruta.endswith(".gz"):
                # Pesos casi al azar: buscar repeticiones solo estorba.
                z = zlib.compressobj(9, zlib.DEFLATED, 31, 9, zlib.Z_HUFFMAN_ONLY)
                while b := de.read(1 << 20):
                    a.write(z.compress(b))
                a.write(z.flush())
            else:
                shutil.copyfileobj(de, a, 1 << 20)
        print(f"{os.path.getsize(destino):>12}  {nombre}")


if __name__ == "__main__":
    main()
