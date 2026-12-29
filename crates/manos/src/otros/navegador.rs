use anyhow::Result;
use plataforma::sin_hacer;

pub struct Lector;

pub struct Pestana {
    pub titulo: String,
    pub elegida: bool,
}

pub struct Navegador {
    pub ventana: isize,
    pub pestanas: Vec<Pestana>,
}

impl Lector {
    pub fn nuevo() -> Result<Self> {
        Err(sin_hacer("ver las pestañas del navegador"))
    }

    pub fn leer(&self, _ventana: isize) -> Result<Navegador> {
        Err(sin_hacer("ver las pestañas del navegador"))
    }
}

impl Navegador {
    pub fn tiene_barra(&self) -> bool {
        false
    }

    pub fn direccion(&self) -> String {
        String::new()
    }

    pub fn ir_a_la_barra(&self) -> bool {
        false
    }

    pub fn en_la_barra(&self, _lector: &Lector) -> bool {
        false
    }
}

impl Pestana {
    pub fn elegir(&self) -> bool {
        false
    }

    pub fn esta_elegida(&self) -> Option<bool> {
        None
    }

    pub fn titulo_ahora(&self) -> Option<String> {
        None
    }

    pub fn cerrar(&self, _lector: &Lector) -> bool {
        false
    }
}
