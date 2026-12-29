//! Con `arboard`: X11, Wayland (por XWayland) y macOS. En X11 lo copiado lo sirve el programa que copió: por eso queda abierto.

use std::sync::{Mutex, MutexGuard, OnceLock};

use anyhow::{Result, anyhow};
use arboard::Clipboard;

use crate::sin_hacer;

struct Portapapeles(Option<Clipboard>);

fn abierto() -> Option<MutexGuard<'static, Portapapeles>> {
    static P: OnceLock<Mutex<Portapapeles>> = OnceLock::new();
    let mut p = P.get_or_init(|| Mutex::new(Portapapeles(None))).lock().ok()?;
    if p.0.is_none() {
        p.0 = Clipboard::new().ok();
    }
    p.0.is_some().then_some(p)
}

fn con<T>(f: impl FnOnce(&mut Clipboard) -> Result<T, arboard::Error>) -> Result<T> {
    let mut p = abierto().ok_or_else(|| anyhow!("no pude abrir el portapapeles"))?;
    let c = p.0.as_mut().ok_or_else(|| anyhow!("no pude abrir el portapapeles"))?;
    f(c).map_err(|e| anyhow!("{e}"))
}

/// Aquí el sistema no lleva la cuenta: vale un resumen de lo copiado, que cambia con ello.
pub fn cambios() -> u32 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    texto().hash(&mut h);
    h.finish() as u32
}

pub fn texto() -> Option<String> {
    con(|c| c.get_text()).ok()
}

pub fn poner(texto: &str) -> bool {
    con(|c| c.set_text(texto)).is_ok()
}

/// Pegar imágenes solo lo usa el dibujo en Paint, que aquí no existe.
pub struct Prestado;

impl Prestado {
    pub fn tomar() -> Result<Self> {
        Err(sin_hacer("pegar imágenes"))
    }

    pub fn poner_imagen(&mut self, _ancho: usize, _alto: usize, _px: &[[u8; 4]], _png: Vec<u8>) -> Result<()> {
        Err(sin_hacer("pegar imágenes"))
    }
}
