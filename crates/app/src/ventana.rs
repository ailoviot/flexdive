//! Tamaño, lugar y comportamiento de la ventana según el modo. Arriba al centro, o donde la hayas dejado.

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

/// Dónde la dejaste: el centro a lo ancho y el borde de arriba, de 0 a 1 sobre el área útil. `None`: arriba al centro.
pub type Lugar = Option<(f32, f32)>;

/// Lo que mide una ventana en píxeles reales; a los lados de la cápsula solo hay aire.
#[derive(Clone, Copy, Debug)]
pub struct Medida {
    pub ancho: i32,
    pub alto: i32,
    pub aire: i32,
}

/// La escala real la sabe la ventana del sistema; la de Slint puede llegar tarde al arrancar.
pub fn escala(ui: &Principal) -> f32 {
    ui.window().with_winit_window(|w| w.scale_factor() as f32).unwrap_or_else(|| ui.window().scale_factor())
}

pub fn medida((ancho, alto): (f32, f32), escala: f32) -> Medida {
    // 30 a cada lado: de 680 a la cápsula más ancha (620) y de 300 a la pastilla (238).
    Medida { ancho: (ancho * escala) as i32, alto: (alto * escala) as i32, aire: (30.0 * escala) as i32 }
}

/// La esquina de la ventana para ese lugar, sin que la cápsula se salga del área útil.
pub fn esquina(area: Area, lugar: Lugar, m: Medida) -> (i32, i32) {
    let Some((fx, fy)) = lugar else { return (area.x + (area.ancho - m.ancho) / 2, area.y) };
    let x = area.x + (fx * area.ancho as f32).round() as i32 - m.ancho / 2;
    let y = area.y + (fy * area.alto as f32).round() as i32;
    // `max` al final: en una pantalla más pequeña que la ventana manda la esquina de arriba.
    (
        x.min(area.x + area.ancho - m.ancho + m.aire).max(area.x - m.aire),
        y.min(area.y + area.alto - m.alto).max(area.y),
    )
}

/// El lugar de una ventana con esa esquina. Cerca de su sitio de siempre vuelve a él.
pub fn lugar_de(area: Area, (x, y): (i32, i32), m: Medida, iman: i32) -> Lugar {
    let (cx, cy) = esquina(area, None, m);
    if (x - cx).abs() <= iman && y - cy <= iman {
        return None;
    }
    let en = |(x, y): (i32, i32)| {
        ((x + m.ancho / 2 - area.x) as f32 / area.ancho.max(1) as f32, (y - area.y) as f32 / area.alto.max(1) as f32)
    };
    Some(en(esquina(area, Some(en((x, y))), m)))
}

pub fn area(ui: &Principal) -> Area {
    so::area_de_trabajo(ui.window())
}

/// Pone la ventana de `ancho` × `alto` lógicos en su lugar del área útil.
pub fn colocar(ui: &Principal, ancho: f32, alto: f32, lugar: Lugar) {
    ui.window().set_size(LogicalSize::new(ancho, alto));
    llevar(ui, esquina(area(ui), lugar, medida((ancho, alto), escala(ui))));
}

pub fn llevar(ui: &Principal, (x, y): (i32, i32)) {
    ui.window().set_position(PhysicalPosition::new(x, y));
}

/// Dónde está ahora, en píxeles reales.
pub fn donde(ui: &Principal) -> Option<(i32, i32)> {
    ui.window().with_winit_window(|w| w.outer_position().ok()).flatten().map(|p| (p.x, p.y))
}

/// Centra una ventana de `ancho` × `alto` lógicos en el área útil (con la escala real, la de la cápsula).
pub fn centrar(v: &slint::Window, ui: &Principal, ancho: f32, alto: f32) {
    let escala = escala(ui);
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

#[cfg(test)]
mod pruebas {
    use super::*;

    const AREA: Area = Area { x: 0, y: 30, ancho: 1900, alto: 1000 };

    fn capsula() -> Medida {
        medida((ANCHO, 92.0), 1.25)
    }

    #[test]
    fn sin_moverla_va_arriba_al_centro() {
        assert_eq!(esquina(AREA, None, capsula()), ((1900 - 850) / 2, 30));
    }

    #[test]
    fn se_queda_donde_la_dejas_con_cualquier_tamano() {
        let lugar = lugar_de(AREA, (300, 400), capsula(), 20);
        assert_eq!(esquina(AREA, lugar, capsula()), (300, 400));
        // La rayita queda en el mismo centro y a la misma altura.
        let punto = medida(PUNTO, 1.25);
        let (x, y) = esquina(AREA, lugar, punto);
        assert!((x + punto.ancho / 2 - (300 + capsula().ancho / 2)).abs() <= 1 && y == 400);
    }

    #[test]
    fn la_capsula_nunca_se_sale() {
        let m = capsula();
        for (x, y) in [(-5000, -5000), (5000, 5000), (-5000, 5000), (5000, 400)] {
            let (x, y) = esquina(AREA, lugar_de(AREA, (x, y), m, 20), m);
            assert!(x + m.aire >= AREA.x && x + m.ancho - m.aire <= AREA.x + AREA.ancho, "{x}");
            assert!(y >= AREA.y && y + m.alto <= AREA.y + AREA.alto, "{y}");
        }
        // Al crecer pegada abajo, sube lo justo.
        let alta = medida((ANCHO, 400.0), 1.25);
        let abajo = lugar_de(AREA, (300, 5000), m, 20);
        assert_eq!(esquina(AREA, abajo, alta).1 + alta.alto, AREA.y + AREA.alto);
    }

    #[test]
    fn cerca_de_su_sitio_vuelve_a_el() {
        let m = capsula();
        let (x, y) = esquina(AREA, None, m);
        assert_eq!(lugar_de(AREA, (x + 15, y + 12), m, 20), None);
        assert!(lugar_de(AREA, (x + 15, y + 60), m, 20).is_some());
    }
}
