use anyhow::Result;
use plataforma::sin_hacer;

use crate::medios::{AccionMedio, Medio};

pub fn listar() -> Result<Vec<Medio>> {
    Err(sin_hacer("saber qué suena"))
}

pub fn controlar(_accion: AccionMedio, _filtro: Option<&str>) -> Result<usize> {
    Err(sin_hacer("controlar lo que suena"))
}

pub fn saltar(_segundos: i32) -> Result<bool> {
    Err(sin_hacer("controlar lo que suena"))
}
