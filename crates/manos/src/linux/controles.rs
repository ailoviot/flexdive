//! Los botones, textos y menús de otras ventanas.

use std::thread;
use std::time::Duration;

use anyhow::{Result, anyhow};

use super::accesible::{Arbol, Nodo, Visto, estado, papel, sin_repetir, tipo};
use crate::dominio::recortar;
use crate::sistema::Control;

const TOPE: usize = 6_000;

fn a_la_vista(arbol: &Arbol, raiz: &Visto) -> Vec<Visto> {
    let v = arbol.recorrer(raiz, TOPE, |v| v.esta(estado::A_LA_VISTA));
    sin_repetir(v).into_iter().filter(|v| v.esta(estado::A_LA_VISTA)).collect()
}

/// Con menos controles que estos, el programa aún los está publicando (Chrome y Electron empiezan cuando alguien los pide).
const CASI_NADA: usize = 4;

/// Los controles a la vista de una ventana. `despertar`: esperar a que un navegador publique los suyos.
pub fn leer(ventana: isize, despertar: bool) -> Result<Vec<Control>> {
    let arbol = Arbol::nuevo()?;
    let buscar = || -> Result<(Visto, Vec<Visto>)> {
        let raiz = arbol.ventana(ventana)?;
        let v = a_la_vista(&arbol, &raiz);
        Ok((raiz, v))
    };
    let mut leido = buscar();
    if despertar && leido.as_ref().map_or(0, |(_, v)| v.len()) < CASI_NADA {
        thread::sleep(Duration::from_millis(900));
        leido = buscar().or(leido);
    }
    let (raiz, todos) = leido?;
    let utiles: Vec<(&Visto, &str)> = todos.iter().filter_map(|v| Some((v, tipo(v)?))).collect();
    let nombres = arbol.nombres(utiles.iter().map(|(v, _)| *v));
    let sitios = arbol.sitios(&raiz, ventana, utiles.iter().map(|(v, _)| *v));
    // Lo escrito en los campos (nunca en los de contraseña) y las etiquetas que solo tienen texto.
    let con_texto = |i: usize| {
        let (v, t) = utiles[i];
        v.papel != papel::CLAVE && (matches!(t, "Edit" | "ComboBox" | "Document" | "Spinner") || t == "Text" && nombres[i].is_empty())
    };
    let cuales: Vec<usize> = (0..utiles.len()).filter(|i| con_texto(*i)).collect();
    let mut textos = vec![String::new(); utiles.len()];
    for (i, t) in cuales.iter().zip(arbol.textos(cuales.iter().map(|i| &utiles[*i].0.nodo), 400)) {
        // El carácter que AT-SPI pone donde hay otro control metido en el texto.
        textos[*i] = t.unwrap_or_default().replace('\u{fffc}', " ");
    }
    let controles = utiles.iter().zip(nombres).zip(textos).zip(sitios).filter_map(|((((_, t), nombre), texto), sitio)| {
        let (x0, y0, x1, y1) = sitio?;
        let (nombre, valor) = if *t == "Text" && nombre.is_empty() { (texto, String::new()) } else { (nombre, texto) };
        Some(Control { tipo: (*t).into(), nombre: recortar(&nombre, 120), valor: recortar(&valor, 120), centro: ((x0 + x1) / 2, (y0 + y1) / 2) })
    });
    Ok(controles.collect())
}

/// Encuentra botones por su nombre.
pub struct Botones(Arbol);

pub struct Boton {
    arbol: Arbol,
    raiz: Visto,
    ventana: isize,
    el: Visto,
}

impl Botones {
    pub fn nuevo() -> Result<Self> {
        Arbol::nuevo().map(Botones)
    }

    pub fn buscar(&self, ventana: isize, es: impl Fn(&str) -> bool) -> Option<Boton> {
        let raiz = self.0.ventana(ventana).ok()?;
        let botones: Vec<Visto> = a_la_vista(&self.0, &raiz).into_iter().filter(|v| papel::BOTON.contains(&v.papel)).collect();
        // GTK marca la tecla rápida con «_» y Qt con «&».
        let i = self.0.nombres(botones.iter()).iter().position(|n| es(&n.replace('_', "")))?;
        Some(Boton { arbol: self.0.clone(), raiz, ventana, el: botones[i].clone() })
    }
}

impl Boton {
    pub fn nombre(&self) -> String {
        self.arbol.nombre(&self.el.nodo).unwrap_or_default()
    }

    /// Lo pulsa sin el ratón. `false` si no se deja.
    pub fn pulsar(&self) -> bool {
        pulsar(&self.arbol, &self.el.nodo)
    }

    pub fn centro(&self) -> Result<(i32, i32)> {
        let s = self.arbol.sitios(&self.raiz, self.ventana, std::iter::once(&self.el));
        let (x0, y0, x1, y1) = s.first().copied().flatten().ok_or_else(|| anyhow!("ese botón no está a la vista"))?;
        Ok(((x0 + x1) / 2, (y0 + y1) / 2))
    }
}

pub(super) fn pulsar(arbol: &Arbol, n: &Nodo) -> bool {
    arbol.accionar(n, &["click", "press", "activate", "dodefault", "switch", "jump"])
}
