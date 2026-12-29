use anyhow::{Result, bail};

use super::sonido::Parlante;

/// El altavoz: trozos de audio que suenan en orden.
pub struct Altavoz(Parlante);

impl Altavoz {
    /// Por la salida elegida (si está conectada) o por la del sistema.
    pub fn abrir(salida: &str, hz: u32) -> Result<Self> {
        let Some(p) = Parlante::abrir(salida.trim(), hz) else { bail!("no pude abrir el altavoz") };
        Ok(Altavoz(p))
    }

    /// En pausa mientras alguien habla (se retoma desde donde iba).
    pub fn pausar(&mut self, si: bool) {
        self.0.pausar(si);
    }

    pub fn tocar(&mut self, muestras: Vec<i16>) {
        self.0.tocar(&muestras);
    }

    pub fn sonando(&self) -> bool {
        self.0.sonando()
    }
}
