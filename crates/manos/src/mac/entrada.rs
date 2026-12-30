//! El ratón y el teclado, por `enigo`. Los atajos de Windows ya llegan traducidos (`dominio::atajo_en_mac`).

use anyhow::{Result, anyhow, bail};
use enigo::{Enigo, InputResult, Keyboard, Settings};
use plataforma::mac::ax;

/// Cuántas letras se escriben de una vez, entre freno y freno.
pub const TRAMO: usize = 40;

pub type Entrada = Enigo;

pub fn escribir(e: &mut Entrada, texto: &str) -> InputResult<()> {
    e.text(texto)
}

pub fn tomar() -> Result<Entrada> {
    // Sin el permiso, el sistema se traga las teclas sin decir nada.
    if !ax::permitido() {
        bail!("falta el permiso de Accesibilidad: dale a flexDive en Ajustes del Sistema > Privacidad y seguridad > Accesibilidad");
    }
    Enigo::new(&Settings::default()).map_err(|e| anyhow!("no pude tomar el teclado y el ratón: {e}"))
}
