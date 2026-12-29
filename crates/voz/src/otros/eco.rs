//! Micrófono con cancelación de eco y de ruido, igual que en Windows: del micrófono se resta lo que suena por la salida
//! (la voz de flexDive, la música). Lo hace `sonora`, el cancelador de WebRTC (AEC3), que calcula solo la demora entre
//! el altavoz y el micrófono.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use sonora::config::{EchoCanceller, NoiseSuppression, NoiseSuppressionLevel};
use sonora::{AudioProcessing, Config, StreamConfig};

use super::sonido::{self, Captura};
use crate::microfono::FalloEco;
use crate::oido::FalloOido;
use crate::vad::{HZ, TRAMO};

/// `sonora` trabaja de 10 en 10 ms.
const PASO: usize = HZ / 100;
/// Sin una sola muestra durante este tiempo, el micrófono se quedó colgado y se vuelve a abrir.
const SIN_SONIDO: Duration = Duration::from_secs(5);
/// Cada cuánto se mira si flexDive suena ahora por otra salida (enchufaste unos auriculares, la tele…).
const REVISAR_SALIDA: Duration = Duration::from_secs(2);

/// Quita del micrófono lo que suena.
struct Limpiador {
    apm: AudioProcessing,
    suena: Vec<f32>,
    oye: Vec<f32>,
}

impl Limpiador {
    fn nuevo() -> Limpiador {
        let config = Config {
            echo_canceller: Some(EchoCanceller::default()),
            noise_suppression: Some(NoiseSuppression { level: NoiseSuppressionLevel::Moderate, ..Default::default() }),
            // Sin ganancia automática: sube y baja tu voz.
            ..Default::default()
        };
        let un_canal = StreamConfig::new(HZ as u32, 1);
        let apm = AudioProcessing::builder().config(config).capture_config(un_canal).render_config(un_canal).build();
        Limpiador { apm, suena: Vec::new(), oye: Vec::new() }
    }

    /// Lo que está sonando por el altavoz. Va antes que lo que oyó el micrófono en ese momento.
    fn suena(&mut self, muestras: &[f32]) -> Result<(), String> {
        self.suena.extend_from_slice(muestras);
        let mut nada = [0f32; PASO];
        let enteros = self.suena.len() / PASO * PASO;
        for p in self.suena[..enteros].chunks_exact(PASO) {
            self.apm.process_render_f32(&[p], &mut [&mut nada]).map_err(|e| format!("{e:?}"))?;
        }
        self.suena.drain(..enteros);
        Ok(())
    }

    /// Lo que oyó el micrófono; añade a `limpio` lo que queda sin el eco.
    fn oye(&mut self, muestras: &[f32], limpio: &mut Vec<f32>) -> Result<(), String> {
        self.oye.extend_from_slice(muestras);
        let mut sale = [0f32; PASO];
        let enteros = self.oye.len() / PASO * PASO;
        for p in self.oye[..enteros].chunks_exact(PASO) {
            self.apm.process_capture_f32(&[p], &mut [&mut sale]).map_err(|e| format!("{e:?}"))?;
            limpio.extend_from_slice(&sale);
        }
        self.oye.drain(..enteros);
        Ok(())
    }
}

/// Lo que suena por la salida que usa flexDive, siguiéndola si cambia.
struct Referencia {
    elegida: String,
    captura: Option<Captura>,
    de: Option<String>,
    revisada: Instant,
    /// Ya llegó algo distinto de silencio. Sin el permiso de grabar el sonido del sistema, macOS no avisa: solo da silencio, y
    /// flexDive se contestaría a sí misma.
    fiable: bool,
}

impl Referencia {
    fn abrir(elegida: &str) -> Referencia {
        let elegida = elegida.trim().to_string();
        Referencia { captura: Captura::de_la_salida(&elegida, HZ as u32), de: en_uso(&elegida), elegida, revisada: Instant::now(), fiable: !cfg!(target_os = "macos") }
    }

