use anyhow::Result;
use plataforma::sin_hacer;

use crate::sistema::Control;

pub fn leer(_ventana: isize, _despertar: bool) -> Result<Vec<Control>> {
    Err(sin_hacer("leer los controles de una ventana"))
}

pub struct Botones;

pub struct Boton;

impl Botones {
    pub fn nuevo() -> Result<Self> {
        Err(sin_hacer("leer los controles de una ventana"))
    }

    pub fn buscar(&self, _ventana: isize, _es: impl Fn(&str) -> bool) -> Option<Boton> {
        None
    }
}

impl Boton {
    pub fn nombre(&self) -> String {
        String::new()
    }

    pub fn pulsar(&self) -> bool {
        false
    }

    pub fn centro(&self) -> Result<(i32, i32)> {
        Err(sin_hacer("leer los controles de una ventana"))
    }
}
