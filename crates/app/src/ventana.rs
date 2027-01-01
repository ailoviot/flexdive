//! Tamaño, lugar y comportamiento de la ventana según el modo. Siempre arriba al centro de la pantalla.

use std::sync::atomic::{AtomicBool, Ordering};

use slint::winit_030::WinitWindowAccessor;
use slint::{ComponentHandle, LogicalSize, PhysicalPosition};

use crate::Principal;
use crate::so::ventana as so;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modo {
    /// Una rayita de luz pegada al borde de arriba.
    Punto,
    /// La cápsula abierta: escucha y recibe el teclado.
    Entrada,
    /// Una línea con lo que hace o responde.
    Estado,
}

impl Modo {
    pub fn numero(self) -> i32 {
        match self {
            Modo::Punto => 0,
            Modo::Entrada => 1,
            Modo::Estado => 2,
        }
    }
}

/// Tamaños lógicos (la cápsula mide como mucho 620 de ancho; lo demás es aire para la sombra).
pub const ANCHO: f32 = 680.0;
/// El punto: cabe la pastilla «Hablar con …» que sale al pasar el ratón (los clics fuera de ella la atraviesan).
pub const PUNTO: (f32, f32) = (300.0, 64.0);
/// Lo que la ventana mide de más que la píldora donde escribes.
pub const AIRE: f32 = 40.0;
pub const AIRE_CON_AYUDA: f32 = 78.0;
/// La ventana de ajustes (y de la bienvenida): el panel y el aire de su sombra, centrada en la pantalla.
pub const AJUSTES: (f32, f32) = (800.0, 620.0);

/// Lo mismo con la tarjeta de ajustes rápidos (de `alto` lógico) abierta bajo la píldora.
pub fn aire_con_rapidos(alto: f32) -> f32 {
    8.0 + 10.0 + alto + 34.0
}

/// Alto de la ventana para una cápsula de estado de `alto` lógico (con sitio para el nombre de cada botón).
pub fn alto_estado(alto: f32) -> f32 {
    8.0 + alto + 32.0
}

/// Área útil de la pantalla principal (sin la barra de tareas), en píxeles reales.
#[derive(Clone, Copy, Debug, Default)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub ancho: i32,
    pub alto: i32,
}

/// Pone la ventana de `ancho` × `alto` lógicos arriba al centro del área útil.
pub fn colocar(ui: &Principal, ancho: f32, alto: f32) {
    let ventana = ui.window();
    // La escala real la sabe la ventana de Windows; la de Slint puede llegar tarde al arrancar.
    let escala = ventana.with_winit_window(|w| w.scale_factor() as f32).unwrap_or_else(|| ventana.scale_factor());
    ventana.set_size(LogicalSize::new(ancho, alto));
    let area = so::area_de_trabajo(ventana);
    let pw = (ancho * escala) as i32;
    ventana.set_position(PhysicalPosition::new(area.x + (area.ancho - pw) / 2, area.y));
}

/// Centra una ventana de `ancho` × `alto` lógicos en el área útil (con la escala real, la de la cápsula).
pub fn centrar(v: &slint::Window, ui: &Principal, ancho: f32, alto: f32) {
    let escala = ui.window().with_winit_window(|w| w.scale_factor() as f32).unwrap_or_else(|| ui.window().scale_factor());
    v.set_size(LogicalSize::new(ancho, alto));
    let area = so::area_de_trabajo(ui.window());
    let (pw, ph) = ((ancho * escala) as i32, (alto * escala) as i32);
    let x = area.x + (area.ancho - pw) / 2;
    let y = area.y + ((area.alto - ph) / 2).max(0);
    v.set_position(PhysicalPosition::new(x, y));
}

/// Al frente, con el teclado y con su botón en la barra de tareas (la cápsula no lo tiene: se le quitó al crearla).
pub fn al_frente(v: &slint::Window) {
    v.with_winit_window(|w| {
        so::sin_sombra_del_sistema(w);
        so::con_boton_en_la_barra(w);
        w.focus_window();
    });
}

/// Mueve la ventana con el ratón (se pulsó su parte de arriba y el botón sigue abajo).
pub fn arrastrar(v: &slint::Window) {
    v.with_winit_window(|w| {
        let _ = w.drag_window();
    });
}

/// Si la última vez se pidió que los clics atravesaran la ventana.
static ATRAVESABA: AtomicBool = AtomicBool::new(false);

/// Cómo se comporta la ventana en cada modo:
/// - punto y estado: los clics la atraviesan (no estorba a las manos ni a ti); los tuyos sobre la cápsula le
///   llegan por el gancho de ratón. Al pedir permiso, en cambio, recibe los clics directamente;
/// - punto y estado: no roban el foco al programa en el que estás;
/// - entrada: recibe el teclado.
pub fn comportamiento(ui: &Principal, modo: Modo, permiso: bool) {
    let atraviesan = modo == Modo::Punto || (modo == Modo::Estado && !permiso);
    ui.window().with_winit_window(|w| {
        // En Linux, repetirlo al redibujar le quitaría los clics con tu ratón quieto encima (`linux/raton.rs` se los da).
        let ya = ATRAVESABA.swap(atraviesan, Ordering::SeqCst) && atraviesan;
        if !(cfg!(target_os = "linux") && ya) {
            let _ = w.set_cursor_hittest(!atraviesan);
        }
        so::sin_sombra_del_sistema(w);
    });
    // winit recalcula los estilos al cambiar lo anterior: este va después.
    if let Some(id) = identificador(ui) {
        so::roba_el_foco(id, modo == Modo::Entrada);
    }
}

/// Hay un programa a pantalla completa (un vídeo, un juego, una presentación).
pub fn pantalla_completa() -> bool {
    so::pantalla_completa()
}

/// Muestra u oculta la ventana sin tocar su estado en Slint.
pub fn mostrar(ui: &Principal, si: bool) {
    ui.window().with_winit_window(|w| w.set_visible(si));
}

/// Toma el teclado (al abrir la cápsula).
pub fn enfocar(ui: &Principal) {
    ui.window().with_winit_window(|w| w.focus_window());
}

/// La ventana que tiene el foco, si no es la nuestra.
pub fn ventana_al_frente(ui: &Principal) -> Option<isize> {
    so::con_el_foco().filter(|id| Some(*id) != identificador(ui))
}

/// ¿Era falso el aviso de que perdió el teclado?
pub fn sigue_con_el_teclado(ui: &Principal) -> bool {
    identificador(ui).is_some_and(so::sigue_con_el_teclado)
}

/// Se pidió el teclado y no llegó: hay que volver a pedirlo.
pub fn falta_el_teclado(ui: &Principal) -> bool {
    identificador(ui).is_some_and(so::falta_el_teclado)
}

/// Devuelve el foco a una ventana (la de la persona, al enviar una orden).
pub fn devolver_foco(id: isize) {
    so::devolver_foco(id);
}

/// Oculta la ventana de las capturas de pantalla (así el cerebro no la ve ni la toca).
pub fn oculta_en_capturas(ui: &Principal, si: bool) {
    // Para grabar un vídeo de flexDive: que se vea también mientras trabaja.
    let si = si && std::env::var_os("FLEXDIVE_GRABANDO").is_none();
    ui.window().with_winit_window(|w| w.set_content_protected(si));
}

pub fn identificador(ui: &Principal) -> Option<isize> {
    ui.window().with_winit_window(so::identificador).flatten()
}
