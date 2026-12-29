//! Qué modelo conviene por defecto entre los que ofrece un proveedor, y en qué orden mostrarlos.
//!
//! Puro: sin red ni procesos. Los adaptadores (`cerebro`) traen los datos de cada proveedor; aquí solo se valoran.
//! Para flexDive un buen modelo ve capturas (cada orden lleva una), llama herramientas, responde rápido y cuesta
//! poco. Razonar importa, pero no a costa de esperar.
//!
//! Puntos (más es mejor; todo suma):
//! - Ve imágenes: +3 si sí, −1 si no, 0 si no se sabe.
//! - Rapidez y razonamiento por el nombre (`Tamano`), en ese orden:
//!   ligero +2 −3 = −1 · rápido +1,5 −0,5 = +1 · medio 0 +0,5 = +0,5 · grande −2,5 +1,5 = −1.
//! - Si se midió (segundos de una respuesta corta completa por el cerebro real, ya despierto), la rapidez sale de
//!   la medida y no del nombre: ≤ 1 s +2,5 · 2 s +1 · ≥ 4 s −3, en línea recta entre esos puntos.
//! - Precio de salida en USD por millón (si solo hay el de entrada, ×4): ≤ 2 +0,5 · ≤ 10 0 · ≤ 30 −1 · más −2,5.
//! - Razona con niveles de esfuerzo +0,25 (se le pone bajo) · beta, preview u obsoleto −0,75 · contexto < 32 k −0,5.
//! - Novedad: hasta +0,5 al más nuevo de la lista, que baja a 0 en un año.
//! - Versión vieja de una familia que en la lista tiene otra más nueva: −0,4.
//! - Familias conocidas por su equilibrio (Claude Sonnet, GPT mini, Gemini Flash, DeepSeek Flash o Chat): +0,75.
//!
//! No aptos (van al final y nunca se recomiendan): sin herramientas, contexto < 16 k, modelos que no son de chat
//! (embeddings, voz, transcripción, imágenes, moderación, rerank, OCR, tiempo real, búsqueda…) o medición fallida.
//!
//! Con Claude, Sonnet gana a Haiku aunque Haiku sea algo más rápido: en este proyecto Haiku se equivocó más
//! manejando programas; solo si Haiku le saca mucha ventaja medida (1 s contra 3 s) pasa delante.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// Un modelo de un proveedor, con lo que se sepa de él (`None`: el proveedor no lo dice).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Modelo {
    /// Lo que va en la configuración (p. ej. «opencode/deepseek-v4.1-flash-free», «gpt-4.1-mini»).
    pub id: String,
    /// Para mostrar (si el proveedor no da uno, el id).
    pub nombre: String,
    /// Llama herramientas.
    pub herramientas: Option<bool>,
    /// Ve imágenes (las capturas).
    pub imagenes: Option<bool>,
    /// Razona o tiene niveles de esfuerzo.
    pub razona: Option<bool>,
    /// USD por millón de tokens.
    pub costo_entrada: Option<f64>,
    pub costo_salida: Option<f64>,
    /// Tokens de contexto.
    pub contexto: Option<u64>,
    /// Lanzamiento o alta en el proveedor, en ms Unix.
    pub lanzado_ms: Option<u64>,
    /// Beta, preview, experimental (o ya obsoleto).
    pub beta: bool,
}

/// Un modelo con su valoración para flexDive.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Valorado {
    pub modelo: Modelo,
    /// Más es mejor (los pesos, arriba).
    pub puntos: f64,
    /// Sirve para flexDive: chat con herramientas, contexto suficiente y, si se midió, respondió.
    pub apto: bool,
}

const VE_IMAGENES: f64 = 3.0;
const NO_VE_IMAGENES: f64 = -1.0;
const RAZONA: f64 = 0.25;
const BETA: f64 = -0.75;
const CONTEXTO_CORTO: f64 = -0.5;
const NOVEDAD: f64 = 0.5;
const VERSION_VIEJA: f64 = -0.4;
const EQUILIBRADO: f64 = 0.75;
/// Por debajo de esto no caben las instrucciones, las herramientas y una captura.
const CONTEXTO_MINIMO: u64 = 16_000;
const CONTEXTO_JUSTO: u64 = 32_000;
const DIA_MS: f64 = 86_400_000.0;

