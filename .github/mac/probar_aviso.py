"""Windows de verdad: el aviso de versión nueva, con ratón. Una copia del código de ahora que se cree la 0.0.9 encuentra la publicada,
avisa, «Después» lo quita, y en otra vuelta «Actualizar» la cambia y la vuelve a abrir. Solo en GitHub.
probar_aviso.py <flexdive.exe que se cree la 0.0.9> <llave de prueba .pem> <versión publicada>"""
import ctypes as C, hashlib, http.server, json, os, re, shutil, subprocess, sys, threading, time
from PIL import ImageGrab
if os.environ.get('GITHUB_ACTIONS') != 'true': sys.exit('solo en GitHub')
VIEJA, PEM, PUB = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2]), sys.argv[3]
A = os.environ['LOCALAPPDATA'] + r'\Programs\flexDive'; L = A + r'\datos\registro-de-acciones.txt'; F = os.path.abspath('fotos-aviso'); W = os.path.abspath('web'); U = C.windll.user32
N = 'flexDive-Windows-actualizacion.tar.gz'; b = open(W + '\\' + N, 'rb').read(); j = W + r'\actualizacion.json'; os.makedirs(F, exist_ok=True)
open(j, 'w', newline='').write(json.dumps({'version': PUB, 'sistemas': {'windows-x86_64': {'archivo': N, 'sha256': hashlib.sha256(b).hexdigest(), 'bytes': len(b)}}}))
subprocess.run(['openssl', 'pkeyutl', '-sign', '-inkey', PEM, '-rawin', '-in', j, '-out', 'f.bin'], check=True); open(j + '.firma', 'w').write(open('f.bin', 'rb').read().hex())


class S(http.server.SimpleHTTPRequestHandler):
    def translate_path(self, p): return os.path.join(W, os.path.basename(p))
    def log_message(self, *a): pass


threading.Thread(target=http.server.ThreadingHTTPServer(('127.0.0.1', 8779), S).serve_forever, daemon=True).start()
reg = lambda: open(L, encoding='utf8', errors='replace').read() if os.path.exists(L) else ''
version = lambda: subprocess.run([A + r'\flexdive.exe', '--version'], capture_output=True, text=True).stdout.strip()
def foto(n): i = ImageGrab.grab(); w = i.width; i.crop((w // 2 - 400, 0, w // 2 + 400, 160)).save(f'{F}/{n}.png'); return i
def espera(t, tope):
    f = time.time() + tope
    while time.time() < f and t not in reg(): time.sleep(.2)
    return t in reg()
def clic(x, y):
    # Una sola llegada y quieto: así fallaba.
    U.SetCursorPos(x - 3, y); time.sleep(.05); U.mouse_event(1, 3, 0, 0, 0); time.sleep(.6); U.mouse_event(2, 0, 0, 0, 0); time.sleep(.08); U.mouse_event(4, 0, 0, 0, 0)
def cerrar(): subprocess.run(['taskkill', '/IM', 'flexdive.exe', '/T', '/F'], capture_output=True); time.sleep(1.5)
def abrir():
    shutil.copy(VIEJA, A + r'\flexdive.exe'); os.path.exists(L) and os.remove(L)
    open(A + r'\datos\flexdive.toml', 'w', encoding='utf8').write('idioma = "es"\nasistente = "Luna"\nnombre_elegido = true\n[voz]\nhablar = false\natento_al_nombre = false\n')
    subprocess.Popen([A + r'\flexdive.exe'], cwd=A, env=dict(os.environ, FLEXDIVE_VERSIONES='http://127.0.0.1:8779', FLEXDIVE_RATON_PRUEBA='1', FLEXDIVE_SIN_PANTALLA='1'), creationflags=8)
def boton(blanco):
    """El centro del botón claro («Actualizar»), buscado en la pantalla; el otro va justo a su derecha."""
    i = ImageGrab.grab().convert('RGB'); m = i.width // 2
    p = [(x, y) for y in range(40, 90) for x in range(m - 200, m + 200) if min(i.getpixel((x, y))) > 215]
    xs, ys = [q[0] for q in p], [q[1] for q in p]; x0, x1 = min(xs), max(xs); y = (min(ys) + max(ys)) // 2
    return ((x0 + x1) // 2, y) if blanco else (x1 + 50, y)


mal = 0
for v in range(3):
    U.SetCursorPos(100, 500); abrir(); ok = espera('te aviso', 50); time.sleep(1.5); foto(f'{v}-aviso'); print('avisa', ok, flush=True)
    if not ok: print(reg()); mal = 1; break
    actualizar = v == 2; x, y = boton(actualizar); print('clic en', x, y); clic(x, y); time.sleep(.7); foto(f'{v}-tras-el-clic')
    if actualizar:
        ok = espera('actualizada a la ' + PUB, 60); time.sleep(3); foto('3-lista'); print('actualizada', ok, version(), 'Luna' in open(A + r'\datos\flexdive.toml', encoding='utf8').read()); mal |= not ok or version() != PUB
    else:
        time.sleep(1); i = ImageGrab.grab().convert('RGB'); quitado = min(i.getpixel((x - 60, y))) < 215 or i.getpixel((x, y)) == i.getpixel((x, y + 200)); print('«Después» lo quitó:', quitado); mal |= not quitado
    print('\n'.join(l[:120] for l in reg().splitlines() if re.search('VERSI|SALIR|ERROR', l)), flush=True); cerrar()
sys.exit(mal)
