//! Detector de voz neuronal (Silero, dentro de `oido.exe --vad`): para cada tramo de 32 ms dice la
//! probabilidad de que sea voz humana. Distingue tu voz de golpes, ropa, ventiladores o música sin letra,
//! que con el nivel del sonido parecían frases.
//!
//! - `Silero`: el proceso (local, 0,2 ms por tramo).
//! - `DetectorNeuronal`: decide cuándo empieza y termina una frase con esas probabilidades (puro, con pruebas).

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use plataforma::procesos::Consola;
use crate::oido::FalloOido;
use crate::cercana::VozCercana;
use crate::vad::{EventoVoz, decibelios};

/// 512 muestras = 32 ms a 16 kHz: lo que mira Silero de una vez.
pub const VENTANA: usize = 512;
const MS_VENTANA: u32 = 32;

pub struct Silero {
    hijo: Child,
    entrada: ChildStdin,
    salida: ChildStdout,
}

impl Silero {
    pub fn arrancar(exe: &Path, modelo: &Path) -> Result<Silero, FalloOido> {
        if !exe.is_file() || !modelo.is_file() {
            return Err(FalloOido::SinMotor);
        }
        let mut hijo = Command::new(exe)
            .arg("--vad")
            .arg(modelo)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .sin_ventana()
            .spawn()
            .map_err(|e| FalloOido::Otro(format!("no pude abrir el detector de voz: {e}")))?;
        let entrada = hijo.stdin.take().ok_or(FalloOido::SinMotor)?;
        let mut salida = hijo.stdout.take().ok_or(FalloOido::SinMotor)?;
        // «LISTO\n», byte a byte (después vienen números en binario).
        let mut linea = Vec::new();
        let mut b = [0u8; 1];
        while linea.len() < 300 {
            if salida.read(&mut b).map_err(|e| FalloOido::Otro(e.to_string()))? == 0 {
                break;
            }
            if b[0] == b'\n' {
                break;
            }
            linea.push(b[0]);
        }
        if String::from_utf8_lossy(&linea).trim() != "LISTO" {
            let _ = hijo.kill();
            return Err(FalloOido::Otro(format!("el detector de voz no arrancó: {}", String::from_utf8_lossy(&linea))));
        }
        Ok(Silero { hijo, entrada, salida })
    }

    /// Probabilidad (0 a 1) de que estos 32 ms (`VENTANA` muestras) sean voz.
    pub fn probabilidad(&mut self, tramo: &[f32]) -> std::io::Result<f32> {
        debug_assert_eq!(tramo.len(), VENTANA);
        let mut paquete = Vec::with_capacity(4 + VENTANA * 4);
        paquete.extend_from_slice(&(VENTANA as u32).to_le_bytes());
        for m in tramo {
            paquete.extend_from_slice(&m.to_le_bytes());
        }
        self.entrada.write_all(&paquete)?;
        self.entrada.flush()?;
        let mut p = [0u8; 4];
        self.salida.read_exact(&mut p)?;
        Ok(f32::from_le_bytes(p))
    }

    /// Empieza de cero (por ejemplo, después de un rato sin escuchar).
    pub fn reiniciar(&mut self) -> std::io::Result<()> {
        self.entrada.write_all(&0u32.to_le_bytes())?;
        self.entrada.flush()
    }
}

impl Drop for Silero {
    fn drop(&mut self) {
        let _ = self.hijo.kill();
        let _ = self.hijo.wait();
    }
}

