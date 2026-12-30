"""El oído ligero sin micrófono: `boca` dice una orden en cada idioma y `ligero` la escribe.
probar_ligero.py <boca> <ligero> <carpeta de los modelos (datos/voz)> [carpeta de los .tzf]"""
import array, difflib, os, struct, subprocess, sys, tempfile, time, unicodedata, wave
boca, ligero, voz = map(os.path.abspath, sys.argv[1:4]); tzf = sys.argv[4] if len(sys.argv) > 4 else voz + "/ligero"
hilos = str(min(6, max(1, os.cpu_count() - 1))); fallos = 0; tmp = tempfile.mkdtemp()
FRASES = [("ar", "ar", "ارفع الصوت."), ("hi", "hi-mr-ur", "आवाज़ कम करो।"), ("ja", "ja", "音量を下げて。"), ("ko", "ko", "계산기 열어 줘.")]
def norma(t): return "".join(c for c in unicodedata.normalize("NFC", t) if unicodedata.category(c)[0] in "LMN")
def abrir(*o):
    p = subprocess.Popen(o, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL); l = p.stdout.readline().decode().strip()
    if not l.startswith("LISTO"): sys.exit(f"{o[0]}: {l}")
    return p
b = abrir(boca, voz + "/natural", hilos)
for i, m, frase in FRASES:
    r = f"{tmp}/{i}.wav"; b.stdin.write(f"ARCHIVO\t{r}\t{i}\t0\t1.0\t5\t{frase}\n".encode()); b.stdin.flush(); b.stdout.readline()
    with wave.open(r) as w: n, hz = w.getnchannels(), w.getframerate(); a = array.array("h", w.readframes(w.getnframes()))[::n]
    p = hz / 16000; x = [sum(a[int(k*p):max(int((k+1)*p), int(k*p)+1)]) / max(int((k+1)*p) - int(k*p), 1) / 32768 for k in range(int(len(a) / p))]
    t = time.time(); o = abrir(ligero, f"{tzf}/{m}.tzf.gz", i, hilos); carga = time.time() - t
    for _ in range(2):
        o.stdin.write(struct.pack("<I", len(x)) + array.array("f", x).tobytes() + struct.pack("<I", 0)); o.stdin.flush(); s = o.stdout.readline().decode().rstrip("\n").split("\t")
    o.stdin.close(); o.wait(10); bien = difflib.SequenceMatcher(None, norma(s[4]), norma(frase)).ratio() >= 0.75; fallos += not bien
    print(f"{i}: carga {carga:.2f} s · {s[2]} ms · confianza {s[3]} · {'bien' if bien else 'MAL'} · {s[4]}", flush=True)
print("FALLOS:", fallos); sys.exit(fallos > 0)
