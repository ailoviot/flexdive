"""Windows de verdad: mover la barra con el ratón, encogerla y que se quede donde se dejó. Solo en GitHub. probar_arrastre.py <flexdive.exe>"""
import ctypes as C, ctypes.wintypes as W, os, re, shutil, subprocess, sys, time
if os.environ.get('GITHUB_ACTIONS') != 'true': sys.exit('solo en GitHub')
U = C.windll.user32; U.SetProcessDPIAware(); A = os.environ['LOCALAPPDATA'] + r'\Programs\flexDive'; TOML = A + r'\datos\flexdive.toml'
AN, AL = U.GetSystemMetrics(0), U.GetSystemMetrics(1); M = AN // 2; fallos = 0; p = None
def ventana():
    """La cápsula: la única visible de 300 o 680 de ancho."""
    hay = []
    @C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    def ve(h, _):
        d = W.DWORD(); r = W.RECT(); U.GetWindowThreadProcessId(h, C.byref(d)); U.GetWindowRect(h, C.byref(r))
        if d.value == p.pid and U.IsWindowVisible(h) and r.right - r.left in (300, 680): hay.append((r.left, r.top, r.right - r.left, r.bottom - r.top))
        return True
    U.EnumWindows(ve, 0); return hay[0] if hay else None
def ir(x, y, t=.03): U.SetCursorPos(x, y); time.sleep(t)
def boton(si): U.mouse_event(2 if si else 4, 0, 0, 0, 0); time.sleep(.1)
def clic(x, y): ir(x, y, .5); boton(1); boton(0); time.sleep(1)
def arrastra(de, a, pasos=15):
    ir(*de, t=.5); boton(1)
    for i in range(1, pasos + 1): ir(de[0] + (a[0] - de[0]) * i // pasos, de[1] + (a[1] - de[1]) * i // pasos)
    time.sleep(.2); boton(0); time.sleep(.7)
def es(que, hay, quiero, margen=4):
    global fallos; bien = hay is not None and all(q is None or abs(h - q) <= margen for h, q in zip(hay, quiero)); fallos += not bien
    print('bien ' if bien else 'MAL  ', que, hay, '' if bien else f'esperaba {quiero}', flush=True)
def abrir():
    global p; ir(60, AL - 200)
    p = subprocess.Popen([A + r'\flexdive.exe'], cwd=A, env=dict(os.environ, FLEXDIVE_VERSIONES='http://127.0.0.1:1', FLEXDIVE_RATON_PRUEBA='1', FLEXDIVE_SIN_PANTALLA='1'), creationflags=8)
    for _ in range(120):
        if (ventana() or (0, 0, 0))[2] == 300: break
        time.sleep(.5)
    time.sleep(1.5)
def cerrar(): subprocess.run(['taskkill', '/PID', str(p.pid), '/T', '/F'], capture_output=True); time.sleep(1.5)
lugar = lambda: bool(re.search(r'^lugar = ', open(TOML, encoding='utf8').read(), re.M))

shutil.copy(sys.argv[1], A + r'\flexdive.exe')
open(TOML, 'w', encoding='utf8').write('idioma = "es"\nasistente = "Luna"\nnombre_elegido = true\n[voz]\nhablar = false\natento_al_nombre = false\n')
print('pantalla', AN, AL); abrir(); X = M - 100
es('al arrancar, arriba al centro', ventana(), (M - 150, 0, 300))
arrastra((M, 5), (X, 305)); es('la rayita, arrastrada', ventana(), (X - 150, 300, 300)); es('guardado', (lugar(),), (1,), 0)
ir(AN - 40, AL - 150, .5); clic(X, 305); es('un clic la abre ahí mismo', ventana(), (X - 340, 300, 680)); x, y, *_ = ventana() or (X - 340, 300)
arrastra((x + 95, y + 34), (x + 195, y + 134)); es('abierta, por el visor', ventana(), (x + 100, y + 100, 680)); x, y = x + 100, y + 100
arrastra((x + 300, y + 34), (x + 250, y + 14)); es('abierta, por el campo vacío', ventana(), (x - 50, y - 20, 680)); x, y, *_ = ventana() or (x - 50, y - 20)
clic(x + 610 - 10 - 34 - 6 - 17, y + 34); es('«Hacerla pequeña»', ventana(), (None, None, 300)); v = ventana() or (0, 0)
cerrar(); abrir(); es('al reiniciar, donde quedó', ventana(), (v[0], v[1], 300)); arrastra((v[0] + 150, v[1] + 5), (M + 6, 9)); es('cerca de su sitio, vuelve a él', ventana(), (M - 150, 0, 300), 0); es('y lo olvida', (lugar(),), (0,), 0)
cerrar(); sys.exit(fallos)
