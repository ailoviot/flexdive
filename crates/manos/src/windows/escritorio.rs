//! Ventanas, puntero y teclado global.

use std::ffi::c_void;
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, OpenThread, THREAD_QUERY_LIMITED_INFORMATION, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::System::WindowsProgramming::QueryThreadCycleTime;
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, CURSORINFO, CallNextHookEx, EnumWindows, GW_OWNER, GWL_EXSTYLE, GetClassNameW, GetCursorInfo,
    GetCursorPos, GetForegroundWindow, GetMessageW, GetWindow, GetWindowLongPtrW, GetWindowRect,
    GetWindowThreadProcessId, IDC_APPSTARTING, IDC_WAIT, InternalGetWindowText, IsHungAppWindow, IsIconic, IsWindow, IsWindowVisible,
    KBDLLHOOKSTRUCT, LLKHF_INJECTED, LoadCursorW, MSG, PostMessageW, SW_RESTORE, SetForegroundWindow, SetWindowsHookExW,
    SMTO_ABORTIFHUNG, SendMessageTimeoutW, ShowWindow, WH_KEYBOARD_LL, WM_CLOSE, WM_KEYDOWN, WM_NULL, WM_SYSKEYDOWN, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, PCWSTR, PWSTR};

use crate::sistema::Ventana;

/// Lo que dura un cuadro en los programas que miran el ratón una vez por cuadro; 0 si reciben todos sus movimientos.
pub const CUADRO_US: u64 = 0;

fn hwnd(id: isize) -> HWND {
    HWND(id as *mut c_void)
}

