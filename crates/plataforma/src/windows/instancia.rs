use std::thread;

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, ResetEvent, SetEvent, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
use windows::core::HSTRING;

use crate::instancia::Instancia;

/// Lo que se le espera a la anterior si se está cerrando. Si sigue abierta ya recibió el aviso, así que no retrasa nada.
const CERRANDOSE_MS: u32 = 10_000;

pub fn asegurar_unica(sufijo: &str, al_despertar: impl Fn() + Send + 'static) -> Instancia {
    unsafe {
        let candado = CreateMutexW(None, true, &HSTRING::from(format!("Local\\flexDive.Unica{sufijo}")));
        let mut relevo = false;
        if let Ok(anterior) = candado
            && GetLastError() == ERROR_ALREADY_EXISTS
        {
            // La copia abierta puede ponerse al frente (esta es la que recibió el clic).
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            if let Ok(evento) = OpenEventW(EVENT_MODIFY_STATE, false, &HSTRING::from(format!("Local\\flexDive.Despertar{sufijo}"))) {
                let _ = SetEvent(evento);
            }
            // Una que se está cerrando aún tiene el candado y lo suelta al terminar: entonces esta ocupa su lugar.
            let espera = WaitForSingleObject(anterior, CERRANDOSE_MS);
            if espera != WAIT_ABANDONED && espera != WAIT_OBJECT_0 {
                return Instancia::YaAbierta;
            }
            relevo = true;
        }
        // El candado vive mientras viva el proceso.
        std::mem::forget(candado);
        if let Ok(evento) = CreateEventW(None, false, false, &HSTRING::from(format!("Local\\flexDive.Despertar{sufijo}"))) {
            if relevo {
                // El aviso era para la que se cerró.
                let _ = ResetEvent(evento);
            }
            let evento = evento.0 as isize;
            thread::spawn(move || {
                let h = windows::Win32::Foundation::HANDLE(evento as *mut core::ffi::c_void);
                loop {
                    WaitForSingleObject(h, INFINITE);
                    al_despertar();
                }
            });
        }
        Instancia::Primera
    }
}
