"""Los programas de flexDive en un procesador que no tiene AVX (un Nehalem de 2008-2010, emulado con Intel SDE). Solo en GitHub.
probar_sin_avx.py <sde.exe> <carpeta de flexDive> <carpeta con parakeet y tzf> <oido.exe viejo, que debe fallar>"""
import array, difflib, os, random, struct, subprocess, sys, tempfile, threading, time, unicodedata, wave
assert os.environ.get("GITHUB_ACTIONS") == "true", "solo en GitHub"
sde, app, oidos, viejo = map(os.path.abspath, sys.argv[1:5]); voz = app + "/datos/voz"; tmp = tempfile.mkdtemp(); fallos = []
SIN_AVX = [sde, "-nhm", "--"]


def abrir(*o, emulado=True):
    p = subprocess.Popen((SIN_AVX if emulado else []) + list(o), stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    t = time.time(); l = p.stdout.readline().decode(errors="replace").strip()
    print(os.path.basename(o[0]), *[os.path.basename(x) for x in o[1:3]], "→", l[:90] or "se cerró sin decir nada", f"en {time.time() - t:.0f} s", flush=True)
    if not l.startswith("LISTO"): p.kill(); raise RuntimeError(f"{o[0]}: {l!r}")
    return p


def oir(p, x):
    p.stdin.write(struct.pack("<I", len(x)) + array.array("f", x).tobytes() + struct.pack("<I", 0)); p.stdin.flush()
    return p.stdout.readline().decode(errors="replace").rstrip("\n").split("\t")


def norma(t): return "".join(c for c in unicodedata.normalize("NFC", t.lower()) if unicodedata.category(c)[0] in "LMN")


def detector(exe, x, emulado=True):
    p = abrir(exe, "--vad", voz + "/ggml-silero-v5.1.2.bin", emulado=emulado); n = len(x) // 512 * 512
    p.stdin.write(struct.pack("<I", n) + array.array("f", x[:n]).tobytes()); p.stdin.flush()
    d = p.stdout.read(n // 512 * 4); p.stdin.close(); p.wait(60)
    if len(d) != n // 512 * 4: raise RuntimeError("se cerró a mitad")
    return struct.unpack(f"<{n // 512}f", d)


def parte(nombre):
    def con(f):
        def correr():
            t = time.time()
            try: print("BIEN", nombre, "·", f(), f"· {time.time() - t:.0f} s", flush=True)
            except Exception as e: fallos.append(nombre); print("MAL ", nombre, "·", repr(e), flush=True)
        return threading.Thread(target=correr)
    return con


def decir(emulado, idioma, frase):
    b = abrir(app + "/boca.exe", voz + "/natural", "2", emulado=emulado); r = f"{tmp}/{idioma}{emulado}.wav"
    b.stdin.write(f"ARCHIVO\t{r}\t{idioma}\t0\t1.0\t5\t{frase}\n".encode()); b.stdin.flush(); b.stdout.readline(); b.stdin.close(); b.wait(60)
    with wave.open(r) as w: n, hz = w.getnchannels(), w.getframerate(); a = array.array("h", w.readframes(w.getnframes()))[::n]
    p = hz / 16000; return [sum(a[int(k*p):max(int((k+1)*p), int(k*p)+1)]) / max(int((k+1)*p) - int(k*p), 1) / 32768 for k in range(int(len(a) / p))]


ES, JA = "Abre el navegador y busca recetas de arroz.", "音量を下げて。"
es, ja = decir(False, "es", ES), decir(False, "ja", JA)
random.seed(1); con_silencio = es + [random.uniform(-.01, .01) for _ in range(16000)]


@parte("el emulador de verdad no tiene AVX (el detector viejo falla)")
def control():
    try: detector(viejo, es)
    except (RuntimeError, OSError) as e: return f"falla como en el PC antiguo: {str(e)[-40:]}"
    raise RuntimeError("el viejo funcionó: esta prueba no prueba nada")


@parte("oido.exe, el detector de voz")
def vad():
    a, b = detector(app + "/oido.exe", con_silencio, False), detector(app + "/oido.exe", con_silencio); d = max(abs(x - y) for x, y in zip(a, b))
    if d > 0.001 or not any(x > .5 for x in b): raise RuntimeError(f"oye distinto: {d}")
    return f"{sum(x > .5 for x in b)} tramos con voz, iguales que con AVX (diferencia {d:.6f})"


def entiende(exe, modelo, idioma, x, frase):
    p = abrir(exe, modelo, idioma, "2"); s = oir(p, x); p.stdin.close(); p.wait(60)
    if difflib.SequenceMatcher(None, norma(s[-1]), norma(frase)).ratio() < .75: raise RuntimeError(f"entendió {s}")
    return s[-1]


@parte("escucha.exe, el oído europeo")
def europeo(): return entiende(app + "/escucha.exe", oidos + "/parakeet", "es", es, ES)


@parte("ligero.exe, el oído asiático")
def asiatico(): return entiende(app + "/ligero.exe", oidos + "/ja.tzf.gz", "ja", ja, JA)


@parte("escucha.exe --huella, quién habla")
def huella():
    p = abrir(app + "/escucha.exe", "--huella", voz + "/huella.onnx", "2"); s = oir(p, es)
    if len(s[-1].split()) < 100: raise RuntimeError(str(s)[:200])
    return f"{len(s[-1].split())} números"


@parte("boca.exe, la voz")
def habla(): return f"{len(decir(True, 'es', 'Hola, ya abrí el navegador.')) / 16000:.1f} s de voz"


print("\n".join(l for l in subprocess.run([sde, "-help-long"], capture_output=True, text=True).stdout.splitlines() if "chip" in l.lower())[:3000])


@parte("flexdive.exe y manos.exe, el programa")
def programa():
    open(app + "/datos/flexdive.toml", "w", encoding="utf8").write('idioma = "es"\nasistente = "Luna"\nnombre_elegido = true\n[voz]\nhablar = false\n')
    m = subprocess.run(SIN_AVX + [app + "/manos.exe"], input=b'{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"p","version":"1"}}}\n', capture_output=True, timeout=200)
    if b"serverInfo" not in m.stdout: raise RuntimeError(f"manos: {m.returncode} {m.stdout[:80]}")
    # Windows ve el procesador de verdad y usa AVX en lo suyo (comctl32): aquí solo se vigila lo nuestro.
    r = app + "/datos/registro-de-acciones.txt"
    for nombre, antes in ("con AVX", []), ("sin AVX", [sde, "-nhm", "-chip-check-exe-only", "1", "--"]):
        if os.path.exists(r): os.remove(r)
        salida = open(f"{tmp}/{nombre}.txt", "w+b"); p = subprocess.Popen(antes + [app + "/flexdive.exe"], stdout=salida, stderr=salida, cwd=app); t = time.time()
        while time.time() - t < 240 and p.poll() is None and "voz natural lista" not in (open(r, encoding="utf8", errors="replace").read() if os.path.exists(r) else ""): time.sleep(1)
        from PIL import ImageGrab; os.makedirs("fotos-viejo", exist_ok=True); ImageGrab.grab().save(f"fotos-viejo/{nombre}.png")
        muerto = p.poll(); subprocess.run(["taskkill", "/F", "/T", "/PID", str(p.pid)], capture_output=True)
        lineas = open(r, encoding="utf8", errors="replace").read().splitlines() if os.path.exists(r) else []
        salida.seek(0); print(nombre, "código", muerto, "\n".join(["", *("   " + l[:160] for l in lineas[:12])]), "\n   dijo:", salida.read()[-1500:].decode(errors="replace"), flush=True); time.sleep(3)
    if muerto is not None: raise RuntimeError(f"se cerró con {muerto:#x}")
    if "voz natural lista" not in " ".join(lineas): raise RuntimeError("la voz no llegó a cargar")
    return "abierto y funcionando"


partes = [control, vad, europeo, asiatico, huella, habla, programa]
for h in partes[:5]: h.start()
for h in partes[:5]: h.join()
for h in partes[5:]: h.start()
for h in partes[5:]: h.join()
print("FALLOS:", fallos); sys.stdout.flush(); os._exit(bool(fallos))
