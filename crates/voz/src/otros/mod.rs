//! El sonido en Linux y macOS, sobre `sonido/` (miniaudio: PulseAudio, PipeWire por su puente, ALSA y CoreAudio).
//! Por hacer: cancelar el eco en macOS, saber quién graba en macOS y las voces del sistema.

pub mod altavoz;
pub mod eco;
pub mod llamadas;
pub mod microfono;
pub mod salidas;
mod sonido;
pub mod voz_del_sistema;

/// Nada que preparar.
pub fn preparar_hilo() {}
