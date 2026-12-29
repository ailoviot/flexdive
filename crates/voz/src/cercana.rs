//! La voz más cercana al micrófono: con la tele puesta, la tuya suena más fuerte que ella. El reconocedor, si le llegan
//! las dos juntas, sigue a la que ya venía hablando y se salta la tuya aunque suene 26 dB más fuerte (medido el 22-12
//! con `herramientas/probar_tele.sh`); con solo tu tramo, la entiende entera.
//! Aquí se encuentra ese tramo por el nivel de cada ventana, sin transcribir nada.

use std::borrow::Cow;
use std::collections::VecDeque;

use crate::silero::VENTANA;
use crate::vad::decibelios;

/// Ventanas (32 ms) de la voz de fondo que se recuerdan, y las que hacen falta para saber cómo de fuerte suena.
const RECUERDA: usize = 110;
const MINIMO_FONDO: usize = 40;
/// Cuánto más fuerte que el fondo empieza tu voz, y hasta dónde puede bajar sin terminar (el final de las palabras).
const EMPIEZA_DB: f32 = 6.0;
const SIGUE_DB: f32 = 3.0;
/// Ventanas sin tu voz que la dan por terminada (≈ 500 ms), las que se guardan a cada lado y las mínimas (≈ 250 ms).
const FIN: u32 = 16;
const MARGEN: u32 = 4;
const MINIMA: u32 = 8;
/// Más larga que esto (12 s) no eres tú: la tele subió de volumen, y ese es el fondo nuevo.
const MAXIMA: u32 = 375;

struct Tramo {
    desde: u32,
    ultima: u32,
    fondo: f32,
}

/// Una frase puede empezar con otra voz (la tele, alguien al lado) y acabar con la tuya. Lo que está a menos de estos dB
/// de lo más fuerte es de la voz más cercana; con lo de alrededor (≈ 200 ms) no se cortan las sílabas suaves.
const DE_LA_CERCANA_DB: f32 = 10.0;
const ALREDEDOR: usize = 6;
/// Con menos audio que esto (≈ 0,5 s) no se separa nada.
const MINIMA_PARTE: usize = 16;
/// Ventanas que tienen que sobrar (≈ 1 s) para recortar una frase.
const SOBRA: usize = 31;

/// El nivel de cada ventana de 32 ms.
fn niveles(audio: &[f32]) -> Vec<f32> {
    audio.chunks_exact(VENTANA).map(decibelios).collect()
}

/// El nivel por debajo del que está esta parte (0 a 1) de las ventanas.
fn a_la_altura(niveles: &[f32], parte: f32) -> f32 {
    let mut n = niveles.to_vec();
    n.sort_by(f32::total_cmp);
    n.get(((n.len() as f32 * parte) as usize).min(n.len().saturating_sub(1))).copied().unwrap_or(-120.0)
}

/// Lo fuerte que suena la voz y lo que queda de fondo, en dB: para el registro.
pub fn voz_y_fondo(audio: &[f32]) -> (f32, f32) {
    let n = niveles(audio);
    (a_la_altura(&n, 0.95), a_la_altura(&n, 0.1))
}

/// De qué ventana a qué ventana (sin incluirla) suena la voz más cercana.
fn tramos_fuertes(audio: &[f32]) -> Vec<(usize, usize)> {
    let n = niveles(audio);
    let minimo = a_la_altura(&n, 0.95) - DE_LA_CERCANA_DB;
    let mut tramos: Vec<(usize, usize)> = Vec::new();
    for i in (0..n.len()).filter(|&i| n[i] >= minimo) {
        let (desde, hasta) = (i.saturating_sub(ALREDEDOR), (i + ALREDEDOR + 1).min(n.len()));
        match tramos.last_mut() {
            Some(t) if desde <= t.1 => t.1 = hasta,
            _ => tramos.push((desde, hasta)),
        }
    }
    tramos
}

