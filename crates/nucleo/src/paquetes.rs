//! Los idiomas que viven cada uno en su archivo (`idiomas/<código>.toml`): sus avisos, sus formas de ser y lo que se
//! dice de viva voz para cada orden. Agregar otro es escribir su archivo, su `.po` y su variante en `Idioma`.
//!
//! Las órdenes de estos idiomas solo se entienden con el suyo puesto (`activar`): entre 30 idiomas una misma palabra
//! quiere decir cosas distintas («a», «ja», «i»). Las de los once primeros se entienden siempre (`locales`).

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

use crate::idioma::Idioma;
use crate::locales::normalizar;

/// Lo que dice la gente, ya normalizado (ver `normalizar`) y lo más largo primero.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ordenes {
    pub frenar: Vec<String>,
    pub terminar: Vec<String>,
    pub dormirse: Vec<String>,
    pub cerrarse: Vec<String>,
    pub si: Vec<String>,
    pub no: Vec<String>,
    /// Lo que se dice antes de la orden y no cambia nada («oye», «bueno»).
    pub muletillas: Vec<String>,
    pub cortesias: Vec<String>,
    /// Lo que se dice después y no cambia nada («por favor», «ahora»).
    pub colas: Vec<String>,
    pub abrir: Vec<String>,
    pub cerrar: Vec<String>,
    pub mostrar: Vec<String>,
    pub buscar: Vec<String>,
    pub poner: Vec<String>,
    pub quitar: Vec<String>,
    pub pausar: Vec<String>,
    pub seguir: Vec<String>,
    /// Abrir con el verbo partido alrededor del nombre («zet Paint aan»).
    pub separables: Vec<(String, String)>,
    pub lo_que_suena: Vec<String>,
    pub esto: Vec<String>,
    pub en: Vec<String>,
    pub uniones: Vec<String>,
    pub sin_guardar: Vec<String>,
    pub articulos: Vec<String>,
    pub frase_pausar: Vec<String>,
    pub frase_seguir: Vec<String>,
    pub siguiente: Vec<String>,
    pub anterior: Vec<String>,
    pub subir_volumen: Vec<String>,
    pub bajar_volumen: Vec<String>,
    pub silenciar: Vec<String>,
    pub ajustes: Vec<String>,
    pub verbos: Vec<String>,
    pub peticiones: Vec<String>,
    /// Palabras con las que una frase no termina.
    pub sigue: Vec<String>,
    /// Uniones que se escriben pegadas a la palabra siguiente («وارسم», en árabe).
    #[serde(default)]
    pub pegadas: Vec<String>,
    /// Nombre dicho → uno de los nombres que ya conoce `locales` («rekenmachine» → «calculadora»).
    pub programas: HashMap<String, String>,
}

impl Ordenes {
    fn normalizadas(mut self) -> Ordenes {
        let todas = [
            &mut self.frenar, &mut self.terminar, &mut self.dormirse, &mut self.cerrarse, &mut self.si, &mut self.no,
            &mut self.muletillas, &mut self.cortesias, &mut self.colas, &mut self.abrir, &mut self.cerrar, &mut self.mostrar,
            &mut self.buscar, &mut self.poner, &mut self.quitar, &mut self.pausar, &mut self.seguir, &mut self.lo_que_suena,
            &mut self.esto, &mut self.en, &mut self.uniones, &mut self.sin_guardar, &mut self.articulos, &mut self.frase_pausar,
            &mut self.frase_seguir, &mut self.siguiente, &mut self.anterior, &mut self.subir_volumen, &mut self.bajar_volumen,
            &mut self.silenciar, &mut self.ajustes, &mut self.verbos, &mut self.peticiones, &mut self.sigue,
            &mut self.pegadas,
        ];
        for lista in todas {
            for f in lista.iter_mut() {
                *f = normalizar(f);
            }
            lista.sort_by_key(|f| std::cmp::Reverse(f.len()));
            lista.dedup();
        }
        for (a, b) in &mut self.separables {
            (*a, *b) = (normalizar(a), normalizar(b));
        }
        self.programas = self.programas.into_iter().map(|(k, v)| (normalizar(&k), v)).collect();
        self
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Archivo {
    personalidades: [String; 4],
    textos: HashMap<String, String>,
    ordenes: Ordenes,
}

/// Un idioma de los once primeros que trae aquí solo sus órdenes: sus avisos siguen en el código.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SoloOrdenes {
    ordenes: Ordenes,
}

pub struct Paquete {
    pub personalidades: [&'static str; 4],
    /// Cada aviso por el nombre de su `Clave`.
    pub textos: HashMap<String, &'static str>,
    pub ordenes: Ordenes,
}

macro_rules! archivos {
    ($($idioma:ident $codigo:literal),+ $(,)?) => {
        fn archivo(idioma: Idioma) -> Option<&'static str> {
            match idioma {
                $(Idioma::$idioma => Some(include_str!(concat!("../idiomas/", $codigo, ".toml"))),)+
                _ => None,
            }
        }
    };
}

archivos! {
    Nl "nl", Pl "pl", Ru "ru", Uk "uk", Cs "cs", Sk "sk", Sl "sl", Hr "hr", Bg "bg", Ro "ro",
    Hu "hu", El "el", Da "da", Sv "sv", Fi "fi", Et "et", Lv "lv", Lt "lt", Mt "mt",
}

/// El paquete del idioma, si vive en su archivo (los once primeros van dentro del código). Se lee una sola vez.
pub fn paquete(idioma: Idioma) -> Option<&'static Paquete> {
    static LEIDOS: [OnceLock<Paquete>; Idioma::TODOS.len()] = [const { OnceLock::new() }; Idioma::TODOS.len()];
    let texto = archivo(idioma)?;
    Some(LEIDOS[idioma.indice()].get_or_init(|| {
        // El archivo va dentro del programa y una prueba los lee todos: aquí no puede fallar.
        let a: Archivo = toml::from_str(texto).unwrap_or_else(|e| panic!("idiomas/{}.toml: {e}", idioma.codigo()));
        // Vive lo que el programa, como los textos escritos en el código.
        let fijo = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
        Paquete {
            personalidades: a.personalidades.map(fijo),
            textos: a.textos.into_iter().map(|(k, v)| (k, fijo(v))).collect(),
            ordenes: a.ordenes.normalizadas(),
        }
    }))
}

