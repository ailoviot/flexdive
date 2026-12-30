//! El ratón y el teclado: por X11 (`enigo`) o, en GNOME con Wayland, por su extensión.

use std::thread::sleep;
use std::time::Duration;

use anyhow::{Result, anyhow};
use enigo::{Axis, Button, Coordinate, Direction, Enigo, InputError, InputResult, Key, Keyboard, Mouse, Settings};
use plataforma::gnome::{Gnome, gnome};

/// Cuántas letras se escriben de una vez, entre freno y freno.
pub const TRAMO: usize = 200;

pub enum Entrada {
    X(Box<Enigo>),
    Gnome(&'static Gnome),
}

pub fn escribir(e: &mut Entrada, texto: &str) -> InputResult<()> {
    e.text(texto)
}

pub fn tomar() -> Result<Entrada> {
    if let Some(g) = gnome() {
        return Ok(Entrada::Gnome(g));
    }
    let e = Enigo::new(&Settings::default()).map_err(|e| anyhow!("no pude tomar el teclado y el ratón: {e}"))?;
    Ok(Entrada::X(Box::new(e)))
}

fn hecho(r: Result<()>) -> InputResult<()> {
    r.map_err(|_| InputError::Simulate("el escritorio no dejó usar el ratón o el teclado"))
}

/// El símbolo de X11 de una tecla.
fn simbolo(k: Key) -> Option<u32> {
    Some(match k {
        Key::Unicode(c) => match u32::from(c.to_ascii_lowercase()) {
            latino @ 0x20..=0xff => latino,
            otro => 0x0100_0000 + otro,
        },
        Key::Space => 0x20,
        Key::Backspace => 0xff08,
        Key::Tab => 0xff09,
        Key::Return => 0xff0d,
        Key::Escape => 0xff1b,
        Key::Home => 0xff50,
        Key::LeftArrow => 0xff51,
        Key::UpArrow => 0xff52,
        Key::RightArrow => 0xff53,
        Key::DownArrow => 0xff54,
        Key::PageUp => 0xff55,
        Key::PageDown => 0xff56,
        Key::End => 0xff57,
        Key::F1 => 0xffbe,
        Key::F2 => 0xffbf,
        Key::F3 => 0xffc0,
        Key::F4 => 0xffc1,
        Key::F5 => 0xffc2,
        Key::F6 => 0xffc3,
        Key::F7 => 0xffc4,
        Key::F8 => 0xffc5,
        Key::F9 => 0xffc6,
        Key::F10 => 0xffc7,
        Key::F11 => 0xffc8,
        Key::F12 => 0xffc9,
        Key::Shift => 0xffe1,
        Key::Control => 0xffe3,
        Key::Alt => 0xffe9,
        Key::Meta => 0xffeb,
        Key::Delete => 0xffff,
        Key::VolumeDown => 0x1008_ff11,
        Key::VolumeMute => 0x1008_ff12,
        Key::VolumeUp => 0x1008_ff13,
        Key::MediaPlayPause => 0x1008_ff14,
        _ => return None,
    })
}

fn con(d: Direction, mut f: impl FnMut(bool) -> Result<()>) -> InputResult<()> {
    let (abajo, arriba) = (d != Direction::Release, d != Direction::Press);
    hecho(if abajo { f(true) } else { Ok(()) })?;
    hecho(if arriba { f(false) } else { Ok(()) })
}

impl Keyboard for Entrada {
    fn fast_text(&mut self, texto: &str) -> InputResult<Option<()>> {
        match self {
            Entrada::X(e) => e.fast_text(texto),
            Entrada::Gnome(_) => self.text(texto).map(Some),
        }
    }

    fn text(&mut self, texto: &str) -> InputResult<()> {
        let g = match self {
            Entrada::X(e) => return e.text(texto),
            Entrada::Gnome(g) => *g,
        };
        // Los saltos y tabuladores son teclas (envían, cambian de campo). Lo escrito llega por otro camino, más corto: tras
        // una tecla se espera a que esta llegue primero.
        let mut resto = texto;
        while !resto.is_empty() {
            let fin = resto.find(['\n', '\t']).unwrap_or(resto.len());
            let (tramo, sigue) = resto.split_at(fin);
            let tramo = tramo.trim_end_matches('\r');
            if !tramo.is_empty() {
                hecho(g.escribir(tramo))?;
            }
            let Some(tecla) = sigue.chars().next() else { break };
            self.key(if tecla == '\n' { Key::Return } else { Key::Tab }, Direction::Click)?;
            sleep(Duration::from_millis(15));
            resto = &sigue[1..];
        }
        Ok(())
    }

    fn key(&mut self, tecla: Key, d: Direction) -> InputResult<()> {
        match self {
            Entrada::X(e) => e.key(tecla, d),
            Entrada::Gnome(g) => {
                let s = simbolo(tecla).ok_or(InputError::InvalidInput("esa tecla no la conozco"))?;
                con(d, |abajo| g.tecla(s, abajo))
            }
        }
    }

    fn raw(&mut self, codigo: u16, d: Direction) -> InputResult<()> {
        match self {
            Entrada::X(e) => e.raw(codigo, d),
            Entrada::Gnome(_) => Err(InputError::InvalidInput("aquí las teclas van por su símbolo")),
        }
    }
}

impl Mouse for Entrada {
    fn button(&mut self, b: Button, d: Direction) -> InputResult<()> {
        match self {
            Entrada::X(e) => e.button(b, d),
            Entrada::Gnome(g) => {
                let cual = match b {
                    Button::Left => 1,
                    Button::Middle => 2,
                    Button::Right => 3,
                    _ => return Err(InputError::InvalidInput("ese botón no lo conozco")),
                };
                con(d, |abajo| g.boton(cual, abajo))
            }
        }
    }

    fn move_mouse(&mut self, x: i32, y: i32, c: Coordinate) -> InputResult<()> {
        match self {
            Entrada::X(e) => e.move_mouse(x, y, c),
            Entrada::Gnome(g) => {
                let (x0, y0) = if c == Coordinate::Rel { g.puntero().unwrap_or_default() } else { (0, 0) };
                hecho(g.mover(x0 + x, y0 + y))
            }
        }
    }

    fn scroll(&mut self, pasos: i32, eje: Axis) -> InputResult<()> {
        match self {
            Entrada::X(e) => e.scroll(pasos, eje),
            Entrada::Gnome(g) => hecho(if eje == Axis::Horizontal { g.rueda(pasos, 0) } else { g.rueda(0, pasos) }),
        }
    }

    fn main_display(&self) -> InputResult<(i32, i32)> {
        match self {
            Entrada::X(e) => e.main_display(),
            Entrada::Gnome(g) => g.marco().map(|(_, _, w, h)| (w, h)).map_err(|_| InputError::Simulate("sin pantalla")),
        }
    }

    fn location(&self) -> InputResult<(i32, i32)> {
        match self {
            Entrada::X(e) => e.location(),
            Entrada::Gnome(g) => g.puntero().ok_or(InputError::Simulate("sin puntero")),
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn simbolos() {
        let casos = [(Key::Unicode('C'), 0x63), (Key::Unicode('ñ'), 0xf1), (Key::Unicode('你'), 0x0100_4f60), (Key::Delete, 0xffff), (Key::F12, 0xffc9)];
        for (k, s) in casos {
            assert_eq!(simbolo(k), Some(s), "{k:?}");
        }
    }
}
