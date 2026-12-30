//! Ventanas, puntero y teclado de Mac.

use anyhow::{Result, bail};
use plataforma::mac::ax::{self, Elemento};
use plataforma::mac::grifo::{self, Que, TECLA_ESC};
use plataforma::mac::ventanas as pantalla;

use super::programas;
use crate::sistema::Ventana;

/// Lo que dura un cuadro en los programas que miran el ratón una vez por cuadro; 0 si reciben todos sus movimientos.
pub const CUADRO_US: u64 = 0;

/// Aquí todo va en puntos, también la captura.
pub fn pixeles_reales() {}

/// Hora, minuto, segundo y milésima del reloj de la persona.
pub fn hora_local() -> (u16, u16, u16, u16) {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    // SAFETY: `localtime_r` llena la estructura, que vive aquí; si falla, queda a cero.
    let t = unsafe {
        let segundos = d.as_secs() as libc::time_t;
        let mut t: libc::tm = std::mem::zeroed();
        libc::localtime_r(&segundos, &mut t);
        t
    };
    (t.tm_hour as u16, t.tm_min as u16, t.tm_sec as u16, d.subsec_millis() as u16)
}

/// Solo cuentan las teclas que pulsa la persona, no las de las manos.
pub fn vigilar_esc() {
    // Solo para pruebas automáticas: el teclado simulado cuenta como el tuyo.
    let simulado = std::env::var_os("FLEXDIVE_TECLADO_PRUEBA").is_some();
    std::thread::spawn(move || {
        let r = grifo::vigilar(false, move |g| {
            if g.que == Que::Tecla(TECLA_ESC) && (g.suyo || simulado) {
                crate::sistema::esc_pulsado();
            }
            false
        });
        if let Err(e) = r {
            crate::sistema::anotar("ERROR", &format!("no pude vigilar Esc: {e:#}"));
        }
    });
}

/// Mac no dice qué cursor enseña otro programa.
pub fn ocupado() -> bool {
    false
}

fn una(id: isize) -> Option<pantalla::Ventana> {
    pantalla::una(u32::try_from(id).ok()?)
}

fn elemento(id: isize) -> Option<Elemento> {
    pantalla::elemento(u32::try_from(id).ok()?)
}

