//! Los botones, textos y menús de otras ventanas.

use std::thread;
use std::time::Duration;

use anyhow::{Result, anyhow};
use plataforma::mac::ax::{self, Elemento, Visto};
use plataforma::mac::{Bordes, ventanas};

use super::accesible::{dentro, nombre, recorrer, tipo, ventana};
use crate::dominio::recortar;
use crate::sistema::Control;

const TOPE: usize = 6_000;
/// Con menos controles que estos, el programa aún los está publicando (Chrome y Electron empiezan cuando alguien los pide).
const CASI_NADA: usize = 12;
/// Por debajo de esto un control no se puede pulsar.
const MINIMO: i32 = 2;

fn mide(s: Bordes) -> bool {
    s.2 - s.0 >= MINIMO && s.3 - s.1 >= MINIMO
}

/// Los que caen dentro de la ventana; lo que se fue de la vista al desplazar no se recorre.
fn a_la_vista(raiz: &Elemento) -> Vec<Visto> {
    let marco = raiz.sitio();
    let se_ve = |v: &Visto| match (marco, v.sitio) {
        (Some(m), Some(s)) if mide(s) => dentro(m, s),
        // Un grupo sin medida puede tener dentro controles que sí se ven.
        _ => true,
    };
    let mut v = recorrer(vec![raiz.clone()], TOPE, se_ve);
    v.retain(|v| v.sitio.is_some_and(mide) && se_ve(v));
    v
}

/// La barra de menús está fuera de la ventana: sus nombres y, si hay uno abierto, lo que tiene dentro.
fn menus(programa: &Elemento) -> Vec<Visto> {
    let Some(barra) = programa.uno("AXMenuBar") else { return Vec::new() };
    let mut v = recorrer(vec![barra], 400, |v| match v.papel.as_str() {
        "AXMenuBar" | "AXMenu" => true,
        _ => v.elegido,
    });
    v.retain(|v| v.sitio.is_some_and(mide) && !nombre(v).is_empty());
    v
}

/// Los navegadores y los programas hechos con uno solo publican sus controles si alguien dice que los necesita.
fn pedir_que_publique(programa: &Elemento) {
    programa.poner("AXManualAccessibility", true);
    programa.poner("AXEnhancedUserInterface", true);
}

/// Los controles a la vista de una ventana y los menús de su programa. `despertar`: esperar a que un navegador publique los suyos.
pub fn leer(id: isize, despertar: bool) -> Result<Vec<Control>> {
    let raiz = ventana(id)?;
    let programa = u32::try_from(id).ok().and_then(ventanas::una).map(|v| Elemento::programa(v.proceso));
    let mut todos = a_la_vista(&raiz);
    if despertar && todos.len() < CASI_NADA {
        if let Some(p) = &programa {
            pedir_que_publique(p);
        }
        thread::sleep(Duration::from_millis(900));
        let otra = a_la_vista(&raiz);
        if otra.len() > todos.len() {
            todos = otra;
        }
    }
    todos.extend(programa.as_ref().map(menus).unwrap_or_default());
    let controles = todos.iter().filter_map(|v| {
        let t = tipo(&v.papel, &v.subpapel)?;
        let (x0, y0, x1, y1) = v.sitio?;
        let nombre = nombre(v);
        // Lo escrito en los campos (nunca en los de contraseña) y lo elegido en las listas.
        let con_valor = matches!(t, "Edit" | "ComboBox" | "Slider" | "Spinner") && v.subpapel != "AXSecureTextField";
        let valor = v.valor.as_ref().filter(|_| con_valor).and_then(ax::texto).unwrap_or_default();
        Some(Control { tipo: t.into(), nombre: recortar(&nombre, 120), valor: recortar(&valor, 120), centro: ((x0 + x1) / 2, (y0 + y1) / 2) })
    });
    Ok(controles.collect())
}

/// Encuentra botones por su nombre.
pub struct Botones;

pub struct Boton(Elemento, String);

/// En Mac, el aviso de un documento que nunca se guardó no dice «No guardar» sino «Eliminar». El botón se reconoce, en
/// cualquier idioma, por el nombre interno que le pone el sistema.
const NO_GUARDAR: &str = "DontSaveButton";

impl Botones {
    pub fn nuevo() -> Result<Self> {
        if ax::permitido() { Ok(Botones) } else { Err(anyhow!("falta el permiso de Accesibilidad")) }
    }

    pub fn buscar(&self, id: isize, es: impl Fn(&str) -> bool) -> Option<Boton> {
        let botones: Vec<Visto> = a_la_vista(&ventana(id).ok()?).into_iter().filter(|v| v.papel == "AXButton").collect();
        let vale = |v: &&Visto| es(&nombre(v));
        let v = botones.iter().find(vale).or_else(|| {
            // Solo para quien busca «no guardar».
            let busca_eso = es("Don't Save");
            botones.iter().find(|v| busca_eso && v.el.texto("AXIdentifier").as_deref() == Some(NO_GUARDAR))
        })?;
        Some(Boton(v.el.clone(), nombre(v)))
    }
}

impl Boton {
    pub fn nombre(&self) -> String {
        self.1.clone()
    }

    /// Lo pulsa sin el ratón. `false` si no se deja.
    pub fn pulsar(&self) -> bool {
        self.0.hacer("AXPress")
    }

    pub fn centro(&self) -> Result<(i32, i32)> {
        let (x0, y0, x1, y1) = self.0.sitio().ok_or_else(|| anyhow!("ese botón no está a la vista"))?;
        Ok(((x0 + x1) / 2, (y0 + y1) / 2))
    }
}