/// Los modelos del mejor al peor para flexDive; los no aptos al final. `medidos`: segundos por id
/// (`f64::INFINITY` si la medida falló: deja de ser apto).
pub fn ordenar(modelos: &[Modelo], medidos: &HashMap<String, f64>) -> Vec<Valorado> {
    let mas_nuevo = modelos.iter().filter_map(|m| m.lanzado_ms).max();
    let versiones: Vec<Version> = modelos.iter().map(|m| familia_y_version(&m.id)).collect();
    let mut lista: Vec<Valorado> = modelos
        .iter()
        .zip(&versiones)
        .map(|(m, v)| {
            let viejo = versiones.iter().any(|otra| otra.mas_nueva_que(v));
            valorar(m, medidos.get(&m.id).copied(), mas_nuevo, viejo)
        })
        .collect();
    lista.sort_by(|a, b| {
        b.apto.cmp(&a.apto).then(b.puntos.total_cmp(&a.puntos)).then_with(|| a.modelo.id.cmp(&b.modelo.id))
    });
    lista
}

/// El id del mejor modelo apto (el que se elige por defecto).
pub fn recomendado(modelos: &[Modelo], medidos: &HashMap<String, f64>) -> Option<String> {
    ordenar(modelos, medidos).into_iter().find(|v| v.apto).map(|v| v.modelo.id)
}

/// Los `n` mejores aptos solo por sus datos (sin medidas): los que vale la pena medir.
pub fn a_medir(modelos: &[Modelo], n: usize) -> Vec<String> {
    ordenar(modelos, &HashMap::new()).into_iter().filter(|v| v.apto).take(n).map(|v| v.modelo.id).collect()
}

/// Los modelos de Claude Code (van en la suscripción: sin precio).
pub fn claude() -> Vec<Modelo> {
    [("claude-sonnet-5-5", "Claude Sonnet 5.5"), ("claude-haiku-5-5", "Claude Haiku 5.5"), ("claude-opus-5-5", "Claude Opus 5.5")]
        .into_iter()
        .map(|(id, nombre)| Modelo {
            id: id.into(),
            nombre: nombre.into(),
            herramientas: Some(true),
            imagenes: Some(true),
            razona: Some(true),
            ..Modelo::default()
        })
        .collect()
}

/// «Ve imágenes» por el nombre, para listas que no dicen qué entra: `Some(true)` si es una familia que las ve;
/// si no, `None` (no se sabe).
pub fn imagenes_por_nombre(id: &str) -> Option<bool> {
    let t = id.to_lowercase();
    let p = palabras(&t);
    let es = |w: &str| p.iter().any(|x| x == w);
    let por_palabra = ["vision", "vl", "scout", "maverick", "claude", "omni"].iter().any(|w| es(w))
        || p.iter().any(|x| x.starts_with("gemini") || x.starts_with("pixtral") || x.starts_with("llava"))
        || (es("o3") && !es("mini"))
        || es("o4");
    let por_trozo = ["gpt-4o", "gpt-4.1", "gpt-5", "grok-4", "llama-4", "llama4", "qwen-vl", "minicpm-v", "moondream"]
        .iter()
        .any(|s| t.contains(s));
    (por_palabra || por_trozo).then_some(true)
}

/// Beta, preview o experimental por el nombre.
pub fn beta_por_nombre(id: &str) -> bool {
    palabras(id).iter().any(|p| matches!(p.as_str(), "preview" | "beta" | "alpha" | "exp" | "experimental"))
}

// ───────────── valoración ─────────────

