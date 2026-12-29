//! Detector de voz: decide cuándo empiezas a hablar y cuándo terminaste una frase, solo con el nivel del sonido.
//! Puro (sin Windows): recibe tramos de 20 ms a 16 kHz y devuelve eventos. El piso de ruido se adapta solo
//! (el percentil 10 de los últimos segundos), así un ventilador o música de fondo no cuentan como voz.

use std::collections::VecDeque;

pub const HZ: usize = 16_000;
/// 20 ms.
pub const TRAMO: usize = HZ / 50;

#[derive(Clone, Debug)]
pub struct Ajustes {
    /// Decibelios sobre el ruido para contar como voz al empezar.
    pub inicio_db: f32,
    /// Decibelios sobre el ruido por debajo de los cuales se cuenta silencio.
    pub fin_db: f32,
    /// Voz seguida que hace falta para empezar una frase.
    pub minimo_ms: u32,
    /// Silencio que da la frase por terminada.
    pub silencio_ms: u32,
    /// Audio de antes del inicio que se incluye (las primeras sílabas).
    pub previo_ms: u32,
    /// Una frase más larga se corta aquí.
    pub maximo_ms: u32,
    /// Por debajo de esto nunca es voz, por bajo que sea el ruido.
    pub minimo_absoluto_db: f32,
}

