//! Quién sigue cuando un modelo se queda sin cupo o no contesta: la misma orden pasa al siguiente que ya tienes, sin que hagas nada.
//!
//! - Solo entre lo que no cobra por uso: tus suscripciones (Claude, ChatGPT, Gemini…) y los modelos gratis de
//!   OpenCode. Un servicio con clave (`api`) nunca se elige solo: gastaría tu dinero sin preguntar.
//! - El que se agotó descansa `DESCANSO_MS`; después se vuelve al tuyo. Si aún no tiene cupo, contesta en medio
//!   segundo que no y se releva otra vez.
//! - Lo ya hecho no se repite: el que sigue recibe la lista (`retomar`) y mira la pantalla.
//!
//! Puro: sin reloj ni procesos. La app dice qué hay instalado y qué hora es.

use std::collections::HashMap;

use crate::agentes::{self, AGENTES, CLAUDE};
use crate::ajustes::{modelo_elegido_mut, origen};
use crate::config::Cerebro;

/// Cuánto descansa un modelo sin cupo antes de volver a probarlo.
pub const DESCANSO_MS: u64 = 30 * 60 * 1000;
/// Cuánto descansa uno que se quedó mudo: suele ser un mal rato del servicio, no falta de cupo.
pub const DESCANSO_MUDO_MS: u64 = 3 * 60 * 1000;
/// Lo hecho que se le cuenta al que sigue (lo último es lo que importa).
const MAX_HECHAS: usize = 12;

const OPENCODE: &str = "opencode";

/// Cuánto se espera callado a un modelo antes de pasarle la orden a otro. Los gratis de OpenCode comparten fila y a veces
/// se quedan mudos (41 s el 23-12 y 40 s el 24-12, cuando lo normal son 2 a 5). Con la tarea empezada, el doble: ahí
/// puede estar preparando un plan largo.
pub fn paciencia_ms(c: &Cerebro, empezada: bool) -> u64 {
    let base = if c.tipo.trim() == OPENCODE { 8_000 } else { 20_000 };
    if empezada { base * 2 } else { base }
}

/// ¿El fallo es por falta de cupo? («Free usage limit reached», «You've hit your limit», «429»…). Solo se pregunta
/// por mensajes de error, nunca por respuestas.
pub fn es_cupo_agotado(motivo: &str) -> bool {
    let m = motivo.to_lowercase();
    let frases = [
        "usage limit", "limit reached", "hit your limit", "rate limit", "rate_limit", "too many requests", "quota", "insufficient credit",
        "insufficient_quota", "insufficient balance", "resource_exhausted", "out of credits",
    ];
    frases.iter().any(|p| m.contains(p)) || m.split(|c: char| !c.is_ascii_alphanumeric()).any(|p| p == "429")
}

/// Los modelos que descansan, por servicio (`ajustes::origen`), y hasta cuándo.
#[derive(Clone, Debug, Default)]
pub struct Relevo {
    descansan: HashMap<String, u64>,
}

impl Relevo {
    /// Este servicio no puede seguir ahora.
    pub fn agotar(&mut self, c: &Cerebro, ahora_ms: u64) {
        self.descansar(c, ahora_ms, DESCANSO_MS);
    }

    /// Que descanse `ms`.
    pub fn descansar(&mut self, c: &Cerebro, ahora_ms: u64, ms: u64) {
        self.descansan.insert(origen(c), ahora_ms.saturating_add(ms));
    }

    pub fn descansa(&self, c: &Cerebro, ahora_ms: u64) -> bool {
        self.descansan.get(&origen(c)).is_some_and(|hasta| ahora_ms < *hasta)
    }

    /// Cambiaste algo en los ajustes: se empieza de cero.
    pub fn olvidar(&mut self) {
        self.descansan.clear();
    }

    /// El que toca ahora: el tuyo si puede; si no, el primero disponible que no descanse. `None`: no queda ninguno.
    pub fn vigente(&self, elegido: &Cerebro, disponibles: &[&str], ahora_ms: u64) -> Option<Cerebro> {
        if !self.descansa(elegido, ahora_ms) {
            return Some(elegido.clone());
        }
        AGENTES
            .iter()
            .map(|a| a.id)
            .chain([OPENCODE])
            .filter(|id| disponibles.contains(id))
            .map(|id| con_tipo(elegido, id))
            .find(|c| !self.descansa(c, ahora_ms))
    }
}

