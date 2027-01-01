//! Tus clics sobre la cápsula, también mientras trabaja.
//!
//! Mientras flexDive trabaja, su ventana deja pasar los clics: así las manos pueden hacer clic en lo que
//! haya debajo (la cinta de Paint, por ejemplo) sin chocar con ella. Pero entonces tampoco tú podías pulsar
//! «Detener». El sistema avisa aquí de cada gesto de tu ratón (no de los de las manos): los que caen sobre la cápsula se
//! entregan a la interfaz (y no al programa de abajo); los demás siguen de largo.
//! En Linux basta con saber si tu ratón está encima: entonces la ventana recibe los clics ella misma (`linux/raton.rs`).
#![cfg_attr(target_os = "linux", allow(dead_code))]

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering};

use crate::so::raton as so;

/// Lo que hizo tu ratón sobre la cápsula, en coordenadas lógicas de la ventana.
#[derive(Clone, Copy, Debug)]
pub enum Raton {
    Mover(f32, f32),
    Pulsar(f32, f32),
    Soltar(f32, f32),
    Salir,
}

/// Solo cuando la ventana deja pasar los clics.
static ACTIVO: AtomicBool = AtomicBool::new(false);
static VENTANA: AtomicIsize = AtomicIsize::new(0);
/// Escala (×1000) y rectángulo de la cápsula dentro de la ventana, en unidades lógicas (×10).
static ESCALA: AtomicI32 = AtomicI32::new(1000);
static CAPSULA: [AtomicI32; 4] = [AtomicI32::new(0), AtomicI32::new(0), AtomicI32::new(0), AtomicI32::new(0)];
static DENTRO: AtomicBool = AtomicBool::new(false);
static PULSADO: AtomicBool = AtomicBool::new(false);
static AVISAR: OnceLock<Box<dyn Fn(Raton) + Send + Sync>> = OnceLock::new();
/// Un gesto del ratón en cualquier parte de la pantalla.
#[derive(Clone, Copy, Debug)]
pub enum Gesto {
    Mover,
    Pulsar,
    Soltar,
}

/// Empieza a vigilar el ratón.
pub fn vigilar(avisar: impl Fn(Raton) + Send + Sync + 'static) {
    if AVISAR.set(Box::new(avisar)).is_err() {
        return;
    }
    so::vigilar();
}

/// Dónde está la cápsula y si la ventana deja pasar los clics (lo llama la app al cambiar de modo o tamaño).
pub fn poner(ventana: Option<isize>, activo: bool, escala: f32, capsula: (f32, f32, f32, f32)) {
    VENTANA.store(ventana.unwrap_or(0), Ordering::SeqCst);
    ESCALA.store((escala * 1000.0) as i32, Ordering::SeqCst);
    let (x0, y0, x1, y1) = capsula;
    for (c, v) in CAPSULA.iter().zip([x0, y0, x1, y1]) {
        c.store((v * 10.0) as i32, Ordering::SeqCst);
    }
    let antes = ACTIVO.swap(activo, Ordering::SeqCst);
    if antes && !activo {
        PULSADO.store(false, Ordering::SeqCst);
        if DENTRO.swap(false, Ordering::SeqCst) {
            avisar(Raton::Salir);
        }
    }
    #[cfg(target_os = "linux")]
    so::cambio();
}

fn avisar(r: Raton) {
    if let Some(f) = AVISAR.get() {
        f(r);
    }
}

/// ¿Hay que mirar los gestos ahora?
pub fn activo() -> bool {
    ACTIVO.load(Ordering::SeqCst)
}

/// Un punto de la pantalla (en píxeles reales) en coordenadas lógicas de la ventana.
fn en_la_ventana(x: i32, y: i32) -> Option<(f32, f32)> {
    let ventana = VENTANA.load(Ordering::SeqCst);
    if ventana == 0 {
        return None;
    }
    let (izquierda, arriba) = so::esquina(ventana)?;
    let escala = ESCALA.load(Ordering::SeqCst) as f32 / 1000.0;
    Some(((x - izquierda) as f32 / escala, (y - arriba) as f32 / escala))
}

/// Lo mismo, solo si cae dentro de la cápsula.
fn sobre_la_capsula(x: i32, y: i32) -> Option<(f32, f32)> {
    let (lx, ly) = en_la_ventana(x, y)?;
    let c: Vec<f32> = CAPSULA.iter().map(|v| v.load(Ordering::SeqCst) as f32 / 10.0).collect();
    (lx >= c[0] && lx <= c[2] && ly >= c[1] && ly <= c[3]).then_some((lx, ly))
}

/// Cuántos píxeles hay en cada punto de la pantalla.
#[cfg(target_os = "macos")]
pub fn escala() -> f32 {
    ESCALA.load(Ordering::SeqCst) as f32 / 1000.0
}

/// ¿Ese punto de la pantalla cae sobre la cápsula?
#[cfg(target_os = "linux")]
pub fn encima(x: i32, y: i32) -> bool {
    sobre_la_capsula(x, y).is_some()
}

/// Dónde está la cápsula en la pantalla, si ahora hay que mirar los gestos.
#[cfg(target_os = "linux")]
pub fn zona() -> Option<(i32, i32, i32, i32)> {
    if !activo() {
        return None;
    }
    let (izquierda, arriba) = so::esquina(ventana())?;
    let escala = ESCALA.load(Ordering::SeqCst) as f32 / 1000.0;
    let [x0, y0, x1, y1] = std::array::from_fn(|i| (CAPSULA[i].load(Ordering::SeqCst) as f32 / 10.0 * escala) as i32);
    Some((izquierda + x0, arriba + y0, izquierda + x1, arriba + y1))
}

#[cfg(target_os = "linux")]
pub fn ventana() -> isize {
    VENTANA.load(Ordering::SeqCst)
}

/// Un gesto tuyo en un punto de la pantalla. `true`: era para la cápsula, y el programa de abajo no debe recibirlo.
pub fn recibir(gesto: Gesto, x: i32, y: i32) -> bool {
    let punto = sobre_la_capsula(x, y);
    match (gesto, punto) {
        // Arrastrándola, el ratón puede adelantarse un instante a la cápsula: el gesto sigue siendo suyo.
        (Gesto::Mover, None) if PULSADO.load(Ordering::SeqCst) => {
            if let Some((x, y)) = en_la_ventana(x, y) {
                avisar(Raton::Mover(x, y));
            }
            false
        }
        (Gesto::Mover, Some((x, y))) => {
            DENTRO.store(true, Ordering::SeqCst);
            avisar(Raton::Mover(x, y));
            false
        }
        (Gesto::Mover, None) => {
            if DENTRO.swap(false, Ordering::SeqCst) {
                avisar(Raton::Salir);
            }
            false
        }
        (Gesto::Pulsar, Some((x, y))) => {
            PULSADO.store(true, Ordering::SeqCst);
            avisar(Raton::Pulsar(x, y));
            true
        }
        (Gesto::Pulsar, None) => false,
        (Gesto::Soltar, _) => {
            let era = PULSADO.swap(false, Ordering::SeqCst);
            if era {
                let (x, y) = punto.unwrap_or((-1.0, -1.0));
                avisar(Raton::Soltar(x, y));
                if punto.is_none() && DENTRO.swap(false, Ordering::SeqCst) {
                    avisar(Raton::Salir);
                }
            }
            era
        }
    }
}
