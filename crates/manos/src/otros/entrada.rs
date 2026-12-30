//! El ratón y el teclado: aquí basta `enigo`.

use anyhow::{Result, anyhow};
use enigo::{Enigo, InputResult, Keyboard, Settings};

/// Cuántas letras se escriben de una vez, entre freno y freno.
pub const TRAMO: usize = 40;

pub type Entrada = Enigo;

pub fn escribir(e: &mut Entrada, texto: &str) -> InputResult<()> {
    e.text(texto)
}

pub fn tomar() -> Result<Entrada> {
    Enigo::new(&Settings::default()).map_err(|e| anyhow!("no pude tomar el teclado y el ratón: {e}"))
}