fn valorar(m: &Modelo, medido: Option<f64>, mas_nuevo: Option<u64>, viejo: bool) -> Valorado {
    let todas = palabras(&format!("{} {}", m.id, m.nombre));
    let fallo = medido.is_some_and(|s| !(s.is_finite() && s >= 0.0));
    let apto = m.herramientas != Some(false)
        && !m.contexto.is_some_and(|c| c < CONTEXTO_MINIMO)
        && !no_es_de_chat(&todas)
        && !fallo;
    let (rapidez, razonamiento) = tamano(&todas).puntos();
    let rapidez = match medido {
        Some(s) if !fallo => rapidez_medida(s),
        _ => rapidez,
    };
    let mut p = rapidez + razonamiento;
    p += match m.imagenes {
        Some(true) => VE_IMAGENES,
        Some(false) => NO_VE_IMAGENES,
        None => 0.0,
    };
    p += por_precio(m.costo_salida.or(m.costo_entrada.map(|e| e * 4.0)));
    if m.razona == Some(true) {
        p += RAZONA;
    }
    if m.beta || beta_por_nombre(&m.id) {
        p += BETA;
    }
    if m.contexto.is_some_and(|c| c < CONTEXTO_JUSTO) {
        p += CONTEXTO_CORTO;
    }
    if let (Some(l), Some(n)) = (m.lanzado_ms, mas_nuevo) {
        let dias = n.saturating_sub(l) as f64 / DIA_MS;
        p += NOVEDAD * (1.0 - dias / 365.0).max(0.0);
    }
    if viejo {
        p += VERSION_VIEJA;
    }
    if equilibrado(&palabras(&m.id)) {
        p += EQUILIBRADO;
    }
    Valorado { modelo: m.clone(), puntos: (p * 100.0).round() / 100.0, apto }
}

/// Rapidez por los segundos medidos: ≤ 1 s lo mejor, 2 s bien, ≥ 4 s muy malo.
fn rapidez_medida(s: f64) -> f64 {
    if s <= 1.0 {
        2.5
    } else if s <= 2.0 {
        2.5 - (s - 1.0) * 1.5
    } else if s <= 4.0 {
        1.0 - (s - 2.0) * 2.0
    } else {
        -3.0
    }
}

/// Precio de salida (USD por millón): barato suma un poco, caro resta.
fn por_precio(salida: Option<f64>) -> f64 {
    match salida {
        Some(p) if p < 0.0 => 0.0,
        Some(p) if p <= 2.0 => 0.5,
        Some(p) if p <= 10.0 => 0.0,
        Some(p) if p <= 30.0 => -1.0,
        Some(_) => -2.5,
        None => 0.0,
    }
}

/// Qué tan grande es por el nombre: decide cuánto tarda y cuánto razona si no se midió.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tamano {
    Ligero,
    Rapido,
    Medio,
    Grande,
}

impl Tamano {
    /// (rapidez, razonamiento).
    fn puntos(self) -> (f64, f64) {
        match self {
            Tamano::Ligero => (2.0, -3.0),
            Tamano::Rapido => (1.5, -0.5),
            Tamano::Medio => (0.0, 0.5),
            Tamano::Grande => (-2.5, 1.5),
        }
    }
}

const LIGEROS: &[&str] = &["nano", "lite", "tiny", "micro", "ministral", "smol"];
const RAPIDOS: &[&str] = &["flash", "mini", "haiku", "lightning", "turbo", "fast", "instant", "air", "small"];
const GRANDES: &[&str] = &["pro", "opus", "ultra", "large", "max", "reasoner", "thinking", "think", "heavy", "r1", "qwq", "behemoth"];

/// El tamaño escrito («8b», «70b») manda; si no, las marcas del nombre (primero las de ligero).
fn tamano(p: &[String]) -> Tamano {
    let es = |lista: &[&str]| p.iter().any(|x| lista.contains(&x.as_str()));
    match p.iter().filter_map(|x| miles_de_millones(x)).reduce(f64::max) {
        Some(b) if b <= 8.0 => return Tamano::Ligero,
        Some(b) if b >= 70.0 => return Tamano::Grande,
        _ => {}
    }
    if es(LIGEROS) {
        Tamano::Ligero
    } else if es(RAPIDOS) {
        Tamano::Rapido
    } else if es(GRANDES) {
        Tamano::Grande
    } else {
        Tamano::Medio
    }
}

/// «8b» → 8, «1.5b» → 1,5 (parámetros en miles de millones).
fn miles_de_millones(p: &str) -> Option<f64> {
    let n = p.strip_suffix('b')?;
    if !n.starts_with(|c: char| c.is_ascii_digit()) || !n.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    n.parse().ok()
}

