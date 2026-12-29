use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;

use plataforma::gnome::gnome;
use plataforma::x11::x11rb::connection::Connection as _;
use plataforma::x11::x11rb::errors::ReplyError;
use plataforma::x11::x11rb::protocol::Event;
use plataforma::x11::x11rb::protocol::xkb::{self, ConnectionExt as _};
use plataforma::x11::x11rb::protocol::xproto::{ClientMessageEvent, ConnectionExt as _, EventMask, GrabMode, ModMask, Window};
use plataforma::x11::{Teclas, X11, es_wayland};

use crate::atajo::{Atajo, SinAtajo, Tecla};

/// Quien espera el atajo, y su buzón para decirle que pare.
pub enum Registrado {
    X { x: Arc<X11>, buzon: Window },
    /// El turno del que escucha: al soltarlo cambia, y su hilo ya no avisa.
    Gnome,
}

/// Cada atajo nuevo en GNOME deja sin turno al anterior.
static TURNO: AtomicU32 = AtomicU32::new(0);

impl Registrado {
    pub fn soltar(&self) {
        let Registrado::X { x, buzon } = self else {
            TURNO.fetch_add(1, Ordering::SeqCst);
            let _ = gnome().map(|g| g.atajo(""));
            return;
        };
        let m = ClientMessageEvent::new(32, *buzon, x.at._FLEXDIVE_FIN, [0; 5]);
        let _ = x.c.send_event(false, *buzon, EventMask::NO_EVENT, m);
        let _ = x.c.flush();
    }
}

fn modificadores(a: &Atajo) -> ModMask {
    [(a.ctrl, ModMask::CONTROL), (a.alt, ModMask::M1), (a.mayus, ModMask::SHIFT), (a.win, ModMask::M4)]
        .into_iter()
        .filter(|(si, _)| *si)
        .fold(ModMask::from(0u16), |todos, (_, m)| todos | m)
}

/// El símbolo de X11.
fn simbolo(t: Tecla) -> u32 {
    match t {
        Tecla::Espacio => 0x20,
        Tecla::Enter => 0xff0d,
        Tecla::Caracter(c) => c.to_ascii_lowercase().into(),
        Tecla::F(n) => 0xffbe + u32::from(n) - 1,
    }
}

/// Como lo escribe GNOME: «<Control><Alt>space».
fn acelerador(a: &Atajo) -> String {
    let modificadores = [(a.ctrl, "<Control>"), (a.alt, "<Alt>"), (a.mayus, "<Shift>"), (a.win, "<Super>")];
    let tecla = match a.tecla {
        Tecla::Espacio => "space".into(),
        Tecla::Enter => "Return".into(),
        Tecla::Caracter(c) => c.to_ascii_lowercase().to_string(),
        Tecla::F(n) => format!("F{n}"),
    };
    modificadores.iter().filter(|(si, _)| *si).map(|(_, m)| *m).collect::<String>() + &tecla
}

/// Bloq Mayús y Bloq Num puestos no pueden apagar el atajo.
const CON_BLOQUEOS: [u16; 4] = [0, 0x02, 0x10, 0x12];

fn tomar(x: &X11, tecla: u8, m: ModMask) -> Result<(), ReplyError> {
    for b in CON_BLOQUEOS {
        let m = ModMask::from(u16::from(m) | b);
        if let Err(e) = x.c.grab_key(false, x.raiz, m, tecla, GrabMode::ASYNC, GrabMode::ASYNC)?.check() {
            let _ = x.c.ungrab_key(tecla, x.raiz, ModMask::ANY)?.check();
            return Err(e);
        }
    }
    Ok(())
}

pub fn registrar(atajo: &Atajo, al_pulsar: impl Fn() + Send + 'static) -> Result<Registrado, SinAtajo> {
    if let Some(g) = gnome() {
        match g.atajo(&acelerador(atajo)) {
            Ok(true) => {}
            Ok(false) => return Err(SinAtajo::Ocupado("lo usa GNOME u otra extensión".into())),
            Err(e) => return Err(SinAtajo::NoSePuede(format!("{e:#}"))),
        }
        let turno = TURNO.fetch_add(1, Ordering::SeqCst) + 1;
        thread::spawn(move || {
            let _ = g.escuchar("AtajoPulsado", |_| {
                let sigue = TURNO.load(Ordering::SeqCst) == turno;
                if sigue {
                    al_pulsar();
                }
                sigue
            });
        });
        return Ok(Registrado::Gnome);
    }
    // En los demás Wayland el escritorio no deja: se quedaría callado sin avisar.
    if es_wayland() {
        return Err(SinAtajo::NoSePuede("en Wayland, el escritorio no deja que un programa tome un atajo".into()));
    }
    let no = |e: &dyn std::fmt::Display| SinAtajo::NoSePuede(e.to_string());
    let x = Arc::new(X11::nueva().map_err(|e| no(&format!("{e:#}")))?);
    let teclas = Teclas::leer(&x).map_err(|e| no(&e))?;
    let tecla = teclas.con(simbolo(atajo.tecla)).ok_or_else(|| no(&"tu teclado no tiene esa tecla"))?;
    tomar(&x, tecla, modificadores(atajo)).map_err(|e| match e {
        ReplyError::X11Error(e) => SinAtajo::Ocupado(format!("{:?}", e.error_kind)),
        e => no(&e),
    })?;
    // Al dejarla pulsada, que no llegue como muchas pulsaciones.
    let sin_repetir = || -> Option<()> {
        x.c.xkb_use_extension(1, 0).ok()?.reply().ok()?;
        let si = xkb::PerClientFlag::DETECTABLE_AUTO_REPEAT;
        let nada = xkb::BoolCtrl::from(0u32);
        x.c.xkb_per_client_flags(xkb::ID::USE_CORE_KBD.into(), si, si, nada, nada, nada).ok()?.reply().ok()?;
        Some(())
    };
    let _ = sin_repetir();
    let buzon = x.buzon().map_err(|e| no(&e))?;
    let suyo = x.clone();
    thread::spawn(move || {
        let mut abajo = false;
        while let Ok(e) = suyo.c.wait_for_event() {
            match e {
                Event::KeyPress(_) if !abajo => {
                    abajo = true;
                    al_pulsar();
                }
                Event::KeyRelease(_) => abajo = false,
                Event::ClientMessage(m) if m.window == buzon && m.type_ == suyo.at._FLEXDIVE_FIN => break,
                _ => {}
            }
        }
        // Al irse, lo deja libre.
        let _ = suyo.c.ungrab_key(tecla, suyo.raiz, ModMask::ANY).map(|c| c.check());
        let _ = suyo.c.destroy_window(buzon).map(|c| c.check());
    });
    Ok(Registrado::X { x, buzon })
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::atajo::parsear;

    #[test]
    fn simbolos_de_x11() {
        let a = parsear("ctrl+alt+espacio").unwrap();
        assert_eq!((simbolo(a.tecla), u16::from(modificadores(&a))), (0x20, 0x4 | 0x8));
        let a = parsear("Win + Shift + K").unwrap();
        assert_eq!((simbolo(a.tecla), u16::from(modificadores(&a))), ('k' as u32, 0x40 | 0x1));
        assert_eq!(simbolo(parsear("alt+f9").unwrap().tecla), 0xffc6);
        assert_eq!(acelerador(&parsear("ctrl+alt+espacio").unwrap()), "<Control><Alt>space");
        assert_eq!(acelerador(&parsear("win+shift+k").unwrap()), "<Shift><Super>k");
    }
}
