use anyhow::Result;
use nucleo::Idioma;
use plataforma::sin_hacer;

use crate::elegir::VozDisponible;

#[allow(dead_code, reason = "la misma cara que en Windows")]
pub enum Estado {
    Preparando,
    Sonando,
    Quieta,
}

pub fn voces() -> Result<Vec<VozDisponible>> {
    Ok(Vec::new())
}

pub struct VozDelSistema;

impl VozDelSistema {
    pub fn nueva() -> Result<Self> {
        Err(sin_hacer("hablar con las voces del sistema"))
    }

    pub fn decir(&mut self, _texto: &str, _idioma: Idioma, _preferida: &str) -> Result<()> {
        Err(sin_hacer("hablar con las voces del sistema"))
    }

    pub fn pausar(&self, _si: bool) {}

    pub fn estado(&self) -> Estado {
        Estado::Quieta
    }
}