#[derive(Clone, Debug)]
pub struct AjustesNeuronal {
    /// Probabilidad para contar un tramo como voz.
    pub umbral: f32,
    /// Por debajo de esto, el tramo cuenta como pausa (entre ambos umbrales, la frase sigue).
    pub umbral_fin: f32,
    /// Tramos de voz seguidos para empezar una frase.
    pub inicio_tramos: u32,
    /// Mientras flexDive habla: más exigente, para que su propia voz (lo que quede del eco) no lo interrumpa.
    /// Hacen falta `inicio_tramos_exigente` tramos seguros entre los últimos `ventana_exigente` (no seguidos:
    /// un «para» corto tiene a veces un tramo algo más bajo en medio).
    pub umbral_exigente: f32,
    pub inicio_tramos_exigente: u32,
    pub ventana_exigente: u32,
    /// Pausa que da la frase por terminada sin transcripción adelantada (por ejemplo, con un vídeo sonando).
    pub fin_ms: u32,
    /// Con transcripción adelantada: a esta pausa se manda lo dicho a transcribir (`EventoVoz::Pausa`)…
    pub adelanto_ms: u32,
    /// …si lo dicho suena completo («abre Paint.»), la frase termina a esta pausa…
    pub fin_completa_ms: u32,
    /// …y si quedó a medias («dile lo siguiente,») o aún no se sabe, se espera hasta esta.
    pub fin_a_medias_ms: u32,
    /// Audio de antes del inicio que se incluye (las primeras sílabas).
    pub previo_ms: u32,
    /// Una frase necesita al menos esto de voz; si no, fue un ruido y no se transcribe.
    pub minimo_voz_ms: u32,
    pub maximo_ms: u32,
    /// …salvo si es para ella y sigues hablando tú: entonces se corta aquí.
    pub maximo_tuya_ms: u32,
    /// Con esto de voz seguida se empieza a buscar su nombre en los últimos `sondeo_ms`, cada `sondeo_cada_ms`.
    pub sondeo_desde_ms: u32,
    pub sondeo_ms: u32,
    pub sondeo_cada_ms: u32,
    /// Ya la llamaste en medio de esa voz: se mira más a menudo, y lo que pides dura como mucho esto.
    pub llamada_cada_ms: u32,
    pub llamada_maximo_ms: u32,
}

impl Default for AjustesNeuronal {
    fn default() -> Self {
        AjustesNeuronal {
            umbral: 0.5,
            umbral_fin: 0.35,
            inicio_tramos: 3,
            // Medido (resultados/voz, medir_eco.py): con el detector continuo, lo que queda del eco no pasa de 0,6
            // mientras habla; un «para» dicho encima da 0,7-0,8 durante 4 ventanas.
            umbral_exigente: 0.7,
            inicio_tramos_exigente: 4,
            ventana_exigente: 6,
            fin_ms: 600,
            adelanto_ms: 300,
            fin_completa_ms: 550,
            fin_a_medias_ms: 1_800,
            previo_ms: 320,
            // «Sí», «no», «para»: palabras cortas que no pueden perderse (el ruido no llega a 5 tramos seguros).
            minimo_voz_ms: 160,
            maximo_ms: 20_000,
            maximo_tuya_ms: 60_000,
            sondeo_desde_ms: 2_500,
            sondeo_ms: 3_500,
            // Tu voz, si suena más cerca, sale sola (`cercana`): esto es para cuando suena igual que la de fondo.
            sondeo_cada_ms: 2_500,
            llamada_cada_ms: 800,
            llamada_maximo_ms: 8_000,
        }
    }
}

struct Frase {
    audio: Vec<f32>,
    tramos: u32,
    con_voz: u32,
    pausa: u32,
    /// Tramos de pausa que la terminan (cambia con lo que se sabe de lo dicho).
    fin: u32,
    /// En qué ventana de la frase fue el último sondeo.
    sondeada: u32,
    /// Ventanas del principio que ya no están en `audio` (lo de antes de llamarla).
    quitadas: u32,
    /// La llamaste: en qué ventana se corta aunque la voz de fondo siga.
    limite: Option<u32>,
    /// Empezó llamándola o con una orden: puede durar más.
    tuya: bool,
}

/// Lo que se compara al llegar a `maximo_ms` para saber si sigues hablando tú: el principio de la frase y su final.
const MUESTRA_MS: u32 = 3_000;
/// Si el final suena más bajo que el principio en más de esto, ya es otra voz (la tele, que no para).
const YA_NO_ERES_TU_DB: f32 = 6.0;

