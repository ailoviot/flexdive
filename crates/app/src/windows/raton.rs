//! Un gancho de ratón de bajo nivel: Windows marca cada evento como inyectado (las manos) o real (tú).

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetCursorPos, GetMessageW, GetWindowRect, LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT, SetWindowsHookExW, WH_MOUSE_LL,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
};
use windows::core::PCWSTR;

use crate::raton::{self, Gesto};

/// Solo para pruebas automáticas (variable FLEXDIVE_RATON_PRUEBA): el ratón simulado cuenta como el tuyo.
static SIMULADO_CUENTA: AtomicBool = AtomicBool::new(false);

/// En un hilo propio: los ganchos de bajo nivel necesitan su bucle de mensajes.
pub fn vigilar() {
    SIMULADO_CUENTA.store(std::env::var_os("FLEXDIVE_RATON_PRUEBA").is_some(), Ordering::SeqCst);
    // SAFETY: el gancho vive lo que este hilo, que no termina.
    thread::spawn(|| unsafe {
        let modulo = GetModuleHandleW(PCWSTR::null()).ok().map(|m| HINSTANCE(m.0));
        if SetWindowsHookExW(WH_MOUSE_LL, Some(gancho), modulo, 0).is_err() {
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
    });
}

/// La esquina de arriba a la izquierda de una ventana, en píxeles de la pantalla.
pub fn esquina(ventana: isize) -> Option<(i32, i32)> {
    let mut r = RECT::default();
    // SAFETY: si la ventana ya no existe, Windows devuelve un error.
    unsafe { GetWindowRect(HWND(ventana as *mut core::ffi::c_void), &mut r) }.ok()?;
    Some((r.left, r.top))
}

/// Dónde está el ratón, en píxeles de la pantalla.
pub fn puntero() -> Option<(i32, i32)> {
    let mut p = POINT::default();
    // SAFETY: Windows escribe un POINT en `p`.
    unsafe { GetCursorPos(&mut p) }.ok()?;
    Some((p.x, p.y))
}

unsafe extern "system" fn gancho(codigo: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if codigo >= 0 && raton::activo() {
        // SAFETY: con WH_MOUSE_LL, lparam apunta a un MSLLHOOKSTRUCT válido durante la llamada.
        let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        let gesto = match wparam.0 as u32 {
            WM_MOUSEMOVE => Some(Gesto::Mover),
            WM_LBUTTONDOWN => Some(Gesto::Pulsar),
            WM_LBUTTONUP => Some(Gesto::Soltar),
            _ => None,
        };
        // Lo que inyectan las manos pasa de largo: tiene que llegar al programa de abajo.
        let tuyo = info.flags & LLMHF_INJECTED == 0 || SIMULADO_CUENTA.load(Ordering::SeqCst);
        if tuyo && gesto.is_some_and(|g| raton::recibir(g, info.pt.x, info.pt.y)) {
            return LRESULT(1);
        }
    }
    // SAFETY: se pasa tal como llegó.
    unsafe { CallNextHookEx(None, codigo, wparam, lparam) }
}
