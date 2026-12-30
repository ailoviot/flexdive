//! El ratón y el teclado: aquí basta `enigo`.

use anyhow::{Result, anyhow};
use enigo::{Direction, Enigo, InputResult, Key, Keyboard, Settings};

/// Cuántas letras se escriben de una vez, entre freno y freno.
pub const TRAMO: usize = 40;

pub type Entrada = Enigo;

pub fn tomar() -> Result<Entrada> {
    Enigo::new(&Settings::default()).map_err(|e| anyhow!("no pude tomar el teclado y el ratón: {e}"))
}

/// Escribe `texto`. Los saltos y tabuladores van como teclas: `enigo` los manda además como carácter, y un programa que
/// atiende las dos cosas (Word) los hace dos veces: pasa de celda y la sangra.
pub fn escribir(e: &mut Entrada, texto: &str) -> InputResult<()> {
    for (letras, tecla) in partes(texto) {
        if !letras.is_empty() {
            e.text(letras)?;
        }
        if let Some(t) = tecla {
            e.key(t, Direction::Click)?;
        }
    }
    Ok(())
}

/// El texto en trozos sin saltos ni tabuladores, cada uno con la tecla que le sigue.
fn partes(texto: &str) -> impl Iterator<Item = (&str, Option<Key>)> {
    texto.split_inclusive(['\n', '\t']).map(|trozo| {
        if let Some(t) = trozo.strip_suffix('\n') {
            (t.trim_end_matches('\r'), Some(Key::Return))
        } else if let Some(t) = trozo.strip_suffix('\t') {
            (t, Some(Key::Tab))
        } else {
            (trozo, None)
        }
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn los_saltos_y_tabuladores_van_solo_como_teclas() {
        let p: Vec<_> = partes("Región\tAltura\r\n\tHuila").collect();
        assert_eq!(p, [("Región", Some(Key::Tab)), ("Altura", Some(Key::Return)), ("", Some(Key::Tab)), ("Huila", None)]);
        assert_eq!(partes("").count(), 0);
        assert!(partes("a\tb\nc").all(|(t, _)| !t.contains(['\t', '\n'])));
    }
}
