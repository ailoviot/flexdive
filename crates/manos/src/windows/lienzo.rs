//! El lienzo de Paint: lleva allí una escena por partes, sin mover el ratón ni depender del idioma de Paint.
//!
//! Cada parte se pinta en memoria (`tinta`) y se pega con su transparencia: cada pegado fija el anterior. Lo que la
//! persona tuviera copiado vuelve a su sitio al terminar.

use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use nucleo::dibujo::{ALTO, ANCHO, Trazo};
use plataforma::portapapeles::Prestado;

use crate::dominio::Tecla;
use crate::sistema;
use crate::tinta::Capa;

pub struct Lienzo {
    ventana: isize,
    prestado: Prestado,
    /// Todo lo de esta orden: cada parte se pega con las anteriores, y perder una no deja huecos.
    capa: Capa,
    escala: f32,
    pegados: usize,
}

impl Lienzo {
    /// Paint delante y listo para recibir (lo abre si hace falta).
    pub fn abrir() -> Result<Self> {
        if sistema::abrir_programa("Paint")?.is_none() {
            bail!("no encuentro Paint en este PC");
        }
        let limite = Instant::now() + Duration::from_secs(10);
        // Paint escribe las medidas del lienzo en su barra de estado cuando ya está listo.
        let mut lista = None;
        let (ventana, medidas) = loop {
            if sistema::frenado() {
                bail!("me frenaste");
            }
            if let Some(v) = sistema::ventana_de("Paint") {
                let vista = *lista.get_or_insert_with(Instant::now);
                match medidas(v.id).last() {
                    Some(m) => break (v.id, *m),
                    // Sin barra de estado (se puede ocultar): lo normal en un lienzo nuevo.
                    None if vista.elapsed() > Duration::from_millis(2_500) => break (v.id, (1100, 600)),
                    None => {}
                }
            }
            if Instant::now() > limite {
                bail!("Paint no terminó de abrirse");
            }
            thread::sleep(Duration::from_millis(80));
        };
        delante(ventana)?;
        // Que quepa en lo que se ve del lienzo.
        let (vw, vh) = sistema::tamano_de(ventana).unwrap_or((1600, 900));
        let escala = (medidas.0 as f32).min(vw as f32 * 0.835) / ANCHO;
        let escala = escala.min((medidas.1 as f32).min(vh as f32 * 0.7) / ALTO).max(0.1);
        let capa = Capa::nueva((ANCHO * escala) as usize, (ALTO * escala) as usize);
        Ok(Lienzo { ventana, prestado: Prestado::tomar()?, capa, escala, pegados: 0 })
    }

    /// Pinta una parte de la escena sobre lo que haya.
    pub fn poner(&mut self, trazos: &[Trazo]) -> Result<()> {
        self.capa.pintar(trazos, self.escala);
        // Un alto distinto cada vez: así se ve en la barra de estado que entró este y no el anterior.
        let alto = self.capa.alto - self.pegados % 2;
        self.pegar(self.capa.ancho, alto)
    }

    /// Fija lo último y deja a la persona su portapapeles.
    pub fn terminar(mut self) -> Result<()> {
        sistema::anotar("DIBUJO", &format!("{}×{} en {} partes", self.capa.ancho, self.capa.alto, self.pegados));
        // Un punto transparente fija lo anterior, y Esc suelta solo ese punto.
        self.capa = Capa::nueva(1, 1);
        self.pegar(1, 1)?;
        sistema::pulsar(&[Tecla::Esc], 1)
    }

    /// Pega lo dibujado hasta ahora y espera a verlo dentro: cambiar el portapapeles mientras Paint aún lo lee hace que
    /// no entre y salga un aviso.
    fn pegar(&mut self, ancho: usize, alto: usize) -> Result<()> {
        let px = &self.capa.px[..ancho * alto];
        let png = crate::tinta::png(ancho, alto, px)?;
        for _ in 0..4 {
            self.prestado.poner_imagen(ancho, alto, px, png.clone())?;
            delante(self.ventana)?;
            sistema::pulsar(&[Tecla::Ctrl, Tecla::Caracter('v')], 1)?;
            let desde = Instant::now();
            while desde.elapsed() < Duration::from_millis(1_200) {
                thread::sleep(Duration::from_millis(40));
                let m = medidas(self.ventana);
                // Sin barra de estado no se puede comprobar: se le da tiempo y se da por bueno.
                if m.contains(&(ancho as u32, alto as u32)) || (m.is_empty() && desde.elapsed() > Duration::from_millis(400)) {
                    self.pegados += 1;
                    return Ok(());
                }
            }
            // No entró: Esc cierra el aviso de Paint. Si soltara la parte anterior no importa, porque la siguiente la lleva.
            sistema::anotar("DIBUJO", "Paint no recibió esta parte: la repito");
            sistema::pulsar(&[Tecla::Esc], 1)?;
        }
        bail!("Paint no recibió el dibujo")
    }
}

/// Paint delante: si la persona pasó a otra ventana mientras se dibujaba, se vuelve a la suya.
fn delante(ventana: isize) -> Result<()> {
    if sistema::ventana_activa().is_some_and(|v| v.id == ventana) {
        return Ok(());
    }
    sistema::enfocar(ventana).map(|_| ())
}

/// Las medidas que salen en la ventana («1599 × 2143píxeles»): la última es la del lienzo; antes, la de la selección.
fn medidas(ventana: isize) -> Vec<(u32, u32)> {
    crate::so::controles::nombres(ventana).unwrap_or_default().iter().filter_map(|n| medida(n)).collect()
}

fn medida(texto: &str) -> Option<(u32, u32)> {
    let (a, b) = texto.split_once(['×', 'x', '✕'])?;
    // Nada de texto delante: «Zoom 100 x 2» no es una medida.
    let solo: String = b.trim_start().chars().take_while(char::is_ascii_digit).collect();
    Some((a.trim().parse().ok()?, solo.parse().ok()?)).filter(|(a, b)| *a > 0 && *b > 0)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn las_medidas_de_la_barra_de_estado() {
        assert_eq!(medida("1599 × 2143píxeles"), Some((1599, 2143)));
        assert_eq!(medida("1152 x 648px"), Some((1152, 648)));
        assert_eq!(medida("Texto"), None);
        assert_eq!(medida("0 × 0"), None);
    }
}
