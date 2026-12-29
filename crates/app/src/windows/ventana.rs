use slint::winit_030::winit::platform::windows::{WindowAttributesExtWindows, WindowExtWindows};
use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::winit_030::winit::window::{Window, WindowAttributes};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::Shell::{QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetForegroundWindow, GetWindowLongPtrW, IsWindow, SPI_GETWORKAREA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    SetForegroundWindow, SetWindowLongPtrW, SystemParametersInfoW, WS_EX_NOACTIVATE,
};

use crate::ventana::Area;

fn hwnd(id: isize) -> HWND {
    HWND(id as *mut core::ffi::c_void)
}

pub fn sin_boton_en_la_barra(a: WindowAttributes) -> WindowAttributes {
    a.with_skip_taskbar(true)
}

/// Aquí el sistema no le pone sombra a una ventana sin marco.
pub fn sin_sombra_del_sistema(_w: &Window) {}

pub fn con_boton_en_la_barra(w: &Window) {
    w.set_skip_taskbar(false);
}

pub fn area_de_trabajo(_w: &slint::Window) -> Area {
    let mut r = RECT::default();
    // SAFETY: Windows escribe un RECT en `r`.
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut r as *mut RECT as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
    Area { x: r.left, y: r.top, ancho: r.right - r.left, alto: r.bottom - r.top }
}

pub fn roba_el_foco(id: isize, si: bool) {
    // SAFETY: solo cambia un estilo de nuestra ventana.
    unsafe {
        let estilo = GetWindowLongPtrW(hwnd(id), GWL_EXSTYLE);
        let bit = WS_EX_NOACTIVATE.0 as isize;
        let nuevo = if si { estilo & !bit } else { estilo | bit };
        if nuevo != estilo {
            SetWindowLongPtrW(hwnd(id), GWL_EXSTYLE, nuevo);
        }
    }
}

pub fn pantalla_completa() -> bool {
    matches!(
        // SAFETY: solo pregunta.
        unsafe { SHQueryUserNotificationState() },
        Ok(e) if e == QUNS_BUSY || e == QUNS_RUNNING_D3D_FULL_SCREEN || e == QUNS_PRESENTATION_MODE
    )
}

pub fn con_el_foco() -> Option<isize> {
    // SAFETY: solo pregunta.
    let id = unsafe { GetForegroundWindow() }.0 as isize;
    (id != 0).then_some(id)
}

/// Aquí el aviso de «perdió el teclado» siempre es cierto.
pub fn sigue_con_el_teclado(_id: isize) -> bool {
    false
}

/// Aquí el teclado se toma a la primera.
pub fn falta_el_teclado(_id: isize) -> bool {
    false
}

pub fn devolver_foco(id: isize) {
    // SAFETY: se comprueba que la ventana siga ahí.
    unsafe {
        if IsWindow(Some(hwnd(id))).as_bool() {
            let _ = SetForegroundWindow(hwnd(id));
        }
    }
}

pub fn identificador(w: &Window) -> Option<isize> {
    match w.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}
