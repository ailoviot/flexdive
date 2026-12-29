use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::sonido::Captura;
use crate::oido::FalloOido;
use crate::vad::{HZ, TRAMO};

/// Sin una sola muestra durante este tiempo, el micrófono se quedó colgado y se vuelve a abrir.
const SIN_SONIDO: Duration = Duration::from_secs(5);

pub fn sesion(activo: &Arc<AtomicBool>, pendiente: &mut Vec<f32>, al_tramo: &mut impl FnMut(&[f32])) -> Result<(), FalloOido> {
    let mut captura = Captura::abrir(HZ as u32).ok_or(FalloOido::Microfono)?;
    let mut trozo = [0f32; TRAMO * 4];
    let mut ultimo = Instant::now();
    while activo.load(Ordering::SeqCst) {
        // La espera corta deja cerrar al instante.
        let n = captura.leer(&mut trozo, 50).ok_or_else(|| FalloOido::Otro("el micrófono se cortó".into()))?;
        if n == 0 {
            if ultimo.elapsed() > SIN_SONIDO {
                return Err(FalloOido::Otro("el micrófono no manda sonido".into()));
            }
            continue;
        }
        ultimo = Instant::now();
        pendiente.extend_from_slice(&trozo[..n]);
        while pendiente.len() >= TRAMO {
            al_tramo(&pendiente[..TRAMO]);
            pendiente.drain(..TRAMO);
        }
    }
    Ok(())
}
