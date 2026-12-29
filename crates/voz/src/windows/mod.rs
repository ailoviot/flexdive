//! El sonido en Windows: WASAPI para el micrófono, su cancelador de eco, `waveOut` y sus voces.

pub mod altavoz;
pub mod eco;
pub mod llamadas;
pub mod microfono;
pub mod salidas;
pub mod voz_del_sistema;

use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

pub fn preparar_hilo() {
    // WinRT y WASAPI necesitan COM en cada hilo; si ya estaba iniciado, Windows lo dice y da igual.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}