/// Espera a que el programa de esa ventana acabe lo que hace y vuelva a atender, como mucho `tope`: mientras calcula
/// puede tirar lo que se le teclea.
pub fn esperar_atencion(id: isize, tope: std::time::Duration) {
    use std::time::{Duration, Instant};
    let fin = Instant::now() + tope;
    // Desde cuándo está libre, si estuvo ocupado: algunos contestan a mitad del cálculo y vuelven a él.
    let mut libre: Option<Instant> = None;
    while Instant::now() < fin {
        // Preguntar ya espera la respuesta.
        let antes = Instant::now();
        if colgada(id) || antes.elapsed() > Duration::from_millis(30) {
            libre = Some(Instant::now());
        } else if libre.is_none_or(|l| l.elapsed() >= Duration::from_millis(60)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// ¿No responde?
pub fn colgada(id: isize) -> bool {
    una(id).is_some_and(|v| Elemento::programa(v.proceso).colgado())
}

/// El archivo del programa de esa ventana; vacío si no se sabe.
pub fn app_de(id: isize) -> String {
    una(id).and_then(|v| pantalla::ruta(v.proceso)).map(|r| programas::el_de(&r)).unwrap_or_default()
}

/// Izquierda, arriba, derecha y abajo de una ventana, en puntos de la pantalla.
pub fn bordes(id: isize) -> Option<(i32, i32, i32, i32)> {
    una(id).map(|v| v.marco)
}

pub fn puntero() -> Option<(i32, i32)> {
    pantalla::puntero()
}

/// La que tiene el teclado; 0 si ninguna.
pub fn activa() -> isize {
    pantalla::activa().map_or(0, |(_, id)| id as isize)
}

/// Una ventana tal como está ahora.
pub fn describir(id: isize) -> Ventana {
    let e = elemento(id);
    let dato = |que: &'static str| e.as_ref().and_then(|e| e.si(que)).unwrap_or(false);
    Ventana {
        id,
        titulo: e.as_ref().and_then(|e| e.texto("AXTitle")).unwrap_or_default(),
        programa: una(id).map(|v| v.programa).unwrap_or_default(),
        minimizada: dato("AXMinimized"),
        activa: activa() == id,
    }
}

/// Las de la persona, de delante a atrás; las minimizadas, al final.
pub fn ventanas() -> Vec<Ventana> {
    let activa = activa();
    let (visibles, todas) = (pantalla::en_pantalla(), pantalla::todas());
    let mut orden: Vec<&pantalla::Ventana> = visibles.iter().filter(|v| v.capa == 0 && !pantalla::nuestra(v)).collect();
    orden.extend(todas.iter().filter(|v| v.capa == 0 && !pantalla::nuestra(v) && !visibles.iter().any(|o| o.id == v.id)));
    // A cada programa se le pregunta una sola vez. Lo que no publica como ventana son piezas suyas.
    let mut programas: Vec<i32> = Vec::new();
    for v in &orden {
        if !programas.contains(&v.proceso) {
            programas.push(v.proceso);
        }
    }
    let suyas: Vec<(u32, String, bool)> = programas
        .iter()
        .flat_map(|p| Elemento::programa(*p).varios("AXWindows"))
        .filter_map(|w| {
            let v = w.ver()?;
            let vale = v.papel == "AXWindow" && !v.titulo.trim().is_empty();
            vale.then(|| Some((w.ventana()?, v.titulo, w.si("AXMinimized").unwrap_or(false)))).flatten()
        })
        .collect();
    orden
        .into_iter()
        .filter_map(|v| {
            let (_, titulo, minimizada) = suyas.iter().find(|s| s.0 == v.id)?;
            Some(Ventana { id: v.id as isize, titulo: titulo.clone(), programa: v.programa.clone(), minimizada: *minimizada, activa: v.id as isize == activa })
        })
        .collect()
}

/// La trae al frente.
pub fn traer(id: isize) {
    if let Ok(id) = u32::try_from(id) {
        pantalla::traer(id);
    }
}

/// El segundo intento: aquí Alt no cambia nada, pero el programa pudo estar ocupado.
pub fn traer_con_alt_pulsada(id: isize) {
    traer(id);
}

/// ¿Es el escritorio o una barra del sistema?
pub fn es_del_escritorio(id: isize) -> bool {
    una(id).is_none_or(|v| v.capa != 0)
}

/// Le pide que se cierre, como su botón rojo.
pub fn pedir_cierre(id: isize) -> Result<()> {
    if !ax::permitido() {
        bail!("falta el permiso de Accesibilidad");
    }
    let Some(v) = elemento(id) else { bail!("esa ventana ya no está") };
    match v.uno("AXCloseButton") {
        Some(b) if b.hacer("AXPress") => Ok(()),
        _ => bail!("esa ventana no se deja cerrar"),
    }
}

/// Una ventana cerrada puede seguir en la lista del sistema, escondida: vale lo que dice su programa.
pub fn existe(id: isize) -> bool {
    una(id).is_some_and(|v| v.a_la_vista || elemento(id).is_some())
}

pub fn se_ve(id: isize) -> bool {
    una(id).is_some_and(|v| v.a_la_vista)
}

/// El proceso de una ventana.
pub fn proceso_de(id: isize) -> u32 {
    una(id).and_then(|v| u32::try_from(v.proceso).ok()).unwrap_or(0)
}

/// Las ventanas a la vista de un proceso (sus avisos también).
pub fn del_proceso(pid: u32) -> Vec<isize> {
    let suyas = pantalla::en_pantalla().into_iter().filter(|v| pid != 0 && u32::try_from(v.proceso) == Ok(pid) && v.capa >= 0);
    suyas.map(|v| v.id as isize).collect()
}
