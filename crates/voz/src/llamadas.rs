//! ¿Está la persona en una llamada? Se mira qué programas tienen abierto el micrófono ahora mismo (lo dice
//! el sistema): si es uno de llamadas o un navegador, está hablando con alguien.

const DE_LLAMADAS: &[&str] = &[
    "teams", "zoom", "discord", "skype", "webex", "slack", "whatsapp", "telegram", "msedge", "chrome", "chromium", "firefox", "brave", "opera",
    // En Mac: FaceTime y Safari graban con un programa aparte del sistema.
    "facetime", "avconference", "safari", "webkit",
];

/// El programa de llamadas que tiene abierto el micrófono, si hay alguno. (Tarda unos milisegundos: en otro hilo.)
pub fn en_llamada() -> Option<String> {
    usando_microfono().into_iter().find(|p| {
        let p = p.to_lowercase();
        DE_LLAMADAS.iter().any(|d| p.contains(d))
    })
}

/// Los programas que están grabando del micrófono («chrome.exe»).
pub fn usando_microfono() -> Vec<String> {
    crate::so::llamadas::usando_microfono()
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn se_sabe_quien_graba() {
        // Depende del PC: solo que no falle (con `--nocapture` se ve quién).
        let t = std::time::Instant::now();
        println!("grabando: {:?} · llamada: {:?} · {} ms", super::usando_microfono(), super::en_llamada(), t.elapsed().as_millis());
    }
}