impl Frase {
    /// ¿Lo último suena tan cerca como cuando empezaste?
    fn sigues_tu(&self) -> bool {
        let n = (tramos(MUESTRA_MS) as usize * VENTANA).min(self.audio.len());
        let voz = |a: &[f32]| crate::cercana::voz_y_fondo(a).0;
        voz(&self.audio[self.audio.len() - n..]) > voz(&self.audio[..n]) - YA_NO_ERES_TU_DB
    }

    /// El audio tal como se transcribe: de la pausa final solo quedan 200 ms (al reconocedor no le aporta más).
    fn recortada(&self) -> &[f32] {
        let sobra = self.pausa.saturating_sub(tramos(200)) as usize * VENTANA;
        &self.audio[..self.audio.len().saturating_sub(sobra)]
    }
}

pub struct DetectorNeuronal {
    a: AjustesNeuronal,
    previo: VecDeque<Vec<f32>>,
    seguidos: u32,
    recientes: VecDeque<bool>,
    frase: Option<Frase>,
    exigente: bool,
    /// Transcripción adelantada en cada pausa (y fin de frase según lo dicho).
    adelantar: bool,
    /// Cuántas pausas se han mandado a transcribir (cada una con su número).
    pausas: u64,
    /// La pausa en la que estás ahora, si ya se mandó a transcribir.
    en_pausa: Option<u64>,
    /// Buscar su nombre en las voces que no paran.
    sondear: bool,
    /// Sacar aparte la voz más cercana (también mientras flexDive habla: su voz ya va restada).
    aislar: bool,
    cercana: VozCercana,
    /// La última frase se cortó con la voz aún sonando (no por una pausa).
    cortada: bool,
    /// Cuántas frases han empezado: el número de la que está en curso (o de la última).
    frases: u64,
}

fn tramos(ms: u32) -> u32 {
    ms.div_ceil(MS_VENTANA).max(1)
}

impl DetectorNeuronal {
    pub fn nuevo(a: AjustesNeuronal) -> DetectorNeuronal {
        DetectorNeuronal {
            a,
            previo: VecDeque::new(),
            seguidos: 0,
            recientes: VecDeque::new(),
            frase: None,
            exigente: false,
            adelantar: false,
            pausas: 0,
            en_pausa: None,
            sondear: false,
            aislar: false,
            cercana: VozCercana::default(),
            cortada: false,
            frases: 0,
        }
    }

    /// Buscar su nombre en las voces que no paran (cuesta transcribir de más: solo con el oído rápido).
    pub fn sondear(&mut self, si: bool) {
        self.sondear = si;
    }

    /// Sacar aparte la voz más cercana (hace falta el oído rápido).
    pub fn aislar(&mut self, si: bool) {
        self.aislar = si;
    }

    /// El número de la frase en curso (o de la última que hubo).
    pub fn frase_en_curso(&self) -> u64 {
        self.frases
    }

    /// En el sondeo que terminó en `hasta` de esa frase la llamabas: sobra lo de antes y ya no puede durar 20 s.
    pub fn llamada(&mut self, frase: u64, hasta: u32) {
        let (margen, limite) = (tramos(self.a.sondeo_ms), hasta + tramos(self.a.llamada_maximo_ms));
        if let Some(f) = self.frase.as_mut().filter(|f| self.frases == frase && f.limite.is_none()) {
            let sobran = hasta.saturating_sub(margen).saturating_sub(f.quitadas);
            f.audio.drain(..(sobran as usize * VENTANA).min(f.audio.len()));
            f.quitadas += sobran;
            f.limite = Some(limite);
        }
    }

    /// Ya se sabe qué pediste: esa frase termina en la próxima ventana, aunque la voz de fondo siga.
    pub fn terminar(&mut self, frase: u64) {
        if let Some(f) = self.frase.as_mut().filter(|_| self.frases == frase) {
            f.limite = Some(0);
        }
    }

    /// Esa frase es para ella: si la sigues diciendo tú, no se corta a los `maximo_ms`.
    pub fn es_tuya(&mut self, frase: u64) {
        if let Some(f) = self.frase.as_mut().filter(|_| self.frases == frase) {
            f.tuya = true;
        }
    }