/// Solo la voz más cercana, para saber de quién es: lo que sonaba antes, más bajo, la hacía parecer otra persona.
pub fn parte_cercana(audio: &[f32]) -> Vec<f32> {
    let tramos = tramos_fuertes(audio);
    if tramos.iter().map(|t| t.1 - t.0).sum::<usize>() < MINIMA_PARTE {
        return audio.to_vec();
    }
    tramos.iter().flat_map(|t| &audio[t.0 * VENTANA..t.1 * VENTANA]).copied().collect()
}

/// La frase sin lo que sonaba antes o después, más bajo que ella: de 207 palabras de otra voz quedaron 6
/// (`herramientas/medir_trozo_cercano.py`, 27-12). Si sobra menos de 1 s, se deja como está.
pub fn sin_lo_de_alrededor(audio: &[f32]) -> Cow<'_, [f32]> {
    let tramos = tramos_fuertes(audio);
    let (Some(primero), Some(ultimo)) = (tramos.first(), tramos.last()) else { return Cow::Borrowed(audio) };
    let quedan = ultimo.1 - primero.0;
    if quedan < MINIMA_PARTE || audio.len() / VENTANA - quedan < SOBRA {
        return Cow::Borrowed(audio);
    }
    let silencio = [0.0f32; VENTANA * 9];
    Cow::Owned([&silencio[..], &audio[primero.0 * VENTANA..ultimo.1 * VENTANA], &silencio[..]].concat())
}

/// El trozo seguido más largo de la voz más cercana, con silencio alrededor. `None` si es casi todo el audio.
pub fn trozo_cercano(audio: &[f32]) -> Option<Vec<f32>> {
    // Una pausa corta entre palabras no lo parte.
    let mut juntos: Vec<(usize, usize)> = Vec::new();
    for t in tramos_fuertes(audio) {
        match juntos.last_mut() {
            Some(j) if t.0 - j.1 < FIN as usize => j.1 = t.1,
            _ => juntos.push(t),
        }
    }
    let (desde, hasta) = juntos.into_iter().max_by_key(|t| t.1 - t.0)?;
    let ventanas = audio.len() / VENTANA;
    if hasta - desde < MINIMA_PARTE || (hasta - desde) * 10 > ventanas * 9 {
        return None;
    }
    let silencio = [0.0f32; VENTANA * 9];
    Some([&silencio[..], &audio[desde * VENTANA..hasta * VENTANA], &silencio[..]].concat())
}

#[derive(Default)]
pub struct VozCercana {
    fondo: VecDeque<f32>,
    tramo: Option<Tramo>,
}

impl VozCercana {
    /// Empieza otra frase. `seguida`: la anterior se cortó con la voz de fondo aún sonando, así que ya se sabe su nivel.
    pub fn otra_frase(&mut self, seguida: bool) {
        self.tramo = None;
        if !seguida {
            self.fondo.clear();
        }
    }

    /// ¿Estás hablando ahora por encima de la voz de fondo?
    pub fn hablando(&self) -> bool {
        self.tramo.as_ref().is_some_and(|t| t.ultima - t.desde >= MINIMA)
    }

