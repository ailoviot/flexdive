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


def persona(nombre, tecla, espero):
    si = SI(cb=C.sizeof(SI)); pi = PI(); t = time.time()
    assert K.CreateProcessW(None, C.create_unicode_buffer(f'conhost.exe powershell -NoProfile -ExecutionPolicy Bypass -Command "{ORDEN}"'), None, None, False, 0x10, None, B, C.byref(si), C.byref(pi))
    pregunta = False
    # conhost a propósito: si no, Windows puede abrirla en Windows Terminal, a la vista de quien usa el PC.
    hijo = subprocess.run(['powershell', '-NoProfile', '-c', f"(Get-CimInstance Win32_Process -Filter 'ParentProcessId={pi.pid}').ProcessId"], capture_output=True, text=True).stdout.split()
    K.FreeConsole(); assert hijo and K.AttachConsole(int(hijo[0])), K.GetLastError()
    while subprocess.run(['tasklist', '/NH', '/FI', f'PID eq {hijo[0]}'], capture_output=True).stdout.find(hijo[0].encode()) >= 0 and time.time() - t < 100:
        if not pregunta and ('acceso directo' in (v := pantalla()) or 'shortcut' in v):
            pregunta = v[-60:]; time.sleep(.4)
            if tecla:
                h = K.CreateFileW('CONIN$', 0xC0000000, 3, None, 3, 0, None)
                for baja in (1, 0): k = KEY(1, 0, baja, 1, tecla[0], 0, tecla[1], 0); K.WriteConsoleInputW(C.c_void_p(h), C.byref(k), 1, C.byref(W.DWORD()))
        time.sleep(.2)
    K.FreeConsole(); hay = os.path.exists(LNK); salida.append(f"{'bien' if hay == espero and pregunta and os.path.exists(D + chr(92) + 'flexdive.exe') else 'MAL'} · {nombre}: preguntó {bool(pregunta)}, acceso {hay}, {time.time() - t:.0f} s")


def quitar():
    subprocess.run(['powershell', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', D + r'\desinstalar.ps1', '-Quiet'], capture_output=True); salida.append(f"{'MAL' if os.path.exists(LNK) or os.path.exists(D + chr(92) + 'flexdive.exe') else 'bien'} · quitado, sin acceso")


def agente(nombre, valor, espero):
    t = time.time(); e = dict(os.environ, **({'FLEXDIVE_DESKTOP': valor} if valor else {}))
    r = subprocess.run(['powershell', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-Command', ORDEN], env=e, capture_output=True, stdin=subprocess.DEVNULL, timeout=60); hay = os.path.exists(LNK)
    salida.append(f"{'bien' if hay == espero and not r.returncode else 'MAL'} · {nombre}: acceso {hay}, {time.time() - t:.0f} s" + ('' if not r.returncode else r.stderr.decode('cp850')[:300]))


salida = []
try:
    persona('contesta Enter', (13, '\r'), True); agente('encima, ya lo tenía', None, True); quitar()
    persona('contesta n', (78, 'n'), False); agente('agente, sin decir nada', None, False); agente('agente con FLEXDIVE_DESKTOP=1', '1', True); quitar()
    persona('no contesta', None, False); quitar()
finally:
    s.kill(); print('\n'.join(salida))
sys.exit(len(salida) < 9 or any(l.startswith('MAL') for l in salida))
