use std::sync::atomic::{AtomicIsize, Ordering};

use plataforma::gnome::gnome;
use plataforma::x11::x11rb::connection::Connection as _;
use plataforma::x11::x11rb::properties::WmHints;
use plataforma::x11::{X11, x11};
use slint::winit_030::WinitWindowAccessor;
use slint::winit_030::winit::platform::x11::{WindowAttributesExtX11, WindowType};
use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::winit_030::winit::window::{Window, WindowAttributes};

use crate::ventana::Area;

/// La que tenía el teclado justo antes de crear una ventana nuestra.
static ANTES: AtomicIsize = AtomicIsize::new(0);

/// También en Wayland (por XWayland): allí una ventana no puede ponerse arriba al centro ni quedarse encima de las demás.
pub fn por_x11(b: slint::BackendSelector) -> slint::BackendSelector {
    use slint::winit_030::winit::event_loop::EventLoop;
    use slint::winit_030::winit::platform::x11::EventLoopBuilderExtX11;
    if x11().is_err() {
        return b;
    }
    let mut constructor = EventLoop::<slint::winit_030::SlintEvent>::with_user_event();
    constructor.with_x11();
    b.with_winit_event_loop_builder(constructor)
}

/// Como una paleta de herramientas: sin botón en la barra ni sitio en Alt + Tab.
pub fn sin_boton_en_la_barra(a: WindowAttributes) -> WindowAttributes {
    ANTES.store(con_el_foco().unwrap_or(0), Ordering::SeqCst);
    a.with_x11_window_type(vec![WindowType::Utility])
}

fn con(id: isize, f: impl FnOnce(&X11, u32) -> anyhow::Result<()>) {
    if let (Ok(x), Ok(w)) = (x11(), u32::try_from(id)) {
        let _ = f(x, w);
    }
}

/// Aquí el sistema no le pone sombra a una ventana sin marco.
pub fn sin_sombra_del_sistema(_w: &Window) {}

pub fn con_boton_en_la_barra(w: &Window) {
    let Some(id) = identificador(w) else { return };
    con(id, |x, w| {
        x.poner_tipo(w, x.at._NET_WM_WINDOW_TYPE_NORMAL)?;
        x.poner_estado(w, false, [x.at._NET_WM_STATE_SKIP_TASKBAR, x.at._NET_WM_STATE_SKIP_PAGER])
    });
}

pub fn area_de_trabajo(w: &slint::Window) -> Area {
    let pantalla = w.with_winit_window(|w| w.primary_monitor().or_else(|| w.current_monitor())).flatten();
    let entera = pantalla.map_or(Area::default(), |m| Area {
        x: m.position().x,
        y: m.position().y,
        ancho: m.size().width as i32,
        alto: m.size().height as i32,
    });
    // El área sin barras abarca todas las pantallas: vale la parte que cae en la principal.
    let Some([x, y, ancho, alto]) = x11().ok().and_then(X11::area_de_trabajo) else { return entera };
    let (x0, y0) = (x.max(entera.x), y.max(entera.y));
    let (x1, y1) = ((x + ancho).min(entera.x + entera.ancho), (y + alto).min(entera.y + entera.alto));
    if x1 > x0 && y1 > y0 { Area { x: x0, y: y0, ancho: x1 - x0, alto: y1 - y0 } } else { entera }
}

/// Con «no», el gestor de ventanas no le da el teclado al mostrarla ni al pulsarla.
pub fn roba_el_foco(id: isize, si: bool) {
    con(id, |x, w| {
        let mut h = WmHints::get(&x.c, w)?.reply()?.unwrap_or_default();
        if h.input != Some(si) {
            h.input = Some(si);
            h.set(&x.c, w)?;
            x.poner_estado(w, true, [x.at._NET_WM_STATE_SKIP_TASKBAR, x.at._NET_WM_STATE_SKIP_PAGER])?;
            x.c.flush()?;
        }
        // La primera vez, el gestor de ventanas ya se lo dio al aparecer: vuelve a quien lo tenía.
        let antes = ANTES.swap(0, Ordering::SeqCst);
        let suya = |a: isize| if gnome().is_some() { a == 0 } else { a == w as isize };
        if !si && antes != 0 && !suya(antes) && con_el_foco().is_none_or(suya) {
            devolver_foco(antes);
        }
        Ok(())
    });
}

pub fn pantalla_completa() -> bool {
    if let Some(g) = gnome() {
        return g.activa().is_some_and(|v| v.pantalla_completa());
    }
    x11().is_ok_and(|x| x.en_estado(x.activa(), x.at._NET_WM_STATE_FULLSCREEN))
}

/// En GNOME los números de ventana son otros: la nuestra se reconoce por el proceso, y no se cuenta.
pub fn con_el_foco() -> Option<isize> {
    if let Some(g) = gnome() {
        return g.activa().filter(|v| v.proceso != std::process::id()).map(|v| v.id);
    }
    x11().ok().map(X11::activa).filter(|w| *w != 0).map(|w| w as isize)
}

pub fn sigue_con_el_teclado(id: isize) -> bool {
    x11().is_ok_and(|x| u32::try_from(id).is_ok_and(|w| x.recibe_las_teclas(w)))
}

/// `roba_el_foco` va por otra conexión que la petición de foco: si llega después, el gestor de ventanas no se lo da.
pub fn falta_el_teclado(id: isize) -> bool {
    !sigue_con_el_teclado(id)
}

pub fn devolver_foco(id: isize) {
    if let Some(g) = gnome() {
        let _ = g.traer(id);
        return;
    }
    con(id, |x, w| if x.existe(w) { x.traer(w) } else { Ok(()) });
}

pub fn identificador(w: &Window) -> Option<isize> {
    match w.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(h) => Some(h.window as isize),
        RawWindowHandle::Xcb(h) => Some(h.window.get() as isize),
        _ => None,
    }
}