    /// Da a `f` lo que haya sonado. Falso mientras no se pueda saber.
    fn leer(&mut self, v: &mut [f32], mut f: impl FnMut(&[f32]) -> Result<(), String>) -> Result<bool, String> {
        if self.revisada.elapsed() > REVISAR_SALIDA {
            let ahora = en_uso(&self.elegida);
            if ahora != self.de || self.captura.is_none() {
                *self = Referencia { fiable: self.fiable, ..Referencia::abrir(&self.elegida) };
            }
            self.revisada = Instant::now();
        }
        while let Some(c) = &mut self.captura {
            match c.leer(v, 0) {
                Some(0) => return Ok(self.fiable),
                Some(n) => {
                    self.fiable |= v[..n].iter().any(|x| *x != 0.0);
                    f(&v[..n])?;
                }
                None => self.captura = None,
            }
        }
        Ok(false)
    }
}

/// Por dónde suena ahora: la elegida, si está conectada, o la del sistema.
fn en_uso(elegida: &str) -> Option<String> {
    let salidas = sonido::salidas();
    salidas.iter().find(|s| s.0 == elegida).or_else(|| salidas.iter().find(|s| s.1)).map(|s| s.0.clone())
}

/// Graba con cancelación de eco hasta que `activo` sea falso. `con_eco` es verdadero solo mientras se puede restar: si no,
/// flexDive no se escucha mientras habla.
/// `salida`: por dónde habla flexDive (vacía = la del sistema).
pub fn grabar(
    activo: &Arc<AtomicBool>,
    con_eco: &AtomicBool,
    salida: &str,
    pendiente: &mut Vec<f32>,
    al_tramo: &mut impl FnMut(&[f32]),
) -> Result<(), FalloEco> {
    let mut referencia = Referencia::abrir(salida);
    if referencia.captura.is_none() {
        return Err(FalloEco::NoArranca("este sistema no deja escuchar lo que suena por el altavoz".into()));
    }
    let mut micro = Captura::abrir(HZ as u32).ok_or(FalloEco::Marcha(FalloOido::Microfono))?;
    let r = sesion(activo, con_eco, &mut referencia, &mut micro, pendiente, al_tramo);
    con_eco.store(false, Ordering::SeqCst);
    r.map_err(|m| FalloEco::Marcha(FalloOido::Otro(m)))
}