/// Píxeles reales en todas las llamadas (Windows al 125 % mentiría sin esto).
pub fn pixeles_reales() {
    // Si ya estaba fijado (por ejemplo por una biblioteca) Windows devuelve error: da igual.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

/// Hora, minuto, segundo y milésima del reloj de la persona.
pub fn hora_local() -> (u16, u16, u16, u16) {
    let h = unsafe { GetLocalTime() };
    (h.wHour, h.wMinute, h.wSecond, h.wMilliseconds)
}

unsafe extern "system" fn gancho_teclado(codigo: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if codigo >= 0 && (wparam.0 as u32 == WM_KEYDOWN || wparam.0 as u32 == WM_SYSKEYDOWN) {
        // SAFETY: con WH_KEYBOARD_LL, lparam apunta a un KBDLLHOOKSTRUCT válido durante la llamada.
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        // Solo cuentan las teclas que pulsa la persona: las que enviamos nosotros llegan marcadas.
        let inyectada = info.flags.0 & LLKHF_INJECTED.0 != 0;
        if info.vkCode == VK_ESCAPE.0 as u32 && !inyectada {
            crate::sistema::esc_pulsado();
        }
    }
    unsafe { CallNextHookEx(None, codigo, wparam, lparam) }
}

/// Escucha el teclado en un hilo propio (los ganchos de bajo nivel necesitan su bucle de mensajes).
pub fn vigilar_esc() {
    thread::spawn(|| unsafe {
        let modulo = GetModuleHandleW(PCWSTR::null()).ok().map(|m| HINSTANCE(m.0));
        if let Err(e) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(gancho_teclado), modulo, 0) {
            crate::sistema::anotar("ERROR", &format!("no pude vigilar Esc: {e}"));
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
    });
}

/// El cursor de espera o el de «abriendo un programa», o una ventana activa que no responde.
pub fn ocupado() -> bool {
    unsafe {
        let activa = GetForegroundWindow();
        if !activa.0.is_null() && IsHungAppWindow(activa).as_bool() {
            return true;
        }
        let mut info = CURSORINFO { cbSize: std::mem::size_of::<CURSORINFO>() as u32, ..Default::default() };
        if GetCursorInfo(&mut info).is_err() {
            return false;
        }
        [IDC_WAIT, IDC_APPSTARTING].into_iter().any(|id| LoadCursorW(None, id).is_ok_and(|c| c == info.hCursor))
    }
}

/// Espera a que el programa de esa ventana acabe lo que hace y vuelva a atender, como mucho `tope`. Mientras calcula,
/// un programa puede tirar o entender mal lo que se le teclea (FreeCAD al crear una pieza, 29-12: «ctrl+a» le llegaba
/// como «a» y se perdían medidas).
pub fn esperar_atencion(id: isize, tope: Duration) {
    let fin = Instant::now() + tope;
    let hilo = Hilo::de(id);
    let trabaja_hasta = Instant::now() + TRABAJO_MAX;
    // Desde cuándo está libre, si estuvo ocupado: algunos contestan a mitad del cálculo y vuelven a él.
    let mut libre: Option<Instant> = None;
    loop {
        let antes = Instant::now();
        if antes >= fin {
            return;
        }
        // Un mensaje vacío: vuelve cuando su hilo lo recoge, en menos de un milisegundo si está libre.
        let ms = (fin - antes).as_millis() as u32;
        unsafe { SendMessageTimeoutW(hwnd(id), WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, ms, None) };
        let tarde = antes.elapsed() > PRONTO || con_reloj();
        if tarde || hilo.as_ref().is_some_and(|h| h.trabaja() && Instant::now() < trabaja_hasta) {
            libre = Some(Instant::now());
        } else if libre.is_none_or(|l| l.elapsed() >= CALMA) {
            return;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

/// Como mucho se espera esto a un hilo que contesta pero no para: puede ser un vídeo o un juego, que nunca paran.
const TRABAJO_MAX: Duration = Duration::from_millis(500);

/// El hilo que lee el ratón y el teclado de una ventana. Mientras redibuja puede contestar que está libre y no leerlos.
struct Hilo(HANDLE);

impl Hilo {
    fn de(id: isize) -> Option<Self> {
        let hilo = unsafe { GetWindowThreadProcessId(hwnd(id), None) };
        (hilo != 0).then(|| unsafe { OpenThread(THREAD_QUERY_LIMITED_INFORMATION, false, hilo) }.ok().map(Hilo))?
    }

    /// ¿Pasó calculando más de la mitad de los últimos milisegundos?
    #[cfg(target_arch = "x86_64")]
    fn trabaja(&self) -> bool {
        let gasto = || {
            let mut c = 0u64;
            unsafe { QueryThreadCycleTime(self.0, &mut c) }.is_ok().then(|| (c, unsafe { std::arch::x86_64::_rdtsc() }))
        };
        let Some((c0, t0)) = gasto() else { return false };
        thread::sleep(Duration::from_millis(8));
        gasto().is_some_and(|(c1, t1)| c1.saturating_sub(c0) * 2 > t1.saturating_sub(t0))
    }

    #[cfg(not(target_arch = "x86_64"))]
    fn trabaja(&self) -> bool {
        false
    }
}

impl Drop for Hilo {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Un programa libre contesta antes de esto.
const PRONTO: Duration = Duration::from_millis(15);
/// Después de estar ocupado, tiene que seguir libre este tiempo.
const CALMA: Duration = Duration::from_millis(60);

/// ¿El puntero es el reloj de espera?
fn con_reloj() -> bool {
    let mut info = CURSORINFO { cbSize: std::mem::size_of::<CURSORINFO>() as u32, ..Default::default() };
    unsafe { GetCursorInfo(&mut info).is_ok() && LoadCursorW(None, IDC_WAIT).is_ok_and(|c| c == info.hCursor) }
}

/// ¿No responde a Windows?
pub fn colgada(id: isize) -> bool {
    unsafe { IsHungAppWindow(hwnd(id)) }.as_bool()
}

/// El título que guarda Windows, sin preguntárselo a la ventana. `GetWindowText` sí le pregunta a las de este mismo proceso:
/// si su hilo esperaba a quien lee, los dos quedaban esperando para siempre (29-12, «Descargarlo» en Ajustes).
fn titulo_de(h: HWND) -> String {
    let mut buf = [0u16; 512];
    // SAFETY: Windows escribe como mucho lo que mide `buf`.
    let leidos = unsafe { InternalGetWindowText(h, &mut buf) };
    String::from_utf16_lossy(&buf[..leidos.max(0) as usize])
}

#[cfg(test)]
mod pruebas_del_titulo {
    use std::sync::mpsc;
    use std::time::Duration;

    use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WINDOW_STYLE};
    use windows::core::w;

    use super::*;

    /// Una ventana propia que no atiende (su hilo espera justo este resultado) no puede trabar a quien lee su título.
    #[test]
    fn el_titulo_de_una_ventana_propia_ocupada_se_lee_igual() {
        // SAFETY: una ventana invisible de este hilo, que se destruye al final.
        let h = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("Ajustes ñ 中"), WINDOW_STYLE(0), 0, 0, 1, 1, None, None, None, None) }
            .expect("ventana");
        let id = h.0 as isize;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || tx.send(titulo_de(hwnd(id))));
        let leido = rx.recv_timeout(Duration::from_secs(3));
        let _ = unsafe { DestroyWindow(h) };
        assert_eq!(leido.as_deref(), Ok("Ajustes ñ 中"));
    }
}

/// El identificador con que el menú Inicio conoce la app de esa ventana (Paint, Fotos, Reloj…); vacío si es un programa
/// clásico.
pub fn app_de(id: isize) -> String {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd(id), Some(&mut pid));
        let Ok(proceso) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut buf = [0u16; 256];
        let mut largo = buf.len() as u32;
        let r = GetApplicationUserModelId(proceso, &mut largo, Some(PWSTR(buf.as_mut_ptr())));
        let _ = CloseHandle(proceso);
        if r.0 != 0 || largo == 0 { String::new() } else { String::from_utf16_lossy(&buf[..largo as usize - 1]) }
    }
}

