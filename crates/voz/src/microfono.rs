//! El micrófono por defecto, en tramos de 20 ms a 16 kHz mono.
//! Primero con cancelación de eco y de ruido ; si no arranca, el micrófono tal cual. Si cambias de micrófono o lo desconectas, se vuelve a abrir solo.
//! Para pruebas: `FLEXDIVE_OIDO_PRUEBA` = archivos WAV (16 kHz mono, 16 bits) separados por `;` que se
//! «dicen» en tiempo real, como si sonaran en la sala, con pausas entre uno y otro (`pausa:<s>`, o
//! `cuando:<archivo>`: en silencio hasta que ese archivo exista).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use crate::oido::FalloOido;
use crate::so::{self, eco};
use crate::vad::{HZ, TRAMO};

/// Veces seguidas (en menos de un minuto cada una) que se vuelve a abrir el micrófono cuando se corta.
const CORTES_SEGUIDOS: u32 = 3;

/// Por qué no se usó la cancelación de eco.
pub enum FalloEco {
    /// No se pudo preparar (se usa el micrófono normal).
    NoArranca(String),
    /// Se cortó mientras escuchaba.
    Marcha(FalloOido),
}

/// Lee un WAV de 16 bits (mono o estéreo, a cualquier frecuencia) y lo deja en 16 kHz mono.
pub fn leer_wav(ruta: &std::path::Path) -> Option<Vec<f32>> {
    let b = std::fs::read(ruta).ok()?;
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return None;
    }
    let (mut canales, mut hz, mut bits) = (1usize, HZ as u32, 16u16);
    let mut i = 12;
    while i + 8 <= b.len() {
        let id = &b[i..i + 4];
        let n = u32::from_le_bytes([b[i + 4], b[i + 5], b[i + 6], b[i + 7]]) as usize;
        let cuerpo = &b[i + 8..(i + 8 + n).min(b.len())];
        if id == b"fmt " && cuerpo.len() >= 16 {
            canales = usize::from(u16::from_le_bytes([cuerpo[2], cuerpo[3]])).max(1);
            hz = u32::from_le_bytes([cuerpo[4], cuerpo[5], cuerpo[6], cuerpo[7]]);
            bits = u16::from_le_bytes([cuerpo[14], cuerpo[15]]);
        } else if id == b"data" {
            if bits != 16 {
                return None;
            }
            let mono: Vec<f32> = cuerpo
                .chunks_exact(2 * canales)
                .map(|c| c.chunks_exact(2).map(|m| f32::from(i16::from_le_bytes([m[0], m[1]]))).sum::<f32>() / (32_768.0 * canales as f32))
                .collect();
            let mut salida = Vec::new();
            Conversor::nuevo(hz).convertir(&mono, &mut salida);
            return Some(salida);
        }
        i += 8 + n + (n & 1);
    }
    None
}

