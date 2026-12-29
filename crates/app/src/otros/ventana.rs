use slint::winit_030::WinitWindowAccessor;
use slint::winit_030::winit::window::{Window, WindowAttributes};

use crate::ventana::Area;

pub fn sin_boton_en_la_barra(a: WindowAttributes) -> WindowAttributes {
    a
}

/// Aquí el sistema no le pone sombra a una ventana sin marco.
pub fn sin_sombra_del_sistema(_w: &Window) {}

pub fn con_boton_en_la_barra(_w: &Window) {}

/// La pantalla entera: aún no se descuenta la barra del sistema.
pub fn area_de_trabajo(w: &slint::Window) -> Area {
    let pantalla = w.with_winit_window(|w| w.primary_monitor().or_else(|| w.current_monitor())).flatten();
    pantalla.map_or(Area::default(), |m| Area {
        x: m.position().x,
        y: m.position().y,
        ancho: m.size().width as i32,
        alto: m.size().height as i32,
    })
}

pub fn roba_el_foco(_id: isize, _si: bool) {}

pub fn pantalla_completa() -> bool {
    false
}

pub fn con_el_foco() -> Option<isize> {
    None
}

/// Aquí el aviso de «perdió el teclado» siempre es cierto.
pub fn sigue_con_el_teclado(_id: isize) -> bool {
    false
}

/// Aquí el teclado se toma a la primera.
pub fn falta_el_teclado(_id: isize) -> bool {
    false
}

pub fn devolver_foco(_id: isize) {}

pub fn identificador(_w: &Window) -> Option<isize> {
    None
}
