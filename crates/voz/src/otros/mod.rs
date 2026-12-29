//! El sonido en Linux y macOS, sobre `sonido/` (miniaudio: PulseAudio, PipeWire por su puente, ALSA y CoreAudio).
//! Lo que solo tiene macOS está en `mac/` y en `sonido/mac.mm`. Por hacer: las voces del sistema en Linux.

pub mod altavoz;
pub mod eco;
pub mod llamadas;
pub mod microfono;
pub mod salidas;
mod sonido;
#[cfg(target_os = "macos")]
#[path = "../mac/voz_del_sistema.rs"]
pub mod voz_del_sistema;
#[cfg(not(target_os = "macos"))]
pub mod voz_del_sistema;

/// Nada que preparar.
pub fn preparar_hilo() {}