/// La fuente de prueba: cada WAV de la lista se «dice» en tiempo real, con 2 s de silencio antes y después
/// (con un leve ruido de sala). `pausa:N` agrega N segundos de silencio; `+archivo.wav` va sin los 2 s de después
/// (para una frase con una pausa en medio: `+a.wav;pausa:0.9;b.wav`). Luego, silencio hasta cerrar.
/// Con `FLEXDIVE_OIDO_MARCAS`, dice por la salida de errores en qué segundo termina cada voz (para medir).
fn grabar_prueba(activo: &Arc<AtomicBool>, lista: &str, al_tramo: &mut impl FnMut(&[f32])) -> Result<(), FalloOido> {
    static YA_SONO: AtomicBool = AtomicBool::new(false);
    let mut audio: Vec<f32> = Vec::new();
    let silencio = |s: f32| vec![0.0f32; (s * HZ as f32) as usize];
    audio.extend(silencio(1.5));
    // Si el oído se vuelve a abrir, la lista no se repite: solo llega silencio.
    let lista = if YA_SONO.swap(true, Ordering::SeqCst) { "" } else { lista };
    let mut marcas: Vec<(usize, String)> = Vec::new();
    let mut citas: std::collections::VecDeque<(usize, &str)> = Default::default();
    for parte in lista.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        if let Some(s) = parte.strip_prefix("pausa:") {
            audio.extend(silencio(s.parse().unwrap_or(1.0)));
            continue;
        }
        if let Some(r) = parte.strip_prefix("cuando:") {
            citas.push_back((audio.len() / TRAMO, r));
            continue;
        }
        let (pegada, ruta) = match parte.strip_prefix('+') {
            Some(r) => (true, r),
            None => (false, parte),
        };
        let Some(wav) = leer_wav(std::path::Path::new(ruta)) else {
            return Err(FalloOido::Otro(format!("no pude leer {ruta}")));
        };
        // Dónde termina la voz (sin el silencio que traiga el archivo al final).
        let ultima = wav.iter().rposition(|m| m.abs() > 0.01).map_or(0, |i| i + 1);
        marcas.push((audio.len() + ultima, ruta.rsplit(['/', '\\']).next().unwrap_or(ruta).to_string()));
        audio.extend(wav);
        if !pegada {
            audio.extend(silencio(2.0));
        }
    }
    let con_marcas = std::env::var_os("FLEXDIVE_OIDO_MARCAS").is_some();
    let mut semilla = 12_345u32;
    let mut ruido = move || {
        semilla = semilla.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        ((semilla >> 16) as f32 / 32_768.0 - 1.0) * 0.000_5
    };
    let inicio = std::time::Instant::now();
    let mut enviados = 0usize;
    // Tramos de silencio que se añadieron esperando una cita.
    let mut esperados = 0usize;
    let mut tramo = vec![0.0f32; TRAMO];
    while activo.load(Ordering::SeqCst) {
        // Al ritmo real: un tramo cada 20 ms.
        let debidos = (inicio.elapsed().as_millis() / 20) as usize;
        while enviados + esperados < debidos {
            if let Some(&(_, ruta)) = citas.front().filter(|c| c.0 <= enviados) {
                if std::path::Path::new(ruta).exists() {
                    citas.pop_front();
                } else {
                    tramo.iter_mut().for_each(|m| *m = ruido());
                    al_tramo(&tramo);
                    esperados += 1;
                    continue;
                }
            }
            if con_marcas {
                for (fin, nombre) in &marcas {
                    if *fin / TRAMO == enviados {
                        let reloj = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map_or(0.0, |d| d.as_secs_f64() % 1000.0);
                        eprintln!("{reloj:>7.2}  [prueba] termina la voz de {nombre}");
                    }
                }
            }
            for (k, m) in tramo.iter_mut().enumerate() {
                *m = audio.get(enviados * TRAMO + k).copied().unwrap_or(0.0) + ruido();
            }
            al_tramo(&tramo);
            enviados += 1;
        }
        thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

/// Graba hasta que `activo` sea falso y entrega tramos de `TRAMO` muestras (16 kHz, mono).
/// `con_eco` dice si la cancelación de eco está funcionando; `por_que` guarda, si no, el motivo.
pub fn grabar(
    activo: &Arc<AtomicBool>,
    con_eco: &AtomicBool,
    por_que: &std::sync::Mutex<String>,
    salida: &str,
    mut al_tramo: impl FnMut(&[f32]),
) -> Result<(), FalloOido> {
    so::preparar_hilo();
    if let Some(lista) = std::env::var_os("FLEXDIVE_OIDO_PRUEBA") {
        // El audio inyectado no trae la voz de flexDive: equivale a tener el eco cancelado.
        con_eco.store(true, Ordering::SeqCst);
        return grabar_prueba(activo, &lista.to_string_lossy(), &mut al_tramo);
    }
    let mut pendiente: Vec<f32> = Vec::with_capacity(TRAMO * 4);
    // Si se corta estando en marcha, se vuelve a abrir igual (con la salida y el micrófono que haya ahora) antes de
    // pasar al micrófono normal, que no cancela el eco.
    let mut cortes = 0;
    let fin = loop {
        let abierto = std::time::Instant::now();
        match eco::grabar(activo, con_eco, salida, &mut pendiente, &mut al_tramo) {
            Err(FalloEco::Marcha(FalloOido::Otro(_))) if cortes < CORTES_SEGUIDOS => {
                cortes = if abierto.elapsed() > Duration::from_secs(60) { 1 } else { cortes + 1 };
                pendiente.clear();
                thread::sleep(Duration::from_millis(500));
            }
            r => break r,
        }
    };
    match fin {
        Ok(()) => return Ok(()),
        Err(FalloEco::Marcha(FalloOido::Microfono)) => return Err(FalloOido::Microfono),
        // Sin cancelación de eco se sigue con el micrófono normal (flexDive no se escucha mientras habla).
        Err(FalloEco::Marcha(e)) => {
            if let Ok(mut p) = por_que.lock() {
                *p = format!("{e:?}");
            }
        }
        Err(FalloEco::NoArranca(m)) => {
            if let Ok(mut p) = por_que.lock() {
                *p = m;
            }
        }
    }
    pendiente.clear();
    let mut fallos = 0;
    while activo.load(Ordering::SeqCst) {
        match so::microfono::sesion(activo, &mut pendiente, &mut al_tramo) {
            Ok(()) => return Ok(()),
            // Sin permiso o sin micrófono no se insiste.
            Err(FalloOido::Microfono) => return Err(FalloOido::Microfono),
            Err(e) => {
                fallos += 1;
                if fallos > 5 {
                    return Err(e);
                }
                thread::sleep(Duration::from_millis(400));
            }
        }
    }
    Ok(())
}

/// Lleva el audio a 16 kHz: promedia las muestras que caen en cada paso (filtra lo agudo) e interpola.
pub struct Conversor {
    paso: f64,
    pos: f64,
    acumulado: f32,
    cuenta: u32,
}

impl Conversor {
    pub fn nuevo(hz_entrada: u32) -> Conversor {
        Conversor { paso: f64::from(hz_entrada) / HZ as f64, pos: 0.0, acumulado: 0.0, cuenta: 0 }
    }

    pub fn convertir(&mut self, entrada: &[f32], salida: &mut Vec<f32>) {
        if (self.paso - 1.0).abs() < 1e-9 {
            salida.extend_from_slice(entrada);
            return;
        }
        for &m in entrada {
            self.acumulado += m;
            self.cuenta += 1;
            self.pos += 1.0;
            if self.pos >= self.paso {
                self.pos -= self.paso;
                salida.push(self.acumulado / self.cuenta as f32);
                self.acumulado = 0.0;
                self.cuenta = 0;
            }
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn de_48_a_16_khz_quedan_un_tercio() {
        let mut c = Conversor::nuevo(48_000);
        let mut s = Vec::new();
        c.convertir(&vec![0.5; 4_800], &mut s);
        assert_eq!(s.len(), 1_600);
        assert!(s.iter().all(|&m| (m - 0.5).abs() < 1e-6));
    }

    #[test]
    fn de_44100_hz_tambien() {
        let mut c = Conversor::nuevo(44_100);
        let mut s = Vec::new();
        for _ in 0..10 {
            c.convertir(&vec![0.1; 4_410], &mut s);
        }
        assert!((s.len() as i64 - 16_000).abs() <= 1, "{}", s.len());
    }
}
