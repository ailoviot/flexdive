//! Atajo global de teclado ("ctrl+alt+espacio") para llamar a flexDive desde cualquier programa.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Atajo {
    pub ctrl: bool,
    pub alt: bool,
    pub mayus: bool,
    pub win: bool,
    pub tecla: Tecla,
    /// Cómo se muestra: "Ctrl + Alt + Espacio".
    pub texto: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tecla {
    Espacio,
    Enter,
    /// Una letra (en mayúscula) o un número.
    Caracter(char),
    F(u8),
}

/// Lee "ctrl+alt+espacio", "Ctrl + Shift + K" o "win+alt+f9".
pub fn parsear(texto: &str) -> Result<Atajo, String> {
    let (mut ctrl, mut alt, mut mayus, mut win) = (false, false, false, false);
    let mut tecla = None;
    let mut nombres = Vec::new();
    for parte in texto.split('+').map(|p| p.trim().to_lowercase()).filter(|p| !p.is_empty()) {
        let modificador = match parte.as_str() {
            "ctrl" | "control" => Some((&mut ctrl, "Ctrl")),
            "alt" => Some((&mut alt, "Alt")),
            "shift" | "mayus" | "mayús" => Some((&mut mayus, "Mayús")),
            "win" | "windows" => Some((&mut win, "Win")),
            _ => None,
        };
        if let Some((puesto, nombre)) = modificador {
            *puesto = true;
            nombres.push(nombre.to_string());
            continue;
        }
        if tecla.is_some() {
            return Err(format!("el atajo «{texto}» tiene más de una tecla normal"));
        }
        let (t, nombre) = match parte.as_str() {
            "espacio" | "space" => (Tecla::Espacio, "Espacio".to_string()),
            "enter" | "intro" => (Tecla::Enter, "Enter".to_string()),
            p if p.len() == 1 && p.chars().all(|c| c.is_ascii_alphanumeric()) => {
                let c = p.chars().next().unwrap_or('a').to_ascii_uppercase();
                (Tecla::Caracter(c), c.to_string())
            }
            p => match p.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
                Some(n) if (1..=12).contains(&n) => (Tecla::F(n), format!("F{n}")),
                _ => return Err(format!("no conozco la tecla «{parte}» del atajo")),
            },
        };
        tecla = Some(t);
        nombres.push(nombre);
    }
    let tecla = tecla.ok_or_else(|| format!("al atajo «{texto}» le falta la tecla"))?;
    if !(ctrl || alt || mayus || win) {
        return Err("el atajo necesita Ctrl, Alt, Mayús o Win para no estorbar al escribir".into());
    }
    Ok(Atajo { ctrl, alt, mayus, win, tecla, texto: nombres.join(" + ") })
}

/// Si el atajo elegido ya lo usa otro programa, se prueban estos (en orden) y se queda el primero libre.
pub const ALTERNATIVAS: [&str; 4] = ["ctrl+alt+espacio", "ctrl+alt+n", "ctrl+alt+j", "ctrl+shift+alt+espacio"];

/// Un atajo registrado; al soltarlo queda libre para otro programa (o para el atajo nuevo).
pub use crate::so::atajo::Registrado;

/// Por qué no se pudo registrar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SinAtajo {
    /// Lo tiene otro programa: vale probar con otro.
    Ocupado(String),
    /// Este escritorio no deja, sea cual sea el atajo.
    #[cfg_attr(windows, allow(dead_code))]
    NoSePuede(String),
}

/// Registra el atajo y llama `al_pulsar`, desde otro hilo, cada vez que se pulsa.
pub fn registrar(atajo: &Atajo, al_pulsar: impl Fn() + Send + 'static) -> Result<Registrado, SinAtajo> {
    crate::so::atajo::registrar(atajo, al_pulsar)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn atajos_validos() {
        let a = parsear("ctrl+alt+espacio").unwrap();
        assert_eq!((a.ctrl, a.alt, a.mayus, a.win, a.tecla), (true, true, false, false, Tecla::Espacio));
        assert_eq!(a.texto, "Ctrl + Alt + Espacio");
        assert_eq!(parsear("Win + Shift + K").unwrap().tecla, Tecla::Caracter('K'));
        assert_eq!(parsear("alt+f9").unwrap().tecla, Tecla::F(9));
    }

    #[test]
    fn atajos_invalidos() {
        assert!(parsear("espacio").is_err());
        assert!(parsear("ctrl+a+b").is_err());
        assert!(parsear("ctrl+alt").is_err());
        assert!(parsear("ctrl+teletransporte").is_err());
    }
}