/// Izquierda, arriba, derecha y abajo de una ventana, en píxeles de la pantalla.
pub fn bordes(id: isize) -> Option<(i32, i32, i32, i32)> {
    let mut r = RECT::default();
    // SAFETY: `r` vive durante la llamada; con un identificador que ya no existe, devuelve error.
    unsafe { GetWindowRect(hwnd(id), &mut r) }.ok()?;
    Some((r.left, r.top, r.right, r.bottom))
}

pub fn puntero() -> Option<(i32, i32)> {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p) }.is_ok().then_some((p.x, p.y))
}

fn programa_de(h: HWND) -> String {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let Ok(proceso) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut buf = [0u16; 520];
        let mut largo = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(proceso, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut largo).is_ok();
        let _ = CloseHandle(proceso);
        if !ok {
            return String::new();
        }
        let ruta = String::from_utf16_lossy(&buf[..largo as usize]);
        ruta.rsplit('\\').next().unwrap_or("").to_string()
    }
}

/// Ventanas que una persona reconocería: visibles, con título, sin dueño y no ocultas por Windows.
fn es_de_usuario(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() || titulo_de(h).trim().is_empty() {
            return false;
        }
        if GetWindow(h, GW_OWNER).is_ok_and(|o| !o.0.is_null()) {
            return false;
        }
        if GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return false;
        }
        let mut oculta = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut oculta as *mut u32 as *mut c_void, 4);
        oculta == 0
    }
}

unsafe extern "system" fn juntar_ventana(h: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: lparam es el &mut Vec<isize> que pasa `ventanas` y vive mientras dura EnumWindows.
    let lista = unsafe { &mut *(lparam.0 as *mut Vec<isize>) };
    lista.push(h.0 as isize);
    BOOL(1)
}

fn todas() -> Vec<isize> {
    let mut ids: Vec<isize> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(juntar_ventana), LPARAM(&mut ids as *mut Vec<isize> as isize));
    }
    ids
}

/// La que tiene el teclado; 0 si ninguna.
pub fn activa() -> isize {
    unsafe { GetForegroundWindow() }.0 as isize
}

/// Una ventana tal como está ahora.
pub fn describir(id: isize) -> Ventana {
    Ventana {
        id,
        titulo: titulo_de(hwnd(id)),
        programa: programa_de(hwnd(id)),
        minimizada: unsafe { IsIconic(hwnd(id)) }.as_bool(),
        activa: id == activa(),
    }
}

/// Las de la persona, de delante a atrás.
pub fn ventanas() -> Vec<Ventana> {
    todas().into_iter().filter(|&id| es_de_usuario(hwnd(id))).map(describir).collect()
}

/// La trae al frente. Windows lo impide a quien no tuvo la última entrada, así que nos unimos un instante a la cola de
/// entrada de la ventana activa.
pub fn traer(id: isize) {
    let destino = hwnd(id);
    unsafe {
        if IsIconic(destino).as_bool() {
            let _ = ShowWindow(destino, SW_RESTORE);
        }
        let actual = GetForegroundWindow();
        let hilo_actual = GetWindowThreadProcessId(actual, None);
        let mio = GetCurrentThreadId();
        let unido = hilo_actual != 0 && hilo_actual != mio && AttachThreadInput(mio, hilo_actual, true).as_bool();
        let _ = BringWindowToTop(destino);
        let _ = SetForegroundWindow(destino);
        if unido {
            let _ = AttachThreadInput(mio, hilo_actual, false);
        }
    }
}

/// El segundo intento, con Alt pulsada: eso cuenta como «última entrada».
pub fn traer_con_alt_pulsada(id: isize) {
    unsafe {
        let _ = SetForegroundWindow(hwnd(id));
    }
}

fn clase_de(h: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// ¿Es el escritorio o la barra de tareas? A esas, cerrar es apagar el PC.
pub fn es_del_escritorio(id: isize) -> bool {
    ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"].contains(&clase_de(hwnd(id)).as_str())
}

/// Le pide que se cierre, como la X.
pub fn pedir_cierre(id: isize) -> anyhow::Result<()> {
    unsafe { PostMessageW(Some(hwnd(id)), WM_CLOSE, WPARAM(0), LPARAM(0)) }.map_err(|e| anyhow::anyhow!("{e}"))
}

pub fn existe(id: isize) -> bool {
    unsafe { IsWindow(Some(hwnd(id))) }.as_bool()
}

pub fn se_ve(id: isize) -> bool {
    unsafe { IsWindowVisible(hwnd(id)) }.as_bool()
}

/// El proceso de una ventana.
pub fn proceso_de(id: isize) -> u32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd(id), Some(&mut pid)) };
    pid
}

/// Las ventanas a la vista de un proceso (sus avisos también).
pub fn del_proceso(pid: u32) -> Vec<isize> {
    todas().into_iter().filter(|&id| proceso_de(id) == pid && se_ve(id)).collect()
}