/// Las órdenes escritas en un archivo: las de su paquete, o las del árabe, que solo tiene ahí eso.
fn ordenes(idioma: Idioma) -> Option<&'static Ordenes> {
    static ARABE: OnceLock<Ordenes> = OnceLock::new();
    if idioma == Idioma::Ar {
        return Some(ARABE.get_or_init(|| {
            let a: SoloOrdenes = toml::from_str(include_str!("../idiomas/ar.toml")).unwrap_or_else(|e| panic!("idiomas/ar.toml: {e}"));
            a.ordenes.normalizadas()
        }));
    }
    paquete(idioma).map(|p| &p.ordenes)
}

// ───────────── el idioma puesto ─────────────

#[cfg(not(test))]
mod puesto {
    use std::sync::atomic::{AtomicUsize, Ordering};

    static INDICE: AtomicUsize = AtomicUsize::new(0);

    pub fn poner(i: usize) {
        INDICE.store(i, Ordering::Relaxed);
    }

    pub fn cual() -> usize {
        INDICE.load(Ordering::Relaxed)
    }
}

/// En las pruebas, cada una tiene el suyo (corren a la vez, cada una en su hilo).
#[cfg(test)]
mod puesto {
    use std::cell::Cell;

    thread_local!(static INDICE: Cell<usize> = const { Cell::new(0) });

    pub fn poner(i: usize) {
        INDICE.set(i);
    }

    pub fn cual() -> usize {
        INDICE.get()
    }
}

/// El idioma que se habla ahora: desde aquí se entienden también sus órdenes.
pub fn activar(idioma: Idioma) {
    puesto::poner(idioma.indice());
}

/// El idioma puesto y sus órdenes, si las tiene en su archivo.
pub(crate) fn activo() -> Option<(Idioma, &'static Ordenes)> {
    let idioma = *Idioma::TODOS.get(puesto::cual())?;
    ordenes(idioma).map(|o| (idioma, o))
}

/// ¿Está la frase en esa lista del idioma puesto?
pub(crate) fn en_lista(frase: &str, lista: impl Fn(&Ordenes) -> &Vec<String>) -> bool {
    !frase.is_empty() && activo().is_some_and(|(_, o)| lista(o).iter().any(|f| f == frase))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn todos_los_archivos_se_leen_y_ninguna_lista_queda_en_blanco() {
        let con_archivo: Vec<Idioma> = Idioma::TODOS.into_iter().filter(|i| archivo(*i).is_some()).collect();
        assert_eq!(con_archivo.len(), 19);
        for i in con_archivo.into_iter().chain([Idioma::Ar]) {
            let o = ordenes(i).unwrap();
            for (nombre, lista) in [
                ("frenar", &o.frenar), ("terminar", &o.terminar), ("dormirse", &o.dormirse), ("cerrarse", &o.cerrarse),
                ("abrir", &o.abrir), ("cerrar", &o.cerrar), ("verbos", &o.verbos), ("uniones", &o.uniones),
            ] {
                assert!(!lista.is_empty(), "{i:?}: {nombre} vacía");
                assert!(lista.iter().all(|f| !f.trim().is_empty()), "{i:?}: {nombre} con una frase en blanco");
            }
        }
    }
}
