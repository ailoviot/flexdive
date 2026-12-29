use objc2::MainThreadMarker;
use objc2_app_kit::{NSScreen, NSView};
use plataforma::mac::ventanas;
use slint::winit_030::WinitWindowAccessor;
use slint::winit_030::winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS, WindowExtMacOS};
use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::winit_030::winit::window::{Window, WindowAttributes};

use crate::ventana::Area;

/// Sin icono en el Dock y sin quitarle el teclado al programa en el que estás al abrirse.
pub fn sin_icono_en_el_dock(b: slint::BackendSelector) -> slint::BackendSelector {
    use slint::winit_030::winit::event_loop::EventLoop;
    let mut constructor = EventLoop::<slint::winit_030::SlintEvent>::with_user_event();
    constructor.with_activation_policy(ActivationPolicy::Accessory).with_activate_ignoring_other_apps(false);
    b.with_winit_event_loop_builder(constructor)
}

/// Aquí lo decide el programa entero, no cada ventana (`sin_icono_en_el_dock`).
pub fn sin_boton_en_la_barra(a: WindowAttributes) -> WindowAttributes {
    a
}

/// La sombra ya la dibuja la interfaz; la de Mac se queda con la forma que tenía la cápsula antes de encogerse.
pub fn sin_sombra_del_sistema(w: &Window) {
    if !w.is_decorated() && w.has_shadow() {
        w.set_has_shadow(false);
    }
}

pub fn con_boton_en_la_barra(_w: &Window) {}

/// La pantalla principal sin la barra de menús ni el Dock.
pub fn area_de_trabajo(w: &slint::Window) -> Area {
    let escala = w.with_winit_window(|w| w.primary_monitor().or_else(|| w.current_monitor())).flatten().map_or(1.0, |m| m.scale_factor());
    let Some(hilo) = MainThreadMarker::new() else { return Area::default() };
    // La primera es la de la barra de menús.
    let Some(p) = NSScreen::screens(hilo).firstObject() else { return Area::default() };
    let (entera, util) = (p.frame(), p.visibleFrame());
    // Mac cuenta la altura desde abajo.
    let arriba = entera.size.height - (util.origin.y + util.size.height);
    let en_pixeles = |v: f64| (v * escala).round() as i32;
    Area { x: en_pixeles(util.origin.x), y: en_pixeles(arriba), ancho: en_pixeles(util.size.width), alto: en_pixeles(util.size.height) }
}

/// Una ventana de Mac no le quita el teclado a otro programa al mostrarse ni al pulsarla si deja pasar los clics.
pub fn roba_el_foco(_id: isize, _si: bool) {}

pub fn pantalla_completa() -> bool {
    ventanas::activa().and_then(|(_, id)| ventanas::elemento(id)).and_then(|v| v.si("AXFullScreen")).unwrap_or(false)
}

/// La de otro programa: la nuestra no cuenta.
pub fn con_el_foco() -> Option<isize> {
    ventanas::activa().map(|(_, id)| id as isize)
}

/// Aquí el aviso de «perdió el teclado» siempre es cierto.
pub fn sigue_con_el_teclado(_id: isize) -> bool {
    false
}

/// Aquí el teclado se toma a la primera.
pub fn falta_el_teclado(_id: isize) -> bool {
    false
}

pub fn devolver_foco(id: isize) {
    if let Ok(id) = u32::try_from(id) {
        ventanas::traer(id);
    }
}

/// Su número en la pantalla, el mismo con que la ven los demás programas.
pub fn identificador(w: &Window) -> Option<isize> {
    let RawWindowHandle::AppKit(h) = w.window_handle().ok()?.as_raw() else { return None };
    MainThreadMarker::new()?;
    // SAFETY: la vista vive mientras viva la ventana, que nos prestan, y estamos en el hilo de la interfaz.
    let vista = unsafe { h.ns_view.cast::<NSView>().as_ref() };
    vista.window().map(|v| v.windowNumber()).filter(|n| *n > 0)
}