const SIN_CHAT: &[&str] = &[
    "tts", "stt", "asr", "whisper", "audio", "speech", "dall", "imagen", "image", "images", "flux", "sdxl", "diffusion",
    "guard", "safeguard", "ocr", "realtime", "live", "search", "research", "sora", "veo", "lyria", "babbage", "davinci",
    "aqa", "playai", "orpheus",
];
const SIN_CHAT_PREFIJOS: &[&str] = &["embed", "rerank", "transcri", "moderat"];

/// Modelos que no sirven para conversar con herramientas (embeddings, voz, imágenes, moderación…).
fn no_es_de_chat(p: &[String]) -> bool {
    p.iter().any(|x| SIN_CHAT.contains(&x.as_str()) || SIN_CHAT_PREFIJOS.iter().any(|pre| x.starts_with(pre)))
}

/// Familias conocidas por su buen equilibrio entre razonar, rapidez y precio (un empujón pequeño).
fn equilibrado(p: &[String]) -> bool {
    let es = |w: &str| p.iter().any(|x| x == w);
    let empieza = |w: &str| p.iter().any(|x| x.starts_with(w));
    (es("claude") && es("sonnet"))
        || (empieza("gpt") && es("mini"))
        || (empieza("gemini") && es("flash") && !es("lite"))
        || (empieza("deepseek") && (es("flash") || es("chat")))
}

/// Las palabras de un nombre: minúsculas, partidas por todo lo que no sea letra, número o punto.
fn palabras(texto: &str) -> Vec<String> {
    texto
        .to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || c == '.'))
        .map(|p| p.trim_matches('.'))
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect()
}

// ───────────── familias y versiones ─────────────

/// «gpt-4.1-mini» → familia «gpt-mini», versión [4, 1]; «claude-3-5-haiku-20241022» → «claude-haiku», [3, 5] y
/// fecha 20241022 (la fecha solo desempata entre dos que la traen).
#[derive(Debug, PartialEq)]
struct Version {
    familia: String,
    numeros: Vec<u32>,
    fecha: u64,
}

impl Version {
    fn mas_nueva_que(&self, otra: &Version) -> bool {
        if self.familia != otra.familia || self.numeros.is_empty() || otra.numeros.is_empty() {
            return false;
        }
        match self.numeros.cmp(&otra.numeros) {
            std::cmp::Ordering::Equal => self.fecha > 0 && otra.fecha > 0 && self.fecha > otra.fecha,
            orden => orden == std::cmp::Ordering::Greater,
        }
    }
}

/// Palabras que no cambian la familia.
const SIN_FAMILIA: &[&str] = &["latest", "preview", "exp", "experimental", "beta", "alpha", "free"];

fn familia_y_version(id: &str) -> Version {
    let base = id.rsplit('/').next().unwrap_or(id);
    let (mut familia, mut numeros, mut fecha) = (Vec::new(), Vec::new(), String::new());
    // El número anterior era parte de la versión («claude-3-5»).
    let mut sigue = false;
    for p in palabras(base) {
        if SIN_FAMILIA.contains(&p.as_str()) {
            continue;
        }
        let (letras, numero, resto) = partes(&p);
        if numero.is_empty() || miles_de_millones(&p).is_some() {
            familia.push(p);
            sigue = false;
        } else if letras.is_empty() && resto.is_empty() && !numero.contains('.') {
            if numero.len() >= 4 {
                fecha.push_str(numero);
                sigue = false;
            } else if numeros.is_empty() || (sigue && numeros.len() < 3) {
                numeros.push(numero.parse().unwrap_or(0));
                sigue = true;
            } else {
                fecha.push_str(numero);
            }
        } else if numeros.is_empty() {
            if !letras.is_empty() && letras != "v" {
                familia.push(letras.to_string());
            }
            numeros = numero.split('.').filter_map(|x| x.parse().ok()).collect();
            sigue = false;
        } else {
            familia.push(p);
            sigue = false;
        }
    }
    fecha.truncate(18);
    Version { familia: familia.join("-"), numeros, fecha: fecha.parse().unwrap_or(0) }
}

