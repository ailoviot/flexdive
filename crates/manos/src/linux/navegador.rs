//! Las pestañas y la barra de direcciones de un navegador, sin leer la página.

use anyhow::Result;

use super::accesible::{Arbol, Nodo, Visto, estado, papel};
use super::controles::pulsar;

/// Lo que se recorre, como mucho, de los controles propios de un navegador (sin la página).
const MAX_CONTROLES: usize = 900;

pub struct Lector(Arbol);

pub struct Pestana {
    pub titulo: String,
    pub elegida: bool,
    arbol: Arbol,
    nodo: Nodo,
}

/// Un navegador abierto: sus pestañas y su barra de direcciones.
pub struct Navegador {
    pub ventana: isize,
    pub pestanas: Vec<Pestana>,
    arbol: Arbol,
    barra: Option<Nodo>,
}

impl Lector {
    pub fn nuevo() -> Result<Self> {
        Arbol::nuevo().map(Lector)
    }

    pub fn leer(&self, ventana: isize) -> Result<Navegador> {
        let arbol = &self.0;
        let raiz = arbol.ventana(ventana)?;
        // La página ni se mira: puede tener miles de controles, y pestañas suyas. Tampoco lo de dentro de una pestaña.
        let hoja = |v: &Visto| papel::DOCUMENTO.contains(&v.papel) || v.papel == papel::PESTANA || es_campo(v);
        let todos = arbol.recorrer(&raiz, MAX_CONTROLES, |v| !hoja(v));
        let mut pestanas: Vec<&Visto> = todos.iter().filter(|v| v.papel == papel::PESTANA).collect();
        // Los paneles laterales también usan pestañas: las del navegador están todas al mismo nivel, y son las primeras.
        let grupo = pestanas.first().and_then(|p| arbol.padre(&p.nodo));
        pestanas.retain(|p| arbol.padre(&p.nodo) == grupo);
        let titulos = arbol.nombres(pestanas.iter().copied());
        let pestanas = pestanas.into_iter().zip(titulos).map(|(v, titulo)| Pestana {
            titulo,
            elegida: v.esta(estado::ELEGIDO),
            arbol: arbol.clone(),
            nodo: v.nodo.clone(),
        });
        let barra = todos.iter().find(|v| es_campo(v) && v.esta(estado::A_LA_VISTA)).map(|v| v.nodo.clone());
        Ok(Navegador { ventana, pestanas: pestanas.collect(), arbol: arbol.clone(), barra })
    }
}

fn es_campo(v: &Visto) -> bool {
    // La barra de Firefox es una lista desplegable en la que se escribe.
    papel::ENTRADA.contains(&v.papel) || [papel::TEXTO, papel::COMBO].contains(&v.papel) && v.esta(estado::EDITABLE)
}

impl Navegador {
    pub fn tiene_barra(&self) -> bool {
        self.barra.is_some()
    }

    pub fn direccion(&self) -> String {
        self.barra.as_ref().and_then(|b| self.arbol.textos(std::iter::once(b), 4_000).pop()?).unwrap_or_default()
    }

    /// Le da el teclado a la barra. `false` si no se deja.
    pub fn ir_a_la_barra(&self) -> bool {
        self.barra.as_ref().is_some_and(|b| self.arbol.dar_el_teclado(b))
    }

    /// ¿Lo que se escriba cae en la barra?
    pub fn en_la_barra(&self, lector: &Lector) -> bool {
        self.barra.as_ref().and_then(|b| lector.0.estados(b)).is_some_and(|v| v.esta(estado::CON_EL_TECLADO))
    }
}

impl Pestana {
    /// Pide pasar a ella.
    pub fn elegir(&self) -> bool {
        pulsar(&self.arbol, &self.nodo) || self.arbol.elegir(&self.nodo)
    }

    pub fn esta_elegida(&self) -> Option<bool> {
        self.arbol.estados(&self.nodo).map(|v| v.esta(estado::ELEGIDO))
    }

    pub fn titulo_ahora(&self) -> Option<String> {
        self.arbol.nombre(&self.nodo)
    }

    /// Pulsa su botón de cerrar, si es el único que enseña (los demás silencian o fijan).
    pub fn cerrar(&self, lector: &Lector) -> bool {
        let botones: Vec<Visto> = lector.0.hijos(&self.nodo).into_iter().filter(|v| papel::BOTON.contains(&v.papel)).collect();
        matches!(&botones[..], [uno] if pulsar(&lector.0, &uno.nodo))
    }
}