    /// Con transcripción adelantada: en cada pausa corta llega `EventoVoz::Pausa` y la frase no termina a una pausa
    /// fija, sino según lo dicho (`decidir`). Sin ella (un vídeo sonando: su audio no se transcribe de más), pausa fija.
    pub fn adelantar(&mut self, si: bool) {
        if self.adelantar == si {
            return;
        }
        self.adelantar = si;
        self.en_pausa = None;
        let fin = self.fin_inicial();
        if let Some(f) = self.frase.as_mut() {
            f.fin = fin;
        }
    }

    /// El número de la pausa en la que estás ahora (si ya se mandó a transcribir); al volver a hablar, ninguna.
    pub fn pausa_en_curso(&self) -> Option<u64> {
        self.en_pausa
    }

    /// Ya se sabe qué dijiste hasta la pausa en curso: si suena completo, termina pronto; si quedó a medias, espera.
    pub fn decidir(&mut self, completa: bool) {
        if self.en_pausa.is_none() {
            return;
        }
        let fin = tramos(if completa { self.a.fin_completa_ms } else { self.a.fin_a_medias_ms });
        if let Some(f) = self.frase.as_mut() {
            f.fin = fin;
        }
    }

    fn fin_inicial(&self) -> u32 {
        tramos(if self.adelantar { self.a.fin_a_medias_ms } else { self.a.fin_ms })
    }

    pub fn hablando(&self) -> bool {
        self.frase.is_some()
    }

    /// Mientras flexDive habla, empezar a hablar pide más seguridad.
    pub fn exigente(&mut self, si: bool) {
        self.exigente = si;
    }

    pub fn reiniciar(&mut self) {
        self.cortada = false;
        self.frase = None;
        self.en_pausa = None;
        self.seguidos = 0;
        self.recientes.clear();
        self.previo.clear();
    }