    /// El nivel de la ventana `n` de la frase. Al terminar tu voz, de qué ventana a qué ventana sonó.
    pub fn empujar(&mut self, db: f32, n: u32) -> Option<(u32, u32)> {
        if let Some(t) = self.tramo.as_mut() {
            if db > t.fondo + SIGUE_DB {
                t.ultima = n;
            }
            if n - t.desde > MAXIMA {
                self.otra_frase(false);
                return None;
            }
            if n - t.ultima < FIN {
                return None;
            }
            let (desde, ultima) = (t.desde, t.ultima);
            self.tramo = None;
            return (ultima - desde >= MINIMA).then(|| (desde.saturating_sub(MARGEN), ultima + MARGEN));
        }
        if self.fondo.len() >= MINIMO_FONDO {
            let mut niveles: Vec<f32> = self.fondo.iter().copied().collect();
            niveles.sort_by(f32::total_cmp);
            let fondo = niveles[niveles.len() * 9 / 10];
            if db > fondo + EMPIEZA_DB {
                self.tramo = Some(Tramo { desde: n, ultima: n, fondo });
                return None;
            }
        }
        self.fondo.push_back(db);
        while self.fondo.len() > RECUERDA {
            self.fondo.pop_front();
        }
        None
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Una voz: sube y baja unos dB entre sílabas.
    fn voz(db: f32, n: u32) -> Vec<f32> {
        (0..n).map(|i| db - (i % 5) as f32 * 1.5).collect()
    }

    /// `segundos` de tono a `db` dB.
    fn suena(db: f32, segundos: f32) -> Vec<f32> {
        let amp = 10f32.powf(db / 20.0) * std::f32::consts::SQRT_2;
        (0..(segundos * 16_000.0) as usize).map(|i| amp * (i as f32 * 0.07).sin()).collect()
    }

    #[test]
    fn se_queda_con_la_voz_mas_fuerte() {
        // 3,5 s de otra voz más baja y luego 1,5 s de la tuya («Siguiente presentación», 27-12).
        let audio = [suena(-40.0, 3.5), suena(-25.0, 1.5)].concat();
        let s = |a: &[f32]| a.len() as f32 / 16_000.0;
        assert!((1.4..1.9).contains(&s(&parte_cercana(&audio))), "{}", s(&parte_cercana(&audio)));
        let trozo = trozo_cercano(&audio).expect("trozo");
        assert!((1.9..2.4).contains(&s(&trozo)), "{}", s(&trozo));
        // Lo tuyo al final o en medio: se quita lo de alrededor, y una pausa tuya no parte la frase.
        let sola = sin_lo_de_alrededor(&audio);
        assert!((1.9..2.4).contains(&s(&sola)), "{}", s(&sola));
        let con_pausa = [suena(-25.0, 1.0), suena(-60.0, 0.8), suena(-25.0, 1.0)].concat();
        assert_eq!(sin_lo_de_alrededor(&con_pausa).len(), con_pausa.len());
        let (voz, fondo) = voz_y_fondo(&audio);
        assert!((voz + 25.0).abs() < 1.0 && (fondo + 40.0).abs() < 1.0, "{voz} {fondo}");
    }

    #[test]
    fn una_sola_voz_queda_entera() {
        let audio = suena(-30.0, 2.0);
        assert!(parte_cercana(&audio).len() + VENTANA > audio.len());
        assert_eq!(trozo_cercano(&audio), None);
        assert_eq!(trozo_cercano(&[]), None);
        assert_eq!(parte_cercana(&[0.0; 100]).len(), 100);
    }

    fn pasar(v: &mut VozCercana, niveles: &[f32]) -> Vec<(u32, u32)> {
        niveles.iter().enumerate().filter_map(|(i, &db)| v.empujar(db, i as u32)).collect()
    }

    #[test]
    fn encuentra_tu_voz_sobre_la_tele() {
        let mut v = VozCercana::default();
        let niveles = [voz(-35.0, 100), voz(-20.0, 30), voz(-35.0, 60)].concat();
        let t = pasar(&mut v, &niveles);
        assert_eq!(t.len(), 1, "{t:?}");
        assert!((94..=100).contains(&t[0].0) && (128..=136).contains(&t[0].1), "{t:?}");
    }

    #[test]
    fn la_tele_sola_un_golpe_o_que_suba_no_eres_tu() {
        assert!(pasar(&mut VozCercana::default(), &voz(-35.0, 400)).is_empty());
        assert!(pasar(&mut VozCercana::default(), &[voz(-35.0, 100), voz(-10.0, 4), voz(-35.0, 60)].concat()).is_empty());
        assert!(pasar(&mut VozCercana::default(), &[voz(-35.0, 100), voz(-20.0, 600)].concat()).is_empty());
    }

    #[test]
    fn hablando_solo_tu_no_hay_voz_de_fondo() {
        // Tu frase desde el principio: no hay con qué comparar, y no hace falta.
        assert!(pasar(&mut VozCercana::default(), &voz(-20.0, 200)).is_empty());
    }
}
