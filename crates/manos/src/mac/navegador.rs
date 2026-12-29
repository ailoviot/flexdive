//! Las pestañas y la barra de direcciones de un navegador, sin leer la página.

use anyhow::Result;
use plataforma::mac::ax::{self, Elemento, Visto};

use super::accesible::{nombre, recorrer, ventana};

/// Lo que se recorre, como mucho, de los controles propios de un navegador (sin la página).
const MAX_CONTROLES: usize = 900;

pub struct Lector;

pub struct Pestana {
    pub titulo: String,
    pub elegida: bool,
    el: Elemento,
}

/// Un navegador abierto: sus pestañas y su barra de direcciones.
pub struct Navegador {
    pub ventana: isize,
    pub pestanas: Vec<Pestana>,
    marco: Elemento,
    barra: Option<Elemento>,
}

fn es_pestana(v: &Visto) -> bool {
    v.subpapel == "AXTabButton" || v.papel == "AXRadioButton"
}

fn es_campo(v: &Visto) -> bool {
    matches!(v.papel.as_str(), "AXTextField" | "AXComboBox")
}

/// La de delante lo dice con su valor (Chrome, Safari) o con que está elegida (Firefox).
fn elegida(v: &Visto) -> bool {
    v.elegido || v.valor.as_ref().and_then(ax::si).unwrap_or(false)
}

impl Lector {
    pub fn nuevo() -> Result<Self> {
        Ok(Lector)
    }

    pub fn leer(&self, id: isize) -> Result<Navegador> {
        let marco = ventana(id)?;
        let hoja = |v: &Visto| v.papel == "AXWebArea" || es_pestana(v) || es_campo(v);
        let todos = recorrer(vec![marco.clone()], MAX_CONTROLES, |v| !hoja(v));
        // Un panel lateral también puede tener pestañas: las del navegador están juntas y son las primeras.
        let grupo = todos.iter().find(|v| es_pestana(v)).and_then(|v| v.el.uno("AXParent"));
        let suyas = todos.iter().filter(|v| es_pestana(v) && v.el.uno("AXParent") == grupo);
        let mut pestanas: Vec<Pestana> = suyas.map(|v| Pestana { titulo: nombre(v), elegida: elegida(v), el: v.el.clone() }).collect();
        // Safari, con una sola, no enseña la barra de pestañas: es la ventana misma.
        if pestanas.is_empty() {
            let titulo = marco.texto("AXTitle").unwrap_or_default();
            pestanas.push(Pestana { titulo, elegida: true, el: marco.clone() });
        }
        let barra = todos.iter().find(|v| es_campo(v)).map(|v| v.el.clone());
        Ok(Navegador { ventana: id, pestanas, marco, barra })
    }
}

impl Navegador {
    pub fn tiene_barra(&self) -> bool {
        self.barra.is_some()
    }

    /// Mientras se escribe en la barra, lo escrito; si no, la dirección de la página (la barra la enseña recortada).
    pub fn direccion(&self) -> String {
        let Some(b) = &self.barra else { return String::new() };
        let en_ella = b.si("AXFocused").unwrap_or(false);
        let pagina = || self.marco.texto("AXDocument").filter(|d| !d.is_empty());
        (if en_ella { None } else { pagina() }).or_else(|| b.texto("AXValue")).unwrap_or_default()
    }

    /// Le da el teclado a la barra. `false` si no se deja.
    pub fn ir_a_la_barra(&self) -> bool {
        self.barra.as_ref().is_some_and(|b| b.poner("AXFocused", true))
    }

    /// ¿Lo que se escriba cae en la barra?
    pub fn en_la_barra(&self, _lector: &Lector) -> bool {
        self.barra.as_ref().is_some_and(|b| b.si("AXFocused").unwrap_or(false))
    }
}

impl Pestana {
    fn es_la_ventana(&self) -> bool {
        self.el.texto("AXRole").as_deref() == Some("AXWindow")
    }

    /// Pide pasar a ella.
    pub fn elegir(&self) -> bool {
        self.es_la_ventana() || self.el.hacer("AXPress")
    }

    pub fn esta_elegida(&self) -> Option<bool> {
        let v = self.el.ver()?;
        Some(v.papel == "AXWindow" || elegida(&v))
    }

    pub fn titulo_ahora(&self) -> Option<String> {
        self.el.ver().map(|v| nombre(&v))
    }

    /// Pulsa su botón de cerrar, si es el único que enseña (los demás silencian o fijan). Safari contesta con un error aunque la
    /// cierre, porque el botón desaparece al pulsarlo: si se cerró lo dice quien cuenta las que quedan. Repetirlo por otro camino
    /// cerraría la siguiente.
    pub fn cerrar(&self, _lector: &Lector) -> bool {
        if self.es_la_ventana() {
            return false;
        }
        let botones: Vec<Elemento> = self.el.varios("AXChildren").into_iter().filter(|b| b.texto("AXRole").as_deref() == Some("AXButton")).collect();
        let [uno] = &botones[..] else { return false };
        uno.hacer("AXPress");
        true
    }
}
