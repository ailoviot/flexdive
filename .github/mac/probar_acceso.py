"""Windows: install.ps1 y el quitador de ahora, en una consola de verdad con alguien que contesta con el teclado. Solo en GitHub:
comparte la entrada de «Aplicaciones» y los accesos con el flexDive de quien use el PC."""
import ctypes as C, ctypes.wintypes as W, os, shutil, subprocess, sys, time, urllib.request, zipfile
if os.environ.get('GITHUB_ACTIONS') != 'true': sys.exit('solo en GitHub')
R = os.getcwd(); B = R + r'\prueba-directo'; WEB = B + r'\web'; D = B + r'\inst'; U, K = C.windll.user32, C.windll.kernel32
LNK = subprocess.run(['powershell', '-NoProfile', '-c', "[Environment]::GetFolderPath('Desktop')"], capture_output=True, text=True).stdout.strip() + r'\flexDive.lnk'
os.makedirs(WEB); Z = 'flexDive-Windows.zip'; urllib.request.urlretrieve(os.environ['DE'] + '/' + Z, B + '\\' + Z)
with zipfile.ZipFile(B + '\\' + Z) as v, zipfile.ZipFile(WEB + '\\' + Z, 'w') as n:
    for i in v.namelist(): n.writestr(i, open(R + r'\instalador\desinstalar.ps1', 'rb').read() if i == 'desinstalar.ps1' else v.read(i))