/// La misma configuración con otro servicio. El modelo es el que tengas elegido en él y el esfuerzo, el rápido.
fn con_tipo(c: &Cerebro, tipo: &str) -> Cerebro {
    let mut nuevo = c.clone();
    nuevo.tipo = tipo.to_string();
    // «Más cuidadoso» lo elegiste para el otro modelo: aquí lo que importa es no hacerte esperar.
    nuevo.esfuerzo = String::new();
    if tipo == CLAUDE && !modelo_elegido_mut(&mut nuevo).starts_with("claude-") {
        modelo_elegido_mut(&mut nuevo).clear();
    }
    nuevo
}

/// Cómo se le llama a quien piensa, para decírselo a la persona («Claude», «Gemini», «OpenCode»).
pub fn nombre(c: &Cerebro) -> String {
    match c.tipo.trim() {
        "" => AGENTES[0].nombre.to_string(),
        OPENCODE => "OpenCode".to_string(),
        "api" => crate::ajustes::modelo_vigente(c),
        t => agentes::buscar(t).map_or(t, |a| a.nombre).to_string(),
    }
}

/// La orden para el que sigue. Si el anterior alcanzó a hacer algo, va la lista para que no lo repita.
pub fn retomar(orden: &str, hechas: &[String]) -> String {
    if hechas.is_empty() {
        return orden.to_string();
    }
    let ultimas = &hechas[hechas.len().saturating_sub(MAX_HECHAS)..];
    format!(
        "[Sigues una tarea a medias. Ya se hizo, en orden: {}. No lo repitas: mira la captura y continúa desde ahí. Si \
         ya está cumplida, dilo.]\n{orden}",
        ultimas.join("; ")
    )
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn opencode() -> Cerebro {
        Cerebro { tipo: OPENCODE.into(), esfuerzo: "high".into(), modelo: "claude-sonnet-5-5".into(), ..Cerebro::default() }
    }

    #[test]
    fn pasa_al_siguiente_y_luego_vuelve_al_tuyo() {
        let (mut r, mio, hay) = (Relevo::default(), opencode(), [OPENCODE, CLAUDE, "antigravity-acp"]);
        assert_eq!(r.vigente(&mio, &hay, 0).unwrap(), mio);
        r.agotar(&mio, 0);
        let claude = r.vigente(&mio, &hay, 1).unwrap();
        assert_eq!((claude.tipo.as_str(), claude.modelo.as_str(), claude.esfuerzo.as_str()), (CLAUDE, "claude-sonnet-5-5", ""));
        r.agotar(&claude, 1);
        assert_eq!(r.vigente(&mio, &hay, 2).unwrap().tipo, "antigravity-acp");
        assert_eq!(r.vigente(&mio, &hay, DESCANSO_MS).unwrap(), mio, "al rato, el tuyo");
        r.olvidar();
        assert_eq!(r.vigente(&mio, &hay, 3).unwrap(), mio);
    }

    #[test]
    fn al_gratis_se_le_espera_menos() {
        let claude = Cerebro { tipo: CLAUDE.into(), ..Cerebro::default() };
        assert!(paciencia_ms(&opencode(), false) < paciencia_ms(&opencode(), true));
        assert!(paciencia_ms(&opencode(), true) < paciencia_ms(&claude, true));
    }

    #[test]
    fn nunca_elige_solo_uno_que_cobra() {
        let mut r = Relevo::default();
        let mio = opencode();
        r.agotar(&mio, 0);
        assert_eq!(r.vigente(&mio, &[OPENCODE, "api", "acp"], 1), None);
        let de_pago = Cerebro { tipo: "api".into(), api_url: "https://x.test/v1".into(), ..Cerebro::default() };
        r.agotar(&de_pago, 0);
        assert_eq!(r.vigente(&de_pago, &[CLAUDE], 1).unwrap().tipo, CLAUDE, "del de pago sí se sale");
    }

    #[test]
    fn reconoce_los_avisos_de_cupo() {
        for m in ["Free usage limit reached. Connect a provider", "You've hit your limit · resets 3pm", "HTTP 429: slow down", "You exceeded your current quota", "RESOURCE_EXHAUSTED"] {
            assert!(es_cupo_agotado(m), "{m}");
        }
        for m in ["Authentication required", "no encontré claude", "error 14290 en la línea 3", "model not found"] {
            assert!(!es_cupo_agotado(m), "{m}");
        }
    }

    #[test]
    fn lo_hecho_viaja_y_la_orden_queda_al_final() {
        assert_eq!(retomar("abre Paint", &[]), "abre Paint");
        let hechas: Vec<String> = (1..=20).map(|i| format!("paso {i}")).collect();
        let t = retomar("abre Paint", &hechas);
        assert!(t.ends_with("\nabre Paint") && t.contains("paso 20") && !t.contains("paso 8;"), "{t}");
    }
}
