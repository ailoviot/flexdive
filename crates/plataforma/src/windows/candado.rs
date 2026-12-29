use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows::core::HSTRING;

pub struct Turno(HANDLE);

impl Turno {
    pub fn pedir(nombre: &str, espera: Duration) -> Option<Self> {
        // SAFETY: el identificador es nuestro y se cierra en todos los caminos (aquí o en `drop`).
        unsafe {
            let h = CreateMutexW(None, false, &HSTRING::from(format!("Local\\flexDive.{nombre}"))).ok()?;
            let r = WaitForSingleObject(h, espera.as_millis() as u32);
            // Abandonado: el otro proceso se cerró con el turno en la mano; ya es nuestro.
            if r == WAIT_OBJECT_0 || r == WAIT_ABANDONED {
                return Some(Self(h));
            }
            let _ = CloseHandle(h);
            None
        }
    }
}

impl Drop for Turno {
    fn drop(&mut self) {
        // SAFETY: lo tiene este mismo hilo desde `pedir` (HANDLE no se puede enviar a otro).
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}