fn sesion(
    activo: &AtomicBool,
    con_eco: &AtomicBool,
    referencia: &mut Referencia,
    micro: &mut Captura,
    pendiente: &mut Vec<f32>,
    al_tramo: &mut impl FnMut(&[f32]),
) -> Result<(), String> {
    let mut limpiador = Limpiador::nuevo();
    let mut trozo = [0f32; TRAMO * 4];
    let mut ultimo = Instant::now();
    while activo.load(Ordering::SeqCst) {
        let n = micro.leer(&mut trozo, 50).ok_or("el micrófono se cortó")?;
        let mut otro = [0f32; TRAMO * 4];
        con_eco.store(referencia.leer(&mut otro, |t| limpiador.suena(t))?, Ordering::SeqCst);
        if n == 0 {
            if ultimo.elapsed() > SIN_SONIDO {
                return Err("dejó de llegar sonido del micrófono".into());
            }
            continue;
        }
        ultimo = Instant::now();
        limpiador.oye(&trozo[..n], pendiente)?;
        while pendiente.len() >= TRAMO {
            al_tramo(&pendiente[..TRAMO]);
            pendiente.drain(..TRAMO);
        }
    }
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Ruido con el ritmo de una voz: sílabas y pausas.
    fn voz(semilla: u32, segundos: usize) -> Vec<f32> {
        let (mut s, mut antes) = (semilla, 0f32);
        (0..HZ * segundos)
            .map(|i| {
                s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                antes = antes * 0.8 + ((s >> 16) as f32 / 32_768.0 - 1.0) * 0.2;
                let t = i as f32 / HZ as f32;
                let silaba = (t * (4.0 + (semilla % 3) as f32) * std::f32::consts::PI).sin().powi(2);
                antes * silaba * if (t * 0.7 + semilla as f32).fract() < 0.8 { 1.0 } else { 0.0 }
            })
            .collect()
    }

    fn db(v: &[f32]) -> f32 {
        10.0 * (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32 + 1e-12).log10()
    }

    /// Pasa la escena por el limpiador como llega en la realidad: de 20 en 20 ms, el altavoz y luego el micrófono.
    fn limpiar(altavoz: &[f32], micro: &[f32]) -> Vec<f32> {
        let (mut l, mut v) = (Limpiador::nuevo(), Vec::new());
        for (a, m) in altavoz.chunks(TRAMO).zip(micro.chunks(TRAMO)) {
            l.suena(a).unwrap();
            l.oye(m, &mut v).unwrap();
        }
        v
    }

    #[test]
    fn quita_su_voz_y_deja_la_tuya() {
        let altavoz = voz(7, 12);
        // Se mide desde el segundo 5: con mucha demora y los dos hablando a la vez desde el principio, el cancelador tarda
        // unos 7 s en separar bien las voces.
        for demora_ms in [30, 250] {
            let d = HZ * demora_ms / 1000;
            let eco: Vec<f32> = (0..altavoz.len()).map(|i| if i < d { 0.0 } else { altavoz[i - d] * 0.4 }).collect();
            let solo_eco = limpiar(&altavoz, &eco);
            let fin = HZ * 5..HZ * 12;
            let quita = db(&eco[fin.clone()]) - db(&solo_eco[fin.clone()]);
            assert!(quita > 25.0, "{demora_ms} ms: solo quita {quita:.1} dB");

            let tuya = voz(1_234, 12);
            let juntas: Vec<f32> = eco.iter().zip(&tuya).map(|(e, t)| e + t).collect();
            let v = limpiar(&altavoz, &juntas);
            let queda = db(&v[fin.clone()]) - db(&tuya[fin]);
            println!("{demora_ms} ms: quita {quita:.1} dB del eco; tu voz cambia {queda:.1} dB");
            assert!(queda > -10.0, "{demora_ms} ms: tu voz baja {queda:.1} dB");
        }
    }

    #[test]
    fn sin_nada_sonando_tu_voz_pasa_entera() {
        let tuya = voz(99, 4);
        let v = limpiar(&vec![0.0; tuya.len()], &tuya);
        let cambia = db(&v[HZ * 2..]) - db(&tuya[HZ * 2..]);
        assert!(cambia.abs() < 6.0, "{cambia:.1} dB");
    }

    /// La sala de prueba está en `linux/guiones/sala.py`.
    #[test]
    #[ignore = "necesita una sala de sonido de prueba"]
    fn sigue_a_la_salida_si_cambia() {
        assert_eq!(en_uso("").as_deref(), Some("Sala"), "la salida del sistema no es la sala de prueba");
        assert_eq!(en_uso("Otra").as_deref(), Some("Otra"));
        assert_eq!(en_uso("Desconectada").as_deref(), Some("Sala"));
        let oye = |r: &mut Referencia| {
            let mut p = sonido::Parlante::abrir("Otra", HZ as u32).expect("altavoz");
            p.tocar(&vec![12_000; HZ * 4]);
            let (fin, mut pico) = (Instant::now() + Duration::from_millis(3_500), 0f32);
            while Instant::now() < fin && pico < 0.1 {
                r.leer(&mut [0f32; 1024], |t| {
                    pico = t.iter().fold(pico, |a, x| a.max(x.abs()));
                    Ok(())
                })
                .unwrap();
                std::thread::sleep(Duration::from_millis(10));
            }
            pico > 0.1
        };
        assert!(oye(&mut Referencia::abrir("Otra")));
        // Estaba en otra salida, que ya no se usa: lo nota y pasa a la buena.
        let vieja = || Instant::now().checked_sub(REVISAR_SALIDA * 2).unwrap();
        for captura in [Captura::de_la_salida("Sala", HZ as u32), None] {
            assert!(oye(&mut Referencia { elegida: "Otra".into(), captura, de: Some("Sala".into()), revisada: vieja(), fiable: true }));
        }
    }
}