/// «qwen3» → («qwen», «3», «»); «4o» → («», «4», «o»); «v4.1» → («v», «4.1», «»).
fn partes(p: &str) -> (&str, &str, &str) {
    let i = p.find(|c: char| c.is_ascii_digit()).unwrap_or(p.len());
    let resto = &p[i..];
    let j = resto.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(resto.len());
    (&p[..i], &resto[..j], &resto[j..])
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn m(id: &str) -> Modelo {
        Modelo { id: id.into(), nombre: id.into(), ..Modelo::default() }
    }

    fn medidas(pares: &[(&str, f64)]) -> HashMap<String, f64> {
        pares.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    /// Un modelo gratis de OpenCode Zen, como lo da su catálogo.
    fn zen(id: &str, nombre: &str, imagen: bool, razona: bool, contexto: u64, lanzado_ms: u64, beta: bool) -> Modelo {
        Modelo {
            id: format!("opencode/{id}"),
            nombre: nombre.into(),
            herramientas: Some(true),
            imagenes: Some(imagen),
            razona: Some(razona),
            costo_entrada: Some(0.0),
            costo_salida: Some(0.0),
            contexto: Some(contexto),
            lanzado_ms: Some(lanzado_ms),
            beta,
        }
    }

    /// El catálogo real de OpenCode (21-12, `opencode api --standalone model.list`).
    fn opencode() -> Vec<Modelo> {
        vec![
            zen("big-pickle", "Big Pickle", false, false, 200_000, 1_760_659_200_000, false),
            zen("deepseek-v4.1-flash-free", "DeepSeek V4.1 Flash 1214 Free", true, true, 200_000, 1_797_206_400_000, false),
            zen("muse-ember-1.1-free", "Muse Ember 1.1 Free", true, true, 1_048_576, 1_796_688_000_000, false),
            zen("subq-savant-1.4-free", "SubQ Savant 1.4 Free", true, true, 4_194_304, 1_796_342_400_000, true),
            zen("flint-v1.1-free", "Flint 1.1 Free", false, false, 262_144, 1_796_169_600_000, false),
            zen("hy4-flash-free", "Hy4 flash Free", true, true, 1_048_576, 1_794_787_200_000, false),
            zen("iceman-free", "Iceman Free", false, false, 262_144, 1_793_923_200_000, false),
            zen("nemotron-3.5-super-vl-free", "Nemotron 3.5 Super VL Free", true, true, 1_048_576, 1_792_022_400_000, false),
            zen("mimo-v2.6-flash-free", "MiMo-V2.6-Flash Free", true, false, 200_000, 1_790_035_200_000, false),
            zen("nemotron-3.5-lightning-free", "Nemotron 3.5 Lightning Free", false, false, 262_144, 1_786_406_400_000, false),
        ]
    }

    const DEEPSEEK: &str = "opencode/deepseek-v4.1-flash-free";

    #[test]
    fn opencode_elige_deepseek_flash() {
        let lista = opencode();
        let medido = medidas(&[(DEEPSEEK, 0.83), ("opencode/big-pickle", 2.62)]);
        assert_eq!(recomendado(&lista, &medido).as_deref(), Some(DEEPSEEK));

        // Sin medir: uno gratis que ve y usa herramientas; ni Big Pickle (solo texto, de 2025) ni uno beta.
        let sin = HashMap::new();
        assert_eq!(recomendado(&lista, &sin).as_deref(), Some(DEEPSEEK));
        let orden = ordenar(&lista, &sin);
        let mejor = &orden[0].modelo;
        assert!(mejor.imagenes == Some(true) && mejor.herramientas == Some(true) && !mejor.beta);
        let puesto = |id: &str| orden.iter().position(|v| v.modelo.id == id).unwrap();
        assert!(puesto("opencode/big-pickle") >= 5, "{orden:#?}");
        assert!(puesto("opencode/subq-savant-1.4-free") > puesto("opencode/muse-ember-1.1-free"), "la beta, detrás");
        assert!(orden.iter().all(|v| v.apto));

        let medir = a_medir(&lista, 3);
        assert_eq!(medir.len(), 3);
        assert_eq!(medir[0], DEEPSEEK);
        assert!(!medir.contains(&"opencode/big-pickle".to_string()));
    }

    #[test]
    fn una_medida_fallida_lo_saca() {
        let lista = opencode();
        let orden = ordenar(&lista, &medidas(&[(DEEPSEEK, f64::INFINITY)]));
        let ultimo = orden.last().unwrap();
        assert_eq!(ultimo.modelo.id, DEEPSEEK);
        assert!(!ultimo.apto);
        let otro = recomendado(&lista, &medidas(&[(DEEPSEEK, f64::INFINITY)])).unwrap();
        let otro = lista.iter().find(|m| m.id == otro).unwrap();
        assert!(otro.imagenes == Some(true) && !otro.beta, "{otro:?}");
        assert!(!ordenar(&lista, &medidas(&[(DEEPSEEK, f64::NAN)]))[0].modelo.id.contains("deepseek"));
    }

    #[test]
    fn claude_elige_sonnet() {
        assert_eq!(recomendado(&claude(), &HashMap::new()).as_deref(), Some("claude-sonnet-5-5"));
        let medido = medidas(&[("claude-haiku-5-5", 1.2), ("claude-sonnet-5-5", 1.8), ("claude-opus-5-5", 3.2)]);
        assert_eq!(recomendado(&claude(), &medido).as_deref(), Some("claude-sonnet-5-5"));
        assert_eq!(ordenar(&claude(), &medido).last().unwrap().modelo.id, "claude-opus-5-5");
        // Solo con mucha ventaja medida pasa Haiku delante.
        let lento = medidas(&[("claude-haiku-5-5", 1.0), ("claude-sonnet-5-5", 3.0)]);
        assert_eq!(recomendado(&claude(), &lento).as_deref(), Some("claude-haiku-5-5"));
        assert!(claude().iter().all(|m| m.costo_salida.is_none() && m.imagenes == Some(true) && m.nombre.starts_with("Claude ")));
    }

    /// Un modelo de OpenRouter: herramientas sí; precio en USD por millón.
    fn router(id: &str, imagen: bool, razona: bool, entrada: f64, salida: f64, lanzado_ms: u64) -> Modelo {
        Modelo {
            id: id.into(),
            nombre: id.into(),
            herramientas: Some(true),
            imagenes: Some(imagen),
            razona: Some(razona),
            costo_entrada: Some(entrada),
            costo_salida: Some(salida),
            contexto: Some(200_000),
            lanzado_ms: Some(lanzado_ms),
            beta: false,
        }
    }

    #[test]
    fn openrouter_elige_barato_rapido_y_que_ve() {
        let dia = 86_400_000;
        let hoy = 1_797_206_400_000;
        let lista = vec![
            router("anthropic/claude-opus-5-5", true, true, 15.0, 75.0, hoy),
            router("anthropic/claude-sonnet-5-5", true, true, 3.0, 15.0, hoy - 20 * dia),
            router("openai/gpt-5-mini", true, true, 0.25, 2.0, hoy - 120 * dia),
            router("openai/gpt-4.1-mini", true, false, 0.4, 1.6, hoy - 600 * dia),
            router("google/gemini-3-flash", true, true, 0.5, 3.0, hoy - 30 * dia),
            router("x-ai/grok-4-fast", true, true, 0.2, 0.5, hoy - 90 * dia),
            router("meta-llama/llama-3.2-3b-instruct", false, false, 0.02, 0.02, hoy - 400 * dia),
            router("qwen/qwen3-235b-a22b", false, true, 0.2, 0.6, hoy - 200 * dia),
            Modelo { herramientas: Some(false), ..router("openai/gpt-4o-mini-tts", false, false, 0.6, 12.0, hoy) },
        ];
        let elegido = recomendado(&lista, &HashMap::new()).unwrap();
        assert!(["openai/gpt-5-mini", "google/gemini-3-flash", "x-ai/grok-4-fast"].contains(&elegido.as_str()), "{elegido}");
        let orden = ordenar(&lista, &HashMap::new());
        let puesto = |id: &str| orden.iter().position(|v| v.modelo.id == id).unwrap();
        assert!(puesto("anthropic/claude-opus-5-5") > puesto("anthropic/claude-sonnet-5-5"));
        assert!(puesto("meta-llama/llama-3.2-3b-instruct") > puesto("anthropic/claude-opus-5-5"));
        assert!(puesto("openai/gpt-4.1-mini") > puesto("openai/gpt-5-mini"), "versión vieja de la misma familia");
        assert!(!orden.last().unwrap().apto);
    }

    #[test]
    fn groq_solo_con_ids() {
        let ids = ["llama-3.1-8b-instant", "llama-3.3-70b-versatile", "meta-llama/llama-4-scout-17b-16e-instruct", "whisper-large-v3", "qwen/qwen3-32b"];
        // Con «ve imágenes» deducido del nombre, como lo deja el lector de listas.
        let con_vista: Vec<Modelo> = ids.iter().map(|id| Modelo { imagenes: imagenes_por_nombre(id), ..m(id) }).collect();
        assert_eq!(recomendado(&con_vista, &HashMap::new()).as_deref(), Some("meta-llama/llama-4-scout-17b-16e-instruct"));
        // Sin ningún dato: uno mediano, nunca whisper ni los extremos.
        let pelados: Vec<Modelo> = ids.iter().map(|id| m(id)).collect();
        let elegido = recomendado(&pelados, &HashMap::new()).unwrap();
        assert!(["meta-llama/llama-4-scout-17b-16e-instruct", "qwen/qwen3-32b"].contains(&elegido.as_str()), "{elegido}");
        let orden = ordenar(&pelados, &HashMap::new());
        assert_eq!(orden.last().unwrap().modelo.id, "whisper-large-v3");
        assert!(!orden.last().unwrap().apto);
        assert!(!a_medir(&pelados, 10).contains(&"whisper-large-v3".to_string()));
    }

    #[test]
    fn no_aptos() {
        for id in [
            "text-embedding-3-small", "nomic-embed-text", "tts-1", "gpt-4o-mini-tts", "gpt-4o-transcribe", "whisper-1",
            "dall-e-3", "gpt-image-1", "imagen-4.0-generate", "flux-1.1-pro", "stable-diffusion-xl", "omni-moderation-latest",
            "llama-guard-4-12b", "rerank-v3.5", "mistral-ocr-latest", "gpt-4o-realtime-preview", "gpt-4o-search-preview",
            "gemini-2.0-flash-live-001",
        ] {
            assert!(!ordenar(&[m(id)], &HashMap::new())[0].apto, "{id}");
        }
        let sin_herramientas = Modelo { herramientas: Some(false), ..m("gpt-4.1-mini") };
        let poco_contexto = Modelo { contexto: Some(8_192), ..m("gpt-4.1-mini") };
        for x in [sin_herramientas, poco_contexto] {
            assert!(!ordenar(&[x.clone()], &HashMap::new())[0].apto, "{x:?}");
        }
        assert_eq!(recomendado(&[m("whisper-large-v3")], &HashMap::new()), None);
        for id in ["gemini-2.5-flash", "gpt-4.1-mini", "deepseek-chat", "llama3.2:latest", "mistral-small-latest"] {
            assert!(ordenar(&[m(id)], &HashMap::new())[0].apto, "{id}");
        }
    }

    #[test]
    fn tamanos_por_el_nombre() {
        let t = |id: &str| tamano(&palabras(id));
        assert_eq!(t("gpt-5-nano"), Tamano::Ligero);
        assert_eq!(t("gemini-2.5-flash-lite"), Tamano::Ligero);
        assert_eq!(t("llama-3.1-8b-instant"), Tamano::Ligero);
        assert_eq!(t("gemini-2.5-flash"), Tamano::Rapido, "«mini» no se busca dentro de «gemini»");
        assert_eq!(t("claude-haiku-5-5"), Tamano::Rapido);
        assert_eq!(t("glm-4.5-air"), Tamano::Rapido);
        assert_eq!(t("claude-sonnet-5-5"), Tamano::Medio);
        assert_eq!(t("qwen/qwen3-32b"), Tamano::Medio);
        assert_eq!(t("minimax-m2"), Tamano::Medio);
        assert_eq!(t("claude-opus-5-5"), Tamano::Grande);
        assert_eq!(t("deepseek-reasoner"), Tamano::Grande);
        assert_eq!(t("llama-3.3-70b-versatile"), Tamano::Grande);
        assert_eq!(t("gpt-oss-120b"), Tamano::Grande);
    }

    #[test]
    fn familias_y_versiones() {
        let v = |id: &str| familia_y_version(id);
        assert_eq!(v("gpt-4.1-mini"), Version { familia: "gpt-mini".into(), numeros: vec![4, 1], fecha: 0 });
        assert_eq!(v("openai/gpt-4o-mini").familia, "gpt-mini");
        assert_eq!(v("claude-3-5-haiku-20241022"), Version { familia: "claude-haiku".into(), numeros: vec![3, 5], fecha: 20241022 });
        assert_eq!(v("claude-haiku-4-5").numeros, [4, 5]);
        assert_eq!(v("opencode/deepseek-v4.1-flash-free"), Version { familia: "deepseek-flash".into(), numeros: vec![4, 1], fecha: 0 });
        assert_eq!(v("qwen/qwen3-32b"), Version { familia: "qwen-32b".into(), numeros: vec![3], fecha: 0 });
        assert_eq!(v("gpt-4o-2024-08-06").fecha, 20240806);
        assert!(v("claude-haiku-4-5").mas_nueva_que(&v("claude-3-5-haiku-20241022")));
        assert!(v("gpt-4.1-mini").mas_nueva_que(&v("gpt-4o-mini")));
        assert!(!v("gpt-4.1-mini").mas_nueva_que(&v("gpt-4.1-nano")), "otra familia");
        assert!(!v("gemini-2.5-flash").mas_nueva_que(&v("gemini-2.5-flash-preview-05-20")), "la fecha solo desempata si ambos la traen");
        // A igualdad de todo lo demás, gana la versión más alta.
        let lista = [m("gemini-2.0-flash"), m("gemini-2.5-flash")];
        assert_eq!(recomendado(&lista, &HashMap::new()).as_deref(), Some("gemini-2.5-flash"));
    }

    #[test]
    fn vista_y_beta_por_el_nombre() {
        for id in ["meta-llama/llama-4-scout-17b-16e-instruct", "gpt-4.1-mini", "gpt-4o", "gemini-2.5-flash", "claude-haiku-4-5", "qwen2.5-vl-72b", "pixtral-12b", "llava:13b", "o4-mini", "grok-4"] {
            assert_eq!(imagenes_por_nombre(id), Some(true), "{id}");
        }
        for id in ["llama-3.3-70b-versatile", "qwen/qwen3-32b", "deepseek-chat", "o3-mini", "gpt-oss-120b", "mistral-small-latest"] {
            assert_eq!(imagenes_por_nombre(id), None, "{id}");
        }
        assert!(beta_por_nombre("gemini-2.5-flash-preview-05-20") && beta_por_nombre("compound-beta") && beta_por_nombre("gemini-exp-1206"));
        assert!(!beta_por_nombre("gpt-4.1-mini") && !beta_por_nombre("deepseek-v4.1-flash-free"));
    }

    #[test]
    fn rapidez_y_precio() {
        assert_eq!(rapidez_medida(0.5), 2.5);
        assert_eq!(rapidez_medida(2.0), 1.0);
        assert_eq!(rapidez_medida(4.0), -3.0);
        assert_eq!(rapidez_medida(9.0), -3.0);
        assert!(rapidez_medida(1.5) > rapidez_medida(1.8));
        assert_eq!(por_precio(Some(0.0)), 0.5);
        assert_eq!(por_precio(Some(8.0)), 0.0);
        assert_eq!(por_precio(Some(15.0)), -1.0);
        assert_eq!(por_precio(Some(75.0)), -2.5);
        assert_eq!(por_precio(None), 0.0);
    }

    #[test]
    fn se_guarda_y_se_lee() {
        let m = &opencode()[1];
        let texto = serde_json::to_string(m).unwrap();
        assert_eq!(&serde_json::from_str::<Modelo>(&texto).unwrap(), m);
        assert_eq!(serde_json::from_str::<Modelo>(r#"{"id":"x"}"#).unwrap().id, "x");
    }
}
