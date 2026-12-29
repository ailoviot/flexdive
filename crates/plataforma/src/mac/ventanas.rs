//! Las ventanas de la pantalla: su orden, su sitio y su dueño las da el sistema; su título y sus botones, Accesibilidad.

use std::ffi::c_void;
use std::path::PathBuf;

use core_foundation::array::CFArray;
use core_foundation::base::{CFType, TCFType};
use core_foundation::dictionary::CFDictionary;
use core_foundation::string::CFString;
use core_graphics::event::CGEvent;
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use core_graphics::geometry::{CGPoint, CGRect, CGSize};
use core_graphics::window::{
    CGWindowListOption, copy_window_info, create_image_from_array, kCGWindowImageDefault, kCGNullWindowID, kCGWindowListExcludeDesktopElements, kCGWindowListOptionAll,
    kCGWindowListOptionIncludingWindow, kCGWindowListOptionOnScreenOnly,
};

use super::Bordes;
use super::ax::{self, Elemento};

/// Una ventana según el sistema.
#[derive(Clone, Debug, PartialEq)]
pub struct Ventana {
    pub id: u32,
    pub proceso: i32,
    pub programa: String,
    /// 0 las de siempre; menos, el escritorio; más, las que van encima (menús, barras, avisos).
    pub capa: i64,
    pub marco: Bordes,
    pub a_la_vista: bool,
    /// Pidió no salir en las capturas.
    pub reservada: bool,
}

type Ficha = CFDictionary<CFString, CFType>;

fn leer(d: &Ficha) -> Option<Ventana> {
    let dato = |c: &'static str| d.find(CFString::from_static_string(c)).map(|v| (*v).clone());
    let numero = |c| dato(c).and_then(|v| ax::texto(&v)?.parse::<f64>().ok());
    let marco = dato("kCGWindowBounds")?;
    // SAFETY: es un diccionario con cuatro números, así lo dice Apple; se comprueba que sea un diccionario.
    let marco: Ficha = unsafe { CFDictionary::wrap_under_get_rule(marco.downcast::<CFDictionary>()?.as_concrete_TypeRef()) };
    let lado = |c: &'static str| marco.find(CFString::from_static_string(c)).and_then(|v| ax::texto(&v)?.parse::<f64>().ok());
    let (x, y, w, h) = (lado("X")?, lado("Y")?, lado("Width")?, lado("Height")?);
    Some(Ventana {
        id: numero("kCGWindowNumber")? as u32,
        proceso: numero("kCGWindowOwnerPID")? as i32,
        programa: dato("kCGWindowOwnerName").as_ref().and_then(ax::texto).unwrap_or_default(),
        capa: numero("kCGWindowLayer")? as i64,
        marco: (x.round() as i32, y.round() as i32, (x + w).round() as i32, (y + h).round() as i32),
        a_la_vista: dato("kCGWindowIsOnscreen").as_ref().and_then(ax::si).unwrap_or(false),
        reservada: numero("kCGWindowSharingState") == Some(0.0),
    })
}

fn pedir(cuales: CGWindowListOption, respecto: u32) -> Vec<Ventana> {
    let Some(a): Option<CFArray> = copy_window_info(cuales, respecto) else { return Vec::new() };
    // SAFETY: la lista trae diccionarios vivos mientras ella viva.
    a.iter().filter_map(|p| leer(&unsafe { Ficha::wrap_under_get_rule((*p).cast()) })).collect()
}

/// Las que se ven, de delante a atrás.
pub fn en_pantalla() -> Vec<Ventana> {
    pedir(kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID)
}

/// Todas, también las minimizadas y las escondidas.
pub fn todas() -> Vec<Ventana> {
    pedir(kCGWindowListOptionAll | kCGWindowListExcludeDesktopElements, kCGNullWindowID)
}

pub fn una(id: u32) -> Option<Ventana> {
    // El 0 las daría todas.
    if id == 0 {
        return None;
    }
    pedir(kCGWindowListOptionIncludingWindow, id).into_iter().find(|v| v.id == id)
}

