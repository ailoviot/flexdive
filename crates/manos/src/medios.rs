//! Lo que suena en el PC (Chrome, Spotify, el reproductor del sistema…) y cómo controlarlo,
//! con los controles multimedia del sistema: no hace falta ver la pantalla ni hacer clic.

use anyhow::{Result, anyhow};
use enigo::{Direction, Key, Keyboard};

use crate::so::medios as so;

#[derive(Clone, Debug, PartialEq)]
pub struct Medio {
    pub app: String,
    pub titulo: String,
    pub artista: String,
    pub sonando: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccionMedio {
    Pausar,
    Reproducir,
    Siguiente,
    Anterior,
}

impl AccionMedio {
    pub fn desde_nombre(nombre: &str) -> Option<AccionMedio> {
        match nombre.trim().to_lowercase().as_str() {
            "pausar" | "pausa" | "pause" => Some(AccionMedio::Pausar),
            "reproducir" | "play" | "continuar" | "reanudar" => Some(AccionMedio::Reproducir),
            "siguiente" | "next" => Some(AccionMedio::Siguiente),
            "anterior" | "previous" => Some(AccionMedio::Anterior),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Volumen {
    Subir,
    Bajar,
    Silenciar,
}

/// Nombre legible del programa a partir de su identificador.
pub fn nombre_app(id: &str) -> String {
    let m = id.to_lowercase();
    let conocidos = [("chrome", "Chrome"), ("msedge", "Edge"), ("spotify", "Spotify"), ("firefox", "Firefox"), ("308046b0af4a39cb", "Firefox"), ("zunemusic", "Reproductor multimedia"), ("vlc", "VLC"), ("brave", "Brave"), ("opera", "Opera")];
    conocidos.iter().find(|(k, _)| m.contains(k)).map_or_else(|| id.trim_end_matches(".exe").to_string(), |(_, n)| n.to_string())
}

pub fn listar() -> Result<Vec<Medio>> {
    so::listar()
}

/// Aplica la acción. Devuelve cuántas fuentes respondieron (0 = no había nada a qué aplicarla).
pub fn controlar(accion: AccionMedio, filtro: Option<&str>) -> Result<usize> {
    let hechas = so::controlar(accion, filtro)?;
    crate::sistema::anotar("MEDIOS", &format!("{accion:?} → {hechas}"));
    Ok(hechas)
}

/// A qué segundo ir: dentro de lo que dura (si se sabe) y nunca antes del principio.
pub(crate) fn segundo_destino(ahora: f64, salto: i32, dura: f64) -> f64 {
    let s = (ahora + f64::from(salto)).max(0.0);
    if dura > 0.0 { s.min((dura - 1.0).max(0.0)) } else { s }
}

/// Adelanta (o atrasa, en negativo) lo que suena, sin ver la pantalla ni tocar el teclado. `false`: no hay nada
/// sonando o ese programa no deja mover el tiempo.
pub fn saltar(segundos: i32) -> Result<bool> {
    let ok = so::saltar(segundos)?;
    if ok {
        crate::sistema::anotar("MEDIOS", &format!("saltar {segundos} s"));
    }
    Ok(ok)
}

/// Teclas de volumen del sistema (como las del teclado multimedia).
pub fn volumen(v: Volumen, veces: u32) -> Result<()> {
    let mut e = crate::so::entrada::tomar()?;
    let tecla = match v {
        Volumen::Subir => Key::VolumeUp,
        Volumen::Bajar => Key::VolumeDown,
        Volumen::Silenciar => Key::VolumeMute,
    };
    let veces = if v == Volumen::Silenciar { 1 } else { veces.clamp(1, 25) };
    for _ in 0..veces {
        e.key(tecla, Direction::Click).map_err(|e| anyhow!("{e}"))?;
    }
    crate::sistema::anotar("VOLUMEN", &format!("{v:?} ×{veces}"));
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn nombres_de_programas() {
        assert_eq!(nombre_app("Chrome"), "Chrome");
        assert_eq!(nombre_app("Spotify.exe"), "Spotify");
        assert_eq!(nombre_app("MSEdge"), "Edge");
        assert_eq!(nombre_app("Otro.exe"), "Otro");
    }

    #[test]
    fn saltar_no_se_sale_del_video() {
        assert_eq!(segundo_destino(100.0, 30, 600.0), 130.0);
        assert_eq!(segundo_destino(5.0, -30, 600.0), 0.0);
        assert_eq!(segundo_destino(590.0, 30, 600.0), 599.0);
    }

    #[test]
    fn acciones_por_nombre() {
        assert_eq!(AccionMedio::desde_nombre("Pausar"), Some(AccionMedio::Pausar));
        assert_eq!(AccionMedio::desde_nombre("next"), Some(AccionMedio::Siguiente));
        assert_eq!(AccionMedio::desde_nombre("bailar"), None);
    }
}