impl Default for Ajustes {
    fn default() -> Self {
        Ajustes {
            inicio_db: 10.0,
            fin_db: 7.0,
            minimo_ms: 140,
            silencio_ms: 850,
            previo_ms: 300,
            maximo_ms: 20_000,
            minimo_absoluto_db: -62.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum EventoVoz {
    /// Empezaste a hablar.
    Empezo,
    /// Una frase completa, lista para transcribir.
    Frase(Vec<f32>),
    /// Fue un golpe o un ruido corto: no se transcribe.
    Descartada,
    /// Hiciste una pausa corta: lo dicho hasta aquí, por si la frase termina (se transcribe por adelantado).
    /// Viene cortado igual que vendría la frase si terminara en esta pausa.
    Pausa(Vec<f32>),
    /// Una voz que no para (la tele): sus últimos segundos, para ver si la llamas en medio. `hasta`: por dónde iba la
    /// frase, en ventanas.
    Sondeo { audio: Vec<f32>, hasta: u32 },
    /// Alguien habló más cerca que esa voz de fondo (`cercana`): solo su tramo.
    Cercana(Vec<f32>),
}

pub struct Detector {
    a: Ajustes,
    historia: VecDeque<f32>,
    previo: VecDeque<Vec<f32>>,
    /// Tramos seguidos sobre el umbral de inicio (antes de empezar).
    seguidos: u32,
    frase: Option<Frase>,
    ultimo_db: f32,
    /// Energía de los últimos tramos: el final de frase se decide con el nivel suavizado (100 ms).
    suave: VecDeque<f64>,
    /// Tramos que faltan para dar por asentado el micrófono recién abierto.
    calentando: u32,
}

struct Frase {
    audio: Vec<f32>,
    tramos: u32,
    con_voz: u32,
    silencio: u32,
    /// Lo más fuerte que sonó tu voz en esta frase.
    pico: f32,
}

const HISTORIA: usize = 200; // 4 s de tramos
const SUAVE: usize = 5; // 100 ms
const CALENTAR: u32 = 15; // 300 ms
/// Más de esto por debajo de tu propia voz ya es pausa, aunque haya algo de ruido.
const BAJO_LA_VOZ_DB: f32 = 24.0;

impl Detector {
    pub fn nuevo(a: Ajustes) -> Detector {
        Detector {
            a,
            historia: VecDeque::with_capacity(HISTORIA),
            previo: VecDeque::new(),
            seguidos: 0,
            frase: None,
            ultimo_db: -120.0,
            suave: VecDeque::with_capacity(SUAVE),
            calentando: CALENTAR,
        }
    }

    /// Ruido de fondo estimado, en dB.
    pub fn piso(&self) -> f32 {
        if self.historia.is_empty() {
            return -70.0;
        }
        let mut v: Vec<f32> = self.historia.iter().copied().collect();
        v.sort_by(|a, b| a.total_cmp(b));
        // Con poco oído todavía, la mediana; luego, el percentil 10.
        let i = if v.len() < 25 { v.len() / 2 } else { v.len() / 10 };
        v[i].clamp(-70.0, -20.0)
    }

    /// Nivel del último tramo de 0 a 1 sobre el ruido (para dibujarlo).
    pub fn nivel(&self) -> f32 {
        if self.calentando > 0 || self.historia.is_empty() {
            return 0.0;
        }
        ((self.ultimo_db - self.piso() - 3.0) / 30.0).clamp(0.0, 1.0)
    }

    pub fn hablando(&self) -> bool {
        self.frase.is_some()
    }

    /// Olvida la frase en curso (por ejemplo, mientras flexDive habla).
    pub fn reiniciar(&mut self) {
        self.frase = None;
        self.seguidos = 0;
        self.previo.clear();
    }

    /// Un tramo de `TRAMO` muestras.
    pub fn empujar(&mut self, tramo: &[f32]) -> Option<EventoVoz> {
        let energia = energia(tramo);
        let db = a_db(energia);
        self.ultimo_db = db;
        if self.suave.len() == SUAVE {
            self.suave.pop_front();
        }
        self.suave.push_back(energia);
        let db_suave = a_db(self.suave.iter().sum::<f64>() / self.suave.len() as f64);
        // Al abrir, el micrófono tarda un poco en asentarse: ni se escucha ni se aprende el ruido.
        if self.calentando > 0 {
            self.calentando -= 1;
            return None;
        }
        let piso = self.piso();
        // El silencio digital (ceros exactos) no es ruido de la sala: no cuenta para el piso.
        if db > -100.0 {
            if self.historia.len() == HISTORIA {
                self.historia.pop_front();
            }
            self.historia.push_back(db);
        }
        let tramos = |ms: u32| (ms / 20).max(1);
        let es_voz = db >= self.a.minimo_absoluto_db && db >= piso + self.a.inicio_db;

        if let Some(f) = self.frase.as_mut() {
            f.audio.extend_from_slice(tramo);
            f.tramos += 1;
            f.pico = f.pico.max(db_suave);
            // Sigue hablando si está sobre el ruido y no muy por debajo de su propia voz.
            let umbral = (piso + self.a.fin_db).max(f.pico - BAJO_LA_VOZ_DB);
            if db_suave >= self.a.minimo_absoluto_db && db_suave >= umbral {
                f.silencio = 0;
            } else {
                f.silencio += 1;
            }
            // Voz de verdad (sin suavizar): lo que se cuenta para no transcribir golpes.
            if es_voz {
                f.con_voz += 1;
            }
            let termino = f.silencio >= tramos(self.a.silencio_ms);
            let muy_larga = f.tramos >= tramos(self.a.maximo_ms);
            if termino || muy_larga {
                let f = self.frase.take().expect("frase");
                self.seguidos = 0;
                // Una frase de verdad tiene al menos 200 ms de voz clara («sí» ya los tiene).
                return Some(if f.con_voz >= tramos(200) { EventoVoz::Frase(f.audio) } else { EventoVoz::Descartada });
            }
            return None;
        }

        self.previo.push_back(tramo.to_vec());
        while self.previo.len() > (tramos(self.a.previo_ms) + tramos(self.a.minimo_ms)) as usize {
            self.previo.pop_front();
        }
        self.seguidos = if es_voz { self.seguidos + 1 } else { 0 };
        if self.seguidos >= tramos(self.a.minimo_ms) {
            let audio: Vec<f32> = self.previo.drain(..).flatten().collect();
            let n = (audio.len() / TRAMO) as u32;
            self.frase = Some(Frase { audio, tramos: n, con_voz: self.seguidos, silencio: 0, pico: db_suave });
            return Some(EventoVoz::Empezo);
        }
        None
    }
}

fn energia(muestras: &[f32]) -> f64 {
    if muestras.is_empty() {
        return 0.0;
    }
    muestras.iter().map(|&m| f64::from(m) * f64::from(m)).sum::<f64>() / muestras.len() as f64
}

fn a_db(energia: f64) -> f32 {
    if energia <= 1e-12 { -120.0 } else { (10.0 * energia.log10()) as f32 }
}

pub fn decibelios(muestras: &[f32]) -> f32 {
    a_db(energia(muestras))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Ruido suave pseudoaleatorio (siempre el mismo) a unos `db` dB.
    fn ruido(db: f32, ms: u32, semilla: &mut u32) -> Vec<f32> {
        let amp = 10f32.powf(db / 20.0) * 3.464;
        (0..(ms as usize * HZ / 1000))
            .map(|_| {
                *semilla = semilla.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((*semilla >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * amp
            })
            .collect()
    }

    /// Un tono a `db` dB (como una voz sostenida).
    fn tono(db: f32, ms: u32) -> Vec<f32> {
        let amp = 10f32.powf(db / 20.0) * std::f32::consts::SQRT_2;
        (0..(ms as usize * HZ / 1000)).map(|i| amp * (i as f32 * 2.0 * std::f32::consts::PI * 180.0 / HZ as f32).sin()).collect()
    }

    fn pasar(d: &mut Detector, audio: &[f32]) -> Vec<EventoVoz> {
        audio.chunks_exact(TRAMO).filter_map(|t| d.empujar(t)).collect()
    }

    fn resumen(ev: &[EventoVoz]) -> Vec<String> {
        ev.iter()
            .map(|e| match e {
                EventoVoz::Empezo => "empezo".to_string(),
                EventoVoz::Frase(a) => format!("frase {} ms", a.len() * 1000 / HZ),
                EventoVoz::Descartada => "descartada".to_string(),
                EventoVoz::Pausa(a) => format!("pausa {} ms", a.len() * 1000 / HZ),
                EventoVoz::Sondeo { hasta, .. } => format!("sondeo {hasta}"),
                EventoVoz::Cercana(a) => format!("cercana {} ms", a.len() * 1000 / HZ),
            })
            .collect()
    }

    #[test]
    fn el_tono_mide_lo_que_dice() {
        assert!((decibelios(&tono(-30.0, 100)) + 30.0).abs() < 0.2);
    }

    #[test]
    fn una_frase_entre_silencios() {
        let mut s = 7;
        let mut d = Detector::nuevo(Ajustes::default());
        let mut audio = ruido(-58.0, 2_000, &mut s);
        audio.extend(tono(-30.0, 1_200));
        audio.extend(ruido(-58.0, 1_500, &mut s));
        let ev = pasar(&mut d, &audio);
        let r = resumen(&ev);
        assert_eq!(r.len(), 2, "{r:?}");
        assert_eq!(r[0], "empezo");
        // 300 ms de antes + 1,2 s de voz + 0,85 s de silencio final (más o menos un tramo).
        let EventoVoz::Frase(a) = &ev[1] else { panic!("{r:?}") };
        let ms = a.len() * 1000 / HZ;
        assert!((2_200..=2_550).contains(&ms), "{ms} ms");
    }

    #[test]
    fn una_pausa_corta_no_parte_la_frase() {
        let mut s = 3;
        let mut d = Detector::nuevo(Ajustes::default());
        let mut audio = ruido(-58.0, 2_000, &mut s);
        audio.extend(tono(-32.0, 700));
        audio.extend(ruido(-58.0, 500, &mut s));
        audio.extend(tono(-32.0, 700));
        audio.extend(ruido(-58.0, 1_200, &mut s));
        let r = resumen(&pasar(&mut d, &audio));
        assert_eq!(r.len(), 2, "{r:?}");
        assert!(r[1].starts_with("frase"));
    }

    #[test]
    fn un_golpe_corto_no_es_frase() {
        let mut s = 11;
        let mut d = Detector::nuevo(Ajustes::default());
        let mut audio = ruido(-58.0, 2_000, &mut s);
        audio.extend(tono(-25.0, 60));
        audio.extend(ruido(-58.0, 1_500, &mut s));
        assert!(pasar(&mut d, &audio).is_empty());
        // 160 ms empieza, pero se queda corto: se descarta sin transcribir.
        let mut audio = tono(-25.0, 160);
        audio.extend(ruido(-58.0, 1_500, &mut s));
        assert_eq!(resumen(&pasar(&mut d, &audio)), vec!["empezo", "descartada"]);
    }

    #[test]
    fn un_ruido_que_no_para_sube_el_piso_y_deja_de_contar() {
        let mut s = 5;
        let mut d = Detector::nuevo(Ajustes::default());
        let mut audio = ruido(-60.0, 1_000, &mut s);
        audio.extend(ruido(-38.0, 12_000, &mut s));
        let r = resumen(&pasar(&mut d, &audio));
        // Puede empezar al principio, pero termina sola en pocos segundos y no vuelve a empezar.
        assert!(r.len() <= 2, "{r:?}");
        assert!(!d.hablando());
        assert!(d.piso() > -45.0, "piso {}", d.piso());
        // Con ese ruido de fondo, una voz más fuerte sí cuenta.
        let mut audio = tono(-22.0, 900);
        audio.extend(ruido(-38.0, 1_200, &mut s));
        let r = resumen(&pasar(&mut d, &audio));
        assert_eq!(r.first().map(String::as_str), Some("empezo"), "{r:?}");
        assert!(r.last().is_some_and(|x| x.starts_with("frase")), "{r:?}");
    }

    #[test]
    fn con_silencio_digital_antes_la_frase_igual_termina() {
        let mut s = 13;
        let mut d = Detector::nuevo(Ajustes::default());
        let mut audio = ruido(-58.0, 600, &mut s);
        audio.extend(vec![0.0; HZ]);
        audio.extend(tono(-20.0, 1_000));
        audio.extend(ruido(-58.0, 1_500, &mut s));
        let r = resumen(&pasar(&mut d, &audio));
        assert_eq!(r.len(), 2, "{r:?}");
        assert!(r[1].starts_with("frase"), "{r:?}");
    }

    #[test]
    fn un_ruido_que_sube_y_baja_no_alarga_la_frase() {
        // Como un ventilador o la calle: tramos de 60 ms que suben y bajan 6 dB.
        let mut s = 21;
        let variable = |ms: u32, s: &mut u32| -> Vec<f32> {
            (0..ms / 60).flat_map(|i| ruido(if i % 2 == 0 { -58.0 } else { -52.0 }, 60, s)).collect()
        };
        let mut d = Detector::nuevo(Ajustes::default());
        let mut audio = variable(3_000, &mut s);
        audio.extend(tono(-38.0, 1_000));
        audio.extend(variable(1_500, &mut s));
        let r = resumen(&pasar(&mut d, &audio));
        assert_eq!(r.len(), 2, "{r:?}");
        assert!(r[1].starts_with("frase"), "{r:?}");
    }

    #[test]
    fn una_frase_larguisima_se_corta() {
        let mut s = 9;
        let mut d = Detector::nuevo(Ajustes { maximo_ms: 3_000, ..Ajustes::default() });
        let mut audio = ruido(-58.0, 1_000, &mut s);
        audio.extend(tono(-30.0, 4_000));
        let r = resumen(&pasar(&mut d, &audio));
        assert_eq!(r[0], "empezo");
        assert!(r[1].starts_with("frase"), "{r:?}");
    }
}