    /// Un tramo de `VENTANA` muestras y la probabilidad de voz que le dio Silero.
    pub fn empujar(&mut self, tramo: &[f32], prob: f32) -> Option<EventoVoz> {
        if let Some(f) = self.frase.as_mut() {
            f.audio.extend_from_slice(tramo);
            f.tramos += 1;
            if prob >= self.a.umbral {
                f.con_voz += 1;
            }
            if prob >= self.a.umbral_fin {
                if f.pausa > 0 {
                    // Sigues hablando: lo que se supo de la pausa anterior ya no vale.
                    self.en_pausa = None;
                    f.fin = tramos(if self.adelantar { self.a.fin_a_medias_ms } else { self.a.fin_ms });
                }
                f.pausa = 0;
            } else {
                f.pausa += 1;
            }
            let muy_larga = match f.limite {
                Some(limite) => f.tramos >= limite,
                None => {
                    f.tramos >= tramos(self.a.maximo_ms)
                        && (!f.tuya || f.tramos >= tramos(self.a.maximo_tuya_ms) || !f.sigues_tu())
                }
            };
            if f.pausa >= f.fin || muy_larga {
                let f = self.frase.take().expect("frase");
                self.cortada = f.pausa == 0;
                self.seguidos = 0;
                self.recientes.clear();
                self.en_pausa = None;
                if f.con_voz < tramos(self.a.minimo_voz_ms) {
                    return Some(EventoVoz::Descartada);
                }
                let largo = f.recortada().len();
                let mut audio = f.audio;
                audio.truncate(largo);
                return Some(EventoVoz::Frase(audio));
            }
            // Una pausa corta tras algo de voz: se transcribe ya lo dicho, por si terminaste. Si la frase termina en
            // esta misma pausa, su audio es idéntico y la transcripción ya está hecha.
            if self.adelantar && f.pausa == tramos(self.a.adelanto_ms) && f.con_voz >= tramos(self.a.minimo_voz_ms) {
                self.pausas += 1;
                self.en_pausa = Some(self.pausas);
                f.sondeada = f.tramos;
                return Some(EventoVoz::Pausa(f.recortada().to_vec()));
            }
            // Tu voz por encima de la de fondo: su tramo, sin la mezcla de antes ni de después.
            if let Some((desde, hasta)) = self.cercana.empujar(decibelios(tramo), f.tramos).filter(|_| self.aislar) {
                f.sondeada = f.tramos;
                let i = |v: u32| (v.saturating_sub(f.quitadas + 1) as usize * VENTANA).min(f.audio.len());
                let silencio = [0.0f32; VENTANA * 9];
                return Some(EventoVoz::Cercana([&silencio[..], &f.audio[i(desde)..i(hasta + 1)], &silencio[..]].concat()));
            }
            // Una voz que no para: se miran sus últimos segundos por si la llamas en medio (en una pausa ya se mira
            // la frase entera, arriba).
            let cada = tramos(if f.limite.is_some() { self.a.llamada_cada_ms } else { self.a.sondeo_cada_ms });
            if self.sondear && !self.cercana.hablando() && f.pausa == 0 && f.tramos >= tramos(self.a.sondeo_desde_ms) && f.tramos - f.sondeada >= cada {
                f.sondeada = f.tramos;
                let ventana = tramos(self.a.sondeo_ms) as usize * VENTANA;
                let desde = if f.limite.is_some() { 0 } else { f.audio.len().saturating_sub(ventana) };
                return Some(EventoVoz::Sondeo { audio: f.audio[desde..].to_vec(), hasta: f.tramos });
            }
            return None;
        }

        let para_empezar = self.a.inicio_tramos.max(self.a.ventana_exigente);
        self.previo.push_back(tramo.to_vec());
        while self.previo.len() > (tramos(self.a.previo_ms) + para_empezar) as usize {
            self.previo.pop_front();
        }
        self.seguidos = if prob >= self.a.umbral { self.seguidos + 1 } else { 0 };
        self.recientes.push_back(prob >= self.a.umbral_exigente);
        while self.recientes.len() > self.a.ventana_exigente as usize {
            self.recientes.pop_front();
        }
        let seguros = self.recientes.iter().filter(|&&s| s).count() as u32;
        let empieza = if self.exigente {
            seguros >= self.a.inicio_tramos_exigente
        } else {
            self.seguidos >= self.a.inicio_tramos
        };
        if empieza {
            let audio: Vec<f32> = self.previo.drain(..).flatten().collect();
            let n = (audio.len() / VENTANA) as u32;
            let con_voz = if self.exigente { seguros } else { self.seguidos };
            let fin = self.fin_inicial();
            self.frases += 1;
            self.cercana.otra_frase(std::mem::take(&mut self.cortada));
            self.frase = Some(Frase { audio, tramos: n, con_voz, pausa: 0, fin, sondeada: 0, quitadas: 0, limite: None, tuya: false });
            self.seguidos = 0;
            self.recientes.clear();
            return Some(EventoVoz::Empezo);
        }
        None
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn pasar(d: &mut DetectorNeuronal, probs: &[f32]) -> Vec<EventoVoz> {
        let tramo = vec![0.01f32; VENTANA];
        probs.iter().filter_map(|&p| d.empujar(&tramo, p)).collect()
    }

    fn repetir(p: f32, n: usize) -> Vec<f32> {
        vec![p; n]
    }

    #[test]
    fn una_frase_empieza_y_termina_tras_la_pausa() {
        let mut d = DetectorNeuronal::nuevo(AjustesNeuronal::default());
        let mut probs = repetir(0.02, 10);
        probs.extend(repetir(0.95, 40)); // 1,3 s de voz
        probs.extend(repetir(0.05, 25)); // 800 ms de pausa
        let ev = pasar(&mut d, &probs);
        assert_eq!(ev.len(), 2, "{ev:?}");
        assert_eq!(ev[0], EventoVoz::Empezo);
        let EventoVoz::Frase(audio) = &ev[1] else { panic!("{ev:?}") };
        // Voz + lo de antes + solo 200 ms de la pausa final.
        let ms = audio.len() as u32 * 1000 / 16_000;
        assert!((1_400..=1_900).contains(&ms), "{ms} ms");
    }

    #[test]
    fn la_pausa_termina_a_los_600_ms() {
        let mut d = DetectorNeuronal::nuevo(AjustesNeuronal::default());
        pasar(&mut d, &repetir(0.9, 20));
        assert!(d.hablando());
        // 18 tramos = 576 ms: aún no.
        assert!(pasar(&mut d, &repetir(0.1, 18)).is_empty());
        assert!(matches!(pasar(&mut d, &repetir(0.1, 1))[..], [EventoVoz::Frase(_)]));
    }

    #[test]
    fn una_pausa_corta_no_corta_la_frase() {
        let mut d = DetectorNeuronal::nuevo(AjustesNeuronal::default());
        let mut probs = repetir(0.9, 20);
        probs.extend(repetir(0.1, 10)); // 320 ms: respirar entre palabras
        probs.extend(repetir(0.9, 20));
        assert_eq!(pasar(&mut d, &probs), vec![EventoVoz::Empezo]);
        assert!(d.hablando());
    }

    #[test]
    fn una_orden_larga_no_se_corta_mientras_sigas_hablando() {
        let dice = |d: &mut DetectorNeuronal, nivel: f32, n: usize| -> Vec<EventoVoz> {
            (0..n).filter_map(|_| d.empujar(&vec![nivel; VENTANA], 0.9)).collect()
        };
        let segundos = |ev: &[EventoVoz]| match ev.last() {
            Some(EventoVoz::Frase(a)) => a.len() / 16_000,
            _ => 0,
        };
        // Nadie sabe si es para ella: 20 s, como siempre.
        let mut d = DetectorNeuronal::nuevo(AjustesNeuronal::default());
        assert_eq!(segundos(&dice(&mut d, 0.2, 700)[..2]), 20);
        // Es para ella: llega entera, hasta 60 s.
        let mut d = DetectorNeuronal::nuevo(AjustesNeuronal::default());
        dice(&mut d, 0.2, 60);
        d.es_tuya(d.frase_en_curso() + 1); // de otra frase: no hace nada
        d.es_tuya(d.frase_en_curso());
        assert!(dice(&mut d, 0.2, 1_200).is_empty());
        assert_eq!(segundos(&dice(&mut d, 0.2, 700)[..1]), 60);
        // Callaste y sigue la tele, más lejos: se corta a los 20 s.
        let mut d = DetectorNeuronal::nuevo(AjustesNeuronal::default());
        dice(&mut d, 0.2, 200);
        d.es_tuya(d.frase_en_curso());
        assert_eq!(segundos(&dice(&mut d, 0.05, 500)[..1]), 20);
    }

    #[test]
    fn en_una_voz_que_no_para_se_busca_su_nombre() {
        let mut d = DetectorNeuronal::nuevo(AjustesNeuronal::default());
        // Sin pedirlo, nada: solo la frase de 20 s.
        assert_eq!(pasar(&mut d, &repetir(0.9, 200)), vec![EventoVoz::Empezo]);
        d.reiniciar();
        d.sondear(true);
        let ev = pasar(&mut d, &repetir(0.9, 200));
        let hastas: Vec<u32> = ev.iter().filter_map(|e| if let EventoVoz::Sondeo { hasta, .. } = e { Some(*hasta) } else { None }).collect();
        assert!(hastas.len() >= 2, "{hastas:?}");
        // La llamaste en el último: queda lo de sus segundos, se mira más a menudo y termina cuando se le dice.
        let frase = d.frase_en_curso();
        d.llamada(frase + 1, hastas[1]); // de otra frase: no hace nada
        d.llamada(frase, *hastas.last().unwrap());
        let ev = pasar(&mut d, &repetir(0.9, 30));
        assert!(!ev.is_empty() && ev.iter().all(|e| matches!(e, EventoVoz::Sondeo { .. })), "{} eventos", ev.len());
        d.terminar(frase);
        let ev = pasar(&mut d, &repetir(0.9, 1));
        let [EventoVoz::Frase(audio)] = &ev[..] else { panic!("{ev:?}") };
        assert!(audio.len() < 7 * 16_000, "{}", audio.len());
    }

    #[test]
    fn tras_llamarla_la_frase_no_dura_20_s() {
        let mut d = DetectorNeuronal::nuevo(AjustesNeuronal::default());
        d.sondear(true);
        pasar(&mut d, &repetir(0.9, 100));
        d.llamada(d.frase_en_curso(), 95);
        let ev = pasar(&mut d, &repetir(0.9, 250));
        assert!(ev.iter().any(|e| matches!(e, EventoVoz::Frase(_))), "a los 8 s se corta");
    }

    #[test]
    fn el_ruido_no_empieza_nada() {
        let mut d = DetectorNeuronal::nuevo(AjustesNeuronal::default());
        let probs: Vec<f32> = (0..300).map(|i| if i % 4 == 0 { 0.6 } else { 0.1 }).collect();
        assert!(pasar(&mut d, &probs).is_empty());
    }

    #[test]
    fn un_golpe_corto_se_descarta() {
        let mut d = DetectorNeuronal::nuevo(AjustesNeuronal::default());
        let mut probs = repetir(0.8, 4); // 128 ms
        probs.extend(repetir(0.05, 30));
        assert_eq!(pasar(&mut d, &probs), vec![EventoVoz::Empezo, EventoVoz::Descartada]);
    }

    #[test]
    fn mientras_habla_flexdive_hace_falta_mas_seguridad() {
        let mut d = DetectorNeuronal::nuevo(AjustesNeuronal::default());
        d.exigente(true);
        // Restos de eco: probables, pero no seguros.
        assert!(pasar(&mut d, &repetir(0.65, 30)).is_empty());
        // Tú hablando encima: segura durante 4 tramos.
        assert_eq!(pasar(&mut d, &repetir(0.95, 4)), vec![EventoVoz::Empezo]);
    }

    #[test]
    fn un_para_corto_interrumpe_aunque_baje_un_tramo() {
        // Medido con «Para.» (9 tramos, uno algo más bajo en medio): antes se perdía.
        let mut d = DetectorNeuronal::nuevo(AjustesNeuronal::default());
        d.exigente(true);
        // Como lo midió el detector continuo con flexDive hablando: 0,5 0,5 0,3 0,7 0,8 0,8 0,7 0,5 0,2.
        let ev = pasar(&mut d, &[0.1, 0.55, 0.52, 0.31, 0.74, 0.83, 0.85, 0.76, 0.55, 0.22, 0.1]);
        assert_eq!(ev, vec![EventoVoz::Empezo]);
        // Y la frase llega entera (no se descarta por corta).
        let ev = pasar(&mut d, &repetir(0.05, 25));
        assert!(matches!(ev[..], [EventoVoz::Frase(_)]), "{ev:?}");
    }

    #[test]
    fn el_eco_medido_no_interrumpe() {
        // Rachas como las del eco real mientras habla: hasta 0,6 durante 6 tramos, picos sueltos de 0,7.
        let mut d = DetectorNeuronal::nuevo(AjustesNeuronal::default());
        d.exigente(true);
        let mut probs = Vec::new();
        for _ in 0..40 {
            probs.extend([0.62, 0.65, 0.6, 0.64, 0.66, 0.6, 0.3, 0.72, 0.2, 0.79, 0.1, 0.3]);
        }
        assert!(pasar(&mut d, &probs).is_empty());
    }

    fn con_adelanto() -> DetectorNeuronal {
        let mut d = DetectorNeuronal::nuevo(AjustesNeuronal::default());
        d.adelantar(true);
        d
    }

    #[test]
    fn en_la_pausa_se_adelanta_lo_dicho_y_es_igual_a_la_frase_final() {
        let mut d = con_adelanto();
        let mut probs = repetir(0.9, 30);
        probs.extend(repetir(0.1, 10)); // 320 ms de pausa
        let ev = pasar(&mut d, &probs);
        let [EventoVoz::Empezo, EventoVoz::Pausa(adelantado)] = &ev[..] else { panic!("{ev:?}") };
        let pausa = d.pausa_en_curso().expect("pausa en curso");
        // Suena completo: termina a los 550 ms de pausa, con el mismo audio que se adelantó.
        d.decidir(true);
        let ev = pasar(&mut d, &repetir(0.1, 8)); // 18 tramos = 576 ms
        let [EventoVoz::Frase(final_)] = &ev[..] else { panic!("{ev:?}") };
        assert_eq!(adelantado, final_);
        assert_eq!(pausa, 1);
        assert_eq!(d.pausa_en_curso(), None);
    }

    #[test]
    fn si_no_se_sabe_que_dijiste_no_te_corta_a_los_600_ms() {
        let mut d = con_adelanto();
        pasar(&mut d, &repetir(0.9, 30));
        // 1 s de pausa sin saber aún qué dijiste: sigue esperando.
        let ev = pasar(&mut d, &repetir(0.1, 31));
        assert!(matches!(ev[..], [EventoVoz::Pausa(_)]), "{ev:?}");
        assert!(d.hablando());
        // Hasta 1,8 s.
        let ev = pasar(&mut d, &repetir(0.1, 30));
        assert!(matches!(ev[..], [EventoVoz::Frase(_)]), "{ev:?}");
    }

    #[test]
    fn a_medias_espera_y_si_sigues_hablando_es_la_misma_frase() {
        let mut d = con_adelanto();
        pasar(&mut d, &repetir(0.9, 30));
        assert!(matches!(pasar(&mut d, &repetir(0.1, 10))[..], [EventoVoz::Pausa(_)]));
        // «dile lo siguiente,»: quedó a medias.
        d.decidir(false);
        // Pensando 1,2 s, y sigues: nada terminó.
        assert!(pasar(&mut d, &repetir(0.1, 28)).is_empty());
        assert!(pasar(&mut d, &repetir(0.9, 30)).is_empty());
        assert_eq!(d.pausa_en_curso(), None);
        // La pausa siguiente se adelanta con otro número; lo que se supo de la anterior ya no cuenta.
        assert!(matches!(pasar(&mut d, &repetir(0.1, 10))[..], [EventoVoz::Pausa(_)]));
        assert_eq!(d.pausa_en_curso(), Some(2));
        d.decidir(true);
        let ev = pasar(&mut d, &repetir(0.1, 8));
        let [EventoVoz::Frase(audio)] = &ev[..] else { panic!("{ev:?}") };
        // Toda la frase: las dos partes y la pausa del medio.
        let ms = audio.len() as u32 * 1000 / 16_000;
        assert!(ms > 3_000, "{ms} ms");
    }

    #[test]
    fn sin_adelanto_no_hay_pausas_y_termina_a_los_600_ms() {
        let mut d = DetectorNeuronal::nuevo(AjustesNeuronal::default());
        let mut probs = repetir(0.9, 30);
        probs.extend(repetir(0.1, 19));
        let ev = pasar(&mut d, &probs);
        assert!(matches!(ev[..], [EventoVoz::Empezo, EventoVoz::Frase(_)]), "{ev:?}");
    }

    #[test]
    fn un_golpe_no_se_adelanta() {
        let mut d = con_adelanto();
        let mut probs = repetir(0.8, 4);
        probs.extend(repetir(0.05, 60));
        assert_eq!(pasar(&mut d, &probs), vec![EventoVoz::Empezo, EventoVoz::Descartada]);
    }

    #[test]
    fn una_frase_muy_larga_se_corta() {
        let mut d = DetectorNeuronal::nuevo(AjustesNeuronal { maximo_ms: 3_200, ..AjustesNeuronal::default() });
        let ev = pasar(&mut d, &repetir(0.9, 120));
        assert!(matches!(ev[..], [EventoVoz::Empezo, EventoVoz::Frase(_), ..]), "{ev:?}");
    }
}