py = [sys.executable, '-I', '-X', 'utf8']; subprocess.run([*py, R + r'\instalador\paquete.py', 'sumas', WEB], check=True)
s = subprocess.Popen([sys.executable, '-m', 'http.server', '8781', '--bind', '127.0.0.1', '--directory', WEB], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
class SI(C.Structure): _fields_ = [('cb', W.DWORD), ('r', W.LPWSTR), ('desk', W.LPWSTR), ('t', W.LPWSTR)] + [(f'n{i}', W.DWORD) for i in range(8)] + [('sw', W.WORD), ('c2', W.WORD), ('r2', C.c_void_p)] + [(f'h{i}', C.c_void_p) for i in range(3)]
class PI(C.Structure): _fields_ = [('p', W.HANDLE), ('t', W.HANDLE), ('pid', W.DWORD), ('tid', W.DWORD)]
class KEY(C.Structure): _fields_ = [('tipo', W.WORD), ('_', W.WORD), ('baja', W.BOOL), ('veces', W.WORD), ('vk', W.WORD), ('scan', W.WORD), ('ch', W.WCHAR), ('ctrl', W.DWORD)]
K.CreateFileW.restype = C.c_void_p; os.environ.update(FLEXDIVE_FROM='http://127.0.0.1:8781', FLEXDIVE_DIR=D, FLEXDIVE_NO_OPEN='1'); os.environ.pop('FLEXDIVE_DESKTOP', None)
ORDEN = f"Get-Content '{R}\\install.ps1' -Raw | Invoke-Expression"


def pantalla():
    h = K.CreateFileW('CONOUT$', 0xC0000000, 3, None, 3, 0, None); b = C.create_unicode_buffer(120 * 25); n = W.DWORD()
    K.ReadConsoleOutputCharacterW(C.c_void_p(h), b, 120 * 25, W.DWORD(0), C.byref(n)); K.CloseHandle(C.c_void_p(h)); return ' '.join(b[:n.value].split())


def persona(nombre, respuestas, espero, donde=None, carpeta=False, desde='C:\\'):
    """Contesta cada pregunta cuando sale; con None no toca el teclado. `carpeta`: también tiene que preguntar dónde."""
    global D
    os.environ.pop('FLEXDIVE_DIR', None) if carpeta else os.environ.update(FLEXDIVE_DIR=D); D = donde or D
    si = SI(cb=C.sizeof(SI)); pi = PI(); t = time.time()
    assert K.CreateProcessW(None, C.create_unicode_buffer(f'conhost.exe powershell -NoProfile -ExecutionPolicy Bypass -Command "{ORDEN}"'), None, None, False, 0x10, None, desde, C.byref(si), C.byref(pi))
    hijo = subprocess.run(['powershell', '-NoProfile', '-c', f"(Get-CimInstance Win32_Process -Filter 'ParentProcessId={pi.pid}').ProcessId"], capture_output=True, text=True).stdout.split()
    K.FreeConsole(); assert hijo and K.AttachConsole(int(hijo[0])), K.GetLastError(); faltan = (['another folder'] if carpeta else []) + ['shortcut?']; vistas = 0; quedan = list(respuestas or [])
    while subprocess.run(['tasklist', '/NH', '/FI', f'PID eq {hijo[0]}'], capture_output=True).stdout.find(hijo[0].encode()) >= 0 and time.time() - t < 110:
        v = pantalla()
        if vistas < len(faltan) and v.count(faltan[vistas]):
            # Una carpeta que no sirve la vuelve a preguntar.
            time.sleep(.4)
            if quedan:
                h = K.CreateFileW('CONIN$', 0xC0000000, 3, None, 3, 0, None)
                while quedan:
                    texto = quedan.pop(0)
                    for ch in texto + '\r':
                        for baja in (1, 0): k = KEY(1, 0, baja, 1, 13 if ch == '\r' else 0, 0, ch, 0); K.WriteConsoleInputW(C.c_void_p(h), C.byref(k), 1, C.byref(W.DWORD()))
                    if faltan[vistas] == 'shortcut?' or not quedan or not quedan[0].startswith('+'): break
                    quedan[0] = quedan[0][1:]; time.sleep(.6)
            vistas += 1
        time.sleep(.2)
    ultima = pantalla(); K.FreeConsole(); hay = os.path.exists(LNK); esta = os.path.exists(D + '\\flexdive.exe')
    destino = subprocess.run(['powershell', '-NoProfile', '-c', f"(New-Object -ComObject WScript.Shell).CreateShortcut('{LNK}').TargetPath"], capture_output=True, text=True).stdout.strip() if hay else ''
    ok = hay == espero and vistas == len(faltan) and esta and (not hay or destino.lower() == (D + '\\flexdive.exe').lower())
    salida.append(f"{'bien' if ok else 'MAL'} · {nombre}: {vistas} preguntas, en {D} {esta}, acceso {hay}, {time.time() - t:.0f} s" + ('' if ok else ' | ' + ultima[-600:]))


def quitar():
    subprocess.run(['powershell', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', D + r'\desinstalar.ps1', '-Quiet'], capture_output=True); salida.append(f"{'MAL' if os.path.exists(LNK) or os.path.exists(D + chr(92) + 'flexdive.exe') else 'bien'} · quitado, sin acceso")


def agente(nombre, valor, espero, desde='C:\\'):
    t = time.time(); e = dict(os.environ, **({'FLEXDIVE_DESKTOP': valor} if valor else {}))
    r = subprocess.run(['powershell', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-Command', ORDEN], env=e, cwd=desde, capture_output=True, stdin=subprocess.DEVNULL, timeout=60); hay = os.path.exists(LNK); esta = os.path.exists(D + '\\flexdive.exe')
    salida.append(f"{'bien' if hay == espero and esta and not r.returncode else 'MAL'} · {nombre}: en {D} {esta}, acceso {hay}, {time.time() - t:.0f} s" + ('' if not r.returncode else r.stderr.decode('cp850')[:300]))


salida = []
try:
    persona('Enter al acceso', [''], True); agente('encima, ya lo tenía', None, True); quitar()
    persona('n al acceso', ['n'], False); agente('agente, sin decir nada', None, False); agente('agente con FLEXDIVE_DESKTOP=1', '1', True); quitar()
    A = os.environ['LOCALAPPDATA'] + r'\Programs\flexDive'; os.makedirs(r'C:\Mis cosas'); open(r'C:\Mis cosas\nota.txt', 'w').write('mía')
    persona('Enter a todo: la de siempre', ['', ''], True, A, True); quitar()
    persona('una mala y luego otra carpeta', ['nada', '+C:\\Otra carpeta', 's'], True, r'C:\Otra carpeta', True); quitar()
    persona('una carpeta con cosas', ['C:/Mis cosas', 'n'], False, r'C:\Mis cosas\flexDive', True); quitar(); salida.append(('bien' if os.path.exists(r'C:\Mis cosas\nota.txt') else 'MAL') + ' · lo que había sigue')
    persona('no contesta nada', None, False, A, True); quitar()
    os.makedirs(r'C:\otro disco\mi proyecto'); subprocess.run(['subst', 'W:', r'C:\otro disco'], check=True); W2 = r'W:\flexDive'
    persona('parado en otro disco: Enter a todo', ['', ''], True, W2, True, 'W:\\'); quitar()
    agente('agente parado en otro disco', None, False, r'W:\mi proyecto'); quitar()
    shutil.rmtree(W2, True); os.makedirs(W2); open(W2 + r'\nota.txt', 'w').write('mía')
    persona('otro disco, con cosas en flexDive', ['', 'n'], False, W2 + r'\flexDive', True, 'W:\\'); quitar(); salida.append(('bien' if os.path.exists(W2 + r'\nota.txt') else 'MAL') + ' · lo que había en el otro disco sigue')
finally:
    s.kill(); print('\n'.join(salida))
sys.exit(len(salida) != 23 or any(l.startswith('MAL') for l in salida))
