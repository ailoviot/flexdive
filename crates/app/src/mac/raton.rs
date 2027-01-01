//! Tu ratón sobre la cápsula, mientras su ventana deja pasar los clics.

use std::thread;

use plataforma::mac::{grifo, ventanas};

use crate::raton::{self, Gesto};

pub fn vigilar() {
    // Solo para pruebas automáticas: el ratón simulado cuenta como el tuyo.
    let simulado = std::env::var_os("FLEXDIVE_RATON_PRUEBA").is_some();
    thread::spawn(move || {
        let r = grifo::vigilar(true, move |g| {
            if !raton::activo() || !(g.suyo || simulado) {
                return false;
            }
            let gesto = match g.que {
                grifo::Que::Mover => Gesto::Mover,
                grifo::Que::Pulsar => Gesto::Pulsar,
                grifo::Que::Soltar => Gesto::Soltar,
                grifo::Que::Tecla(_) => return false,
            };
            let e = f64::from(raton::escala());
            raton::recibir(gesto, (g.x * e) as i32, (g.y * e) as i32)
        });
        if let Err(e) = r {
            manos::sistema::anotar("ERROR", &format!("no pude vigilar el ratón: {e:#}"));
        }
    });
}

/// La esquina de arriba a la izquierda de una ventana, en píxeles.
pub fn esquina(ventana: isize) -> Option<(i32, i32)> {
    let (x, y, ..) = ventanas::una(u32::try_from(ventana).ok()?)?.marco;
    let en_pixeles = |v: i32| (v as f32 * raton::escala()) as i32;
    Some((en_pixeles(x), en_pixeles(y)))
}

/// Dónde está el ratón, en píxeles.
pub fn puntero() -> Option<(i32, i32)> {
    let (x, y) = ventanas::puntero()?;
    let en_pixeles = |v: i32| (v as f32 * raton::escala()) as i32;
    Some((en_pixeles(x), en_pixeles(y)))
}
