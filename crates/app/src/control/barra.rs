//! La barra es tuya: se arrastra a donde quieras y se encoge a una rayita sin que deje de oírte ni de trabajar.

use std::time::Duration;

use slint::{Timer, TimerMode};

use super::{Controlador, con_control};
use crate::so::raton::puntero;
use crate::ventana::{self, Area, Modo};
use nucleo::sesion::{Fase, Quien};

/// Lo que se mueve el ratón antes de que un clic pase a ser un arrastre, y lo cerca que hay que soltarla de su sitio
/// de siempre para que vuelva a él (lógicos).
const UMBRAL: f32 = 5.0;
const IMAN: f32 = 16.0;

struct Arrastre {
    raton: (i32, i32),
    ventana: (i32, i32),
    area: Area,
    movida: bool,
}

#[derive(Default)]
pub(super) struct Barra {
    /// La encogiste: se queda en rayita hasta que la abras (salvo que tenga que preguntarte o mostrarte algo).
    pub(super) recogida: bool,
    trabajaba: bool,
    arrastre: Option<Arrastre>,
    /// Se acaba de soltar después de moverla: ese clic no abre nada.
    recien_movida: bool,
    reloj: Timer,
}

impl Controlador {
    pub(super) fn conectar_barra(&self) {
        let ui = &self.ui;
        ui.on_agarrar(|x, y| con_control(move |c| c.agarrar_barra(x, y)));
        ui.on_soltar(|| con_control(|c| c.soltar_barra()));
        ui.on_encoger(|| con_control(|c| c.encoger_barra()));
        // Pulsar la rayita o la línea de estado la abre (sin dejar de escuchar).
        ui.on_abrir(|| con_control(|c| c.abrir_con_el_raton()));
        ui.on_expandir(|| con_control(|c| c.abrir_con_el_raton()));
    }

    // ───────────── moverla ─────────────

    /// Mientras no sueltes, sigue al ratón. Se mide contra la pantalla y no contra la ventana, que se está moviendo; y
    /// desde el punto de la ventana donde la agarraste, que el ratón puede ir ya más lejos.
    fn agarrar_barra(&mut self, x: f32, y: f32) {
        let Some(ventana) = ventana::donde(&self.ui) else { return };
        let escala = ventana::escala(&self.ui);
        let raton = (ventana.0 + (x * escala) as i32, ventana.1 + (y * escala) as i32);
        self.barra.recien_movida = false;
        self.barra.arrastre = Some(Arrastre { raton, ventana, area: ventana::area(&self.ui), movida: false });
        self.barra.reloj.start(TimerMode::Repeated, Duration::from_millis(8), || con_control(|c| c.seguir_al_raton()));
    }

    fn seguir_al_raton(&mut self) {
        let (Some(a), Some((x, y)), Some(tamano)) = (self.barra.arrastre.as_mut(), puntero(), self.tamano) else { return };
        let escala = ventana::escala(&self.ui);
        let (dx, dy) = (x - a.raton.0, y - a.raton.1);
        if !a.movida && (dx.abs().max(dy.abs()) as f32) < UMBRAL * escala {
            return;
        }
        a.movida = true;
        let medida = ventana::medida(tamano, escala);
        let lugar = ventana::lugar_de(a.area, (a.ventana.0 + dx, a.ventana.1 + dy), medida, (IMAN * escala) as i32);
        if lugar != self.config.lugar {
            self.config.lugar = lugar;
            ventana::llevar(&self.ui, ventana::esquina(a.area, lugar, medida));
        }
    }

    /// La soltaste (o cambió de forma a medio camino): queda ahí, también la próxima vez que arranque.
    pub(super) fn soltar_barra(&mut self) {
        self.barra.reloj.stop();
        if self.barra.arrastre.as_ref().is_some_and(|a| a.movida) {
            self.seguir_al_raton();
        }
        if !self.barra.arrastre.take().is_some_and(|a| a.movida) {
            return;
        }
        self.barra.recien_movida = true;
        Timer::single_shot(Duration::from_millis(60), || con_control(|c| c.barra.recien_movida = false));
        self.guardar_config();
        self.actualizar_raton();
    }

    // ───────────── encogerla ─────────────

    fn encoger_barra(&mut self) {
        let tenia_el_foco = self.modo == Modo::Entrada;
        self.nota = None;
        self.poner_modo(Modo::Punto);
        self.barra.recogida = true;
        if let Some(p) = self.previa.filter(|_| tenia_el_foco) {
            ventana::devolver_foco(p);
        }
        self.pintar();
    }

    /// Con ella trabajando o hablando enseña lo que hace (y «Detener»); si no, se abre para escribir.
    fn abrir_con_el_raton(&mut self) {
        if self.barra.recien_movida || self.barra.arrastre.as_ref().is_some_and(|a| a.movida) {
            return;
        }
        if self.modo == Modo::Punto && self.trabaja_o_habla() {
            self.barra.recogida = false;
            self.poner_modo(Modo::Estado);
            self.pintar();
        } else {
            self.abrir();
        }
    }

    pub(super) fn trabaja_o_habla(&self) -> bool {
        self.sesion.ocupada() || matches!(self.sesion.vista().fase, Fase::Permiso | Fase::Hablando)
    }

    /// La forma que toma al ponerse a trabajar.
    pub(super) fn modo_de_trabajo(&self) -> Modo {
        if self.barra.recogida { Modo::Punto } else { Modo::Estado }
    }

    /// Al pintar: la forma que toca ahora, si tiene que cambiar. Encogida solo se abre para pedirte permiso, para un
    /// aviso o para una respuesta que no dirá en voz alta.
    pub(super) fn forma_al_pintar(&mut self, quien: Quien, hay_texto: bool) -> Option<Modo> {
        let trabajaba = std::mem::replace(&mut self.barra.trabajaba, self.sesion.ocupada());
        let fase = self.sesion.vista().fase;
        let forma = if !self.barra.recogida {
            self.trabaja_o_habla().then_some(Modo::Estado)
        } else if fase == Fase::Permiso {
            Some(Modo::Estado)
        } else if self.trabaja_o_habla() {
            Some(Modo::Punto)
        } else {
            let sin_decir = quien == Quien::Aviso || quien == Quien::Asistente && !self.config.voz.hablar;
            (trabajaba && hay_texto && sin_decir).then_some(Modo::Estado)
        };
        // Abierta para escribir no se toca.
        forma.filter(|f| *f != self.modo && self.modo != Modo::Entrada)
    }
}