/// La pantalla sin esas ventanas: ancho, alto, bytes por fila y píxeles (azul, verde, rojo, nada). Desde macOS 15 el sistema
/// ya no quita solo las que piden no salir.
pub fn pantalla_sin(fuera: &[u32], (x, y, w, h): (i32, i32, u32, u32)) -> Option<(u32, u32, usize, Vec<u8>)> {
    let zona = CGRect::new(&CGPoint::new(x.into(), y.into()), &CGSize::new(w.into(), h.into()));
    // Con el escritorio, de delante a atrás. La lista lleva los números tal cual, no punteros a nada.
    let dentro: Vec<_> =
        pedir(kCGWindowListOptionOnScreenOnly, kCGNullWindowID).iter().filter(|v| !fuera.contains(&v.id)).map(|v| v.id as usize as *const c_void).collect();
    let lista: CFArray = CFArray::from_copyable(&dentro).into_untyped();
    let img = create_image_from_array(zona, lista, kCGWindowImageDefault)?;
    (img.bits_per_pixel() == 32).then(|| (img.width() as u32, img.height() as u32, img.bytes_per_row(), img.data().bytes().to_vec()))
}

/// Preguntarle a Accesibilidad por uno mismo desde el hilo de la interfaz lo dejaría esperándose.
pub fn nuestra(v: &Ventana) -> bool {
    u32::try_from(v.proceso) == Ok(std::process::id())
}

/// Sus controles. Los de una ventana nuestra, no.
pub fn elemento(id: u32) -> Option<Elemento> {
    let v = una(id).filter(|v| !nuestra(v))?;
    Elemento::programa(v.proceso).varios("AXWindows").into_iter().find(|w| w.ventana() == Some(id))
}

/// El programa que tiene el teclado y su ventana; nunca el nuestro.
pub fn activa() -> Option<(i32, u32)> {
    let mut vistos: Vec<i32> = Vec::new();
    for v in en_pantalla().into_iter().filter(|v| v.capa == 0 && !nuestra(v)) {
        if vistos.contains(&v.proceso) {
            continue;
        }
        vistos.push(v.proceso);
        let p = Elemento::programa(v.proceso);
        if p.si("AXFrontmost") == Some(true) {
            let w = p.uno("AXFocusedWindow").or_else(|| p.uno("AXMainWindow"));
            // Un aviso pegado a la ventana lleva el número de esa ventana o uno suyo.
            return Some((v.proceso, w.and_then(|w| w.ventana()).unwrap_or(v.id)));
        }
    }
    None
}

/// La pone delante de todas y le da el teclado.
pub fn traer(id: u32) -> bool {
    let Some(v) = una(id) else { return false };
    let p = Elemento::programa(v.proceso);
    let Some(w) = p.varios("AXWindows").into_iter().find(|w| w.ventana() == Some(id)) else { return false };
    if w.si("AXMinimized") == Some(true) {
        w.poner("AXMinimized", false);
    }
    if p.si("AXHidden") == Some(true) {
        p.poner("AXHidden", false);
    }
    w.poner("AXMain", true);
    let subida = w.hacer("AXRaise");
    p.poner("AXFrontmost", true) && subida
}

/// Dónde está el ratón.
pub fn puntero() -> Option<(i32, i32)> {
    let p = CGEvent::new(CGEventSource::new(CGEventSourceStateID::CombinedSessionState).ok()?).ok()?.location();
    Some((p.x.floor() as i32, p.y.floor() as i32))
}

/// El archivo del programa de un proceso.
pub fn ruta(pid: i32) -> Option<PathBuf> {
    let mut v = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: no escribe más de lo que cabe y dice cuánto escribió.
    let n = unsafe { libc::proc_pidpath(pid, v.as_mut_ptr().cast(), v.len() as u32) };
    let n = usize::try_from(n).ok().filter(|n| *n > 0)?;
    Some(String::from_utf8_lossy(&v[..n]).into_owned().into())
}
