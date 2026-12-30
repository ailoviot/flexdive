"""La voz y el oído en el Mac, sin micrófono: `boca` dice una frase en un WAV y los dos oídos la escriben.
probar_motores.py <carpeta de los motores> <carpeta de los modelos (datos/voz)>"""
import array, os, re, struct, subprocess, sys, tempfile, time, unicodedata, wave

motores, modelos = map(os.path.abspath, sys.argv[1:3])
hilos = str(min(6, max(1, os.cpu_count() - 1)))
FRASES = [
    ("es", "Abre el navegador y busca recetas de arroz con pollo."),
    ("en", "Open the browser and look for a chicken and rice recipe."),
    ("fr", "Ouvre la fenêtre et cherche une chanson tranquille."),
    ("de", "Öffne den Browser und suche nach dem Wetter in Berlin."),
]
tmp = tempfile.mkdtemp()
fallos = 0


def abrir(*orden):
    t = time.time()
    p = subprocess.Popen(orden, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    linea = p.stdout.readline().decode().strip()
    print(os.path.basename(orden[0]), "→", linea, f"en {time.time() - t:.2f} s", flush=True)
    if not linea.startswith("LISTO"):
        sys.exit(1)
    return p


def palabras(s):
    s = "".join(c for c in unicodedata.normalize("NFD", s.lower()) if not unicodedata.combining(c))
    return re.findall(r"\w+", s)


def transcribir(p, muestras):
    p.stdin.write(struct.pack("<I", len(muestras)) + struct.pack(f"<{len(muestras)}f", *muestras) + struct.pack("<I", 0))
    p.stdin.flush()
    _, _, ms, _, texto = (p.stdout.readline().decode().rstrip("\n").split("\t") + [""] * 5)[:5]
    return int(ms), texto


boca = abrir(f"{motores}/boca", f"{modelos}/natural", hilos)
audios = []
for i, (idioma, frase) in enumerate(FRASES):
    ruta = f"{tmp}/{i}.wav"
    boca.stdin.write(f"ARCHIVO\t{ruta}\t{idioma}\t0\t1.0\t5\t{frase}\n".encode())
    boca.stdin.flush()
    print(idioma, boca.stdout.readline().decode().strip().replace("\t", " · "))
    subprocess.run(["afconvert", "-f", "WAVE", "-d", "LEI16@16000", "-c", "1", ruta, ruta + "16.wav"], check=True)
    w = wave.open(ruta + "16.wav")
    audios.append([x / 32768 for x in array.array("h", w.readframes(w.getnframes()))])
boca.stdin.close()
boca.wait(10)

for nombre, orden in [
    ("escucha (Parakeet)", lambda i: (f"{motores}/escucha", f"{modelos}/parakeet", i, hilos)),
    ("oido (Whisper)", lambda i: (f"{motores}/oido", f"{modelos}/ggml-small-q5_1.bin", i, hilos)),
]:
    for (idioma, frase), audio in zip(FRASES, audios):
        p = abrir(*orden(idioma))
        transcribir(p, audio)  # la primera calienta
        ms, texto = transcribir(p, audio)
        p.stdin.close()
        p.wait(10)
        bien = len(set(palabras(frase)) & set(palabras(texto))) / len(set(palabras(frase)))
        fallos += bien < 0.6
        print(f"{nombre} {idioma}: {ms} ms · {bien:.0%} · {texto}", flush=True)
print("FALLOS:", fallos)
sys.exit(fallos > 0)
