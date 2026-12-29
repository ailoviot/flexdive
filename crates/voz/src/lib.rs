//! Voz de flexDive, sin cuentas ni internet (lo que pide al sistema operativo está en `windows/` y en `otros/`):
//! - `Oido`: micrófono con cancelación de eco, detector de voz neuronal (`silero`, o por nivel con `vad`)
//!   y Whisper local (`motor`); ambos dentro del programa `oido.exe`.
//! - `Boca`: la voz natural (`natural`, Supertonic 3 en `boca.exe`), Fish Audio (`fish`, por internet) o, de respaldo,
//!   las voces del sistema (por ejemplo Sabina y Raúl en español).
//! - `huella`: de quién es la voz de cada frase, en un proceso aparte.
//! - `elegir`: reglas puras para escoger la voz.

pub mod boca;
pub mod cercana;
pub mod elegir;
pub mod fish;
pub mod huella;
pub mod llamadas;
pub mod microfono;
pub mod motor;
pub mod natural;
pub mod oido;
pub mod salidas;
pub mod silero;
pub mod vad;

// Lo propio de cada sistema operativo, con la misma cara.
#[cfg(not(windows))]
#[path = "otros/mod.rs"]
mod so;
#[cfg(windows)]
#[path = "windows/mod.rs"]
mod so;

pub use boca::{AjustesBoca, Boca};
pub use oido::{AjustesOido, EventoOido, FalloOido, Oido};
