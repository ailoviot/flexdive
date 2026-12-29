use crate::atajo::{Atajo, SinAtajo};

pub struct Registrado;

impl Registrado {
    pub fn soltar(&self) {}
}

pub fn registrar(_atajo: &Atajo, _al_pulsar: impl Fn() + Send + 'static) -> Result<Registrado, SinAtajo> {
    Err(SinAtajo::NoSePuede(plataforma::sin_hacer("el atajo de teclado").to_string()))
}
