//! Tu ratón sobre la cápsula. En X11 no se le puede quitar un clic al programa de abajo cuando ya se hizo: por eso la
//! cápsula empieza a recibir los clics en cuanto tu ratón llega a ella, y los vuelve a dejar pasar cuando se va (o cuando
//! las manos mueven el puntero).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::Duration;

use plataforma::gnome::{Gnome, gnome};
use plataforma::x11::x11rb::connection::Connection as _;
use plataforma::x11::x11rb::protocol::xproto::{ClipOrdering, Rectangle};
use plataforma::x11::x11rb::protocol::shape;
use plataforma::x11::{self, Que, X11, x11};

use crate::raton;

/// Solo para pruebas automáticas (variable FLEXDIVE_RATON_PRUEBA): el ratón simulado cuenta como el tuyo.
static SIMULADO_CUENTA: AtomicBool = AtomicBool::new(false);
/// La cápsula recibe los clics porque tu ratón está encima.
static RECIBIENDO: AtomicBool = AtomicBool::new(false);
/// El último que movió el puntero fuiste tú, no las manos.
static LO_MOVISTE_TU: AtomicBool = AtomicBool::new(false);

pub fn vigilar() {
    SIMULADO_CUENTA.store(std::env::var_os("FLEXDIVE_RATON_PRUEBA").is_some(), Ordering::SeqCst);
    if let Some(g) = gnome() {
        thread::spawn(|| con_gnome(g));
        return;
    }
    thread::spawn(|| {
        let _ = x11::vigilar(true, |x, g| {
            if g.que == Que::Movio {
                LO_MOVISTE_TU.store(g.suyo || SIMULADO_CUENTA.load(Ordering::SeqCst), Ordering::SeqCst);
                mirar(x);
            }
        });
    });
}

/// ¿Está tu ratón sobre la cápsula? Entonces recibe los clics; si no, los deja pasar.
fn mirar(x: &X11) {
    if !raton::activo() {
        RECIBIENDO.store(false, Ordering::SeqCst);
        return;
    }
    let encima = LO_MOVISTE_TU.load(Ordering::SeqCst) && x.puntero().is_some_and(|(px, py)| raton::encima(px, py));
    if RECIBIENDO.swap(encima, Ordering::SeqCst) || encima {
        recibe_clics(x, raton::ventana(), encima);
    }
}

/// GNOME avisa cuando tu ratón entra en la cápsula o sale de ella.
fn con_gnome(g: &Gnome) {
    let _ = g.escuchar("EnZona", |encima| {
        if raton::activo()
            && let Ok(x) = x11()
        {
            recibe_clics(x, raton::ventana(), encima);
        }
        true
    });
}

/// Dónde está ahora la cápsula: se le dice a GNOME; en X11 se mira aquí si apareció debajo de tu ratón quieto.
fn donde_quedo() {
    if let Some(g) = gnome() {
        let _ = g.zona(raton::zona().unwrap_or_default());
    } else if let Ok(x) = x11() {
        mirar(x);
    }
}

/// La cápsula cambió de sitio, de tamaño o de modo.
pub fn cambio() {
    static AVISAR: OnceLock<Sender<()>> = OnceLock::new();
    let avisar = AVISAR.get_or_init(|| {
        let (a, avisos) = channel();
        thread::spawn(move || {
            while avisos.recv().is_ok() {
                // La ventana tarda en llegar a su sitio: se dice ya y otra vez cuando esté quieta.
                loop {
                    donde_quedo();
                    match avisos.recv_timeout(Duration::from_millis(200)) {
                        Ok(()) => {}
                        Err(RecvTimeoutError::Timeout) => break,
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
                donde_quedo();
            }
        });
        a
    });
    let _ = avisar.send(());
}

/// La parte de la ventana que recibe clics: entera o ninguna.
fn recibe_clics(x: &X11, ventana: isize, si: bool) {
    let Ok(w) = u32::try_from(ventana) else { return };
    let entera = Rectangle { x: 0, y: 0, width: u16::MAX, height: u16::MAX };
    let partes: &[Rectangle] = if si { std::slice::from_ref(&entera) } else { &[] };
    let _ = shape::rectangles(&x.c, shape::SO::SET, shape::SK::INPUT, ClipOrdering::UNSORTED, w, 0, 0, partes);
    let _ = x.c.flush();
}

/// La esquina de arriba a la izquierda de una ventana, en píxeles de la pantalla.
pub fn esquina(ventana: isize) -> Option<(i32, i32)> {
    let (x, y, ..) = x11().ok()?.interior(u32::try_from(ventana).ok()?)?;
    Some((x, y))
}

/// Dónde está el ratón, en píxeles de la pantalla.
pub fn puntero() -> Option<(i32, i32)> {
    match gnome() {
        Some(g) => g.puntero(),
        None => x11().ok()?.puntero(),
    }
}
