//! Los controles de otros programas, por Accesibilidad (lo que usan los lectores de pantalla).

use std::ffi::c_void;
use std::sync::Once;

use core_foundation::array::{CFArray, CFArrayRef};
use core_foundation::base::{CFType, CFTypeID, CFTypeRef, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
use core_foundation::number::CFNumber;
use core_foundation::string::{CFString, CFStringRef};
use core_foundation::url::CFURL;
use core_graphics::geometry::{CGPoint, CGSize};

use super::Bordes;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(opciones: CFDictionaryRef) -> u8;
    fn AXUIElementCreateSystemWide() -> CFTypeRef;
    fn AXUIElementCreateApplication(pid: i32) -> CFTypeRef;
    fn AXUIElementGetTypeID() -> CFTypeID;
    fn AXUIElementCopyAttributeValue(e: CFTypeRef, cual: CFStringRef, valor: *mut CFTypeRef) -> i32;
    fn AXUIElementCopyMultipleAttributeValues(e: CFTypeRef, cuales: CFArrayRef, opciones: u32, valores: *mut CFArrayRef) -> i32;
    fn AXUIElementSetAttributeValue(e: CFTypeRef, cual: CFStringRef, valor: CFTypeRef) -> i32;
    fn AXUIElementPerformAction(e: CFTypeRef, accion: CFStringRef) -> i32;
    fn AXUIElementSetMessagingTimeout(e: CFTypeRef, segundos: f32) -> i32;
    fn AXValueGetTypeID() -> CFTypeID;
    fn AXValueGetValue(v: CFTypeRef, tipo: u32, salida: *mut c_void) -> u8;
    // Sin documentar, pero igual desde 2009 y la única forma de unir un control con su ventana.
    fn _AXUIElementGetWindow(e: CFTypeRef, id: *mut u32) -> i32;
}

const PUNTO: u32 = 1;
const MEDIDA: u32 = 2;
const NO_RESPONDE: i32 = -25204;
/// Un programa colgado no puede dejar colgadas las manos.
const ESPERA_S: f32 = 1.0;

/// ¿Dio la persona el permiso de Accesibilidad?
pub fn permitido() -> bool {
    // SAFETY: sin parámetros.
    unsafe { AXIsProcessTrusted() != 0 }
}

pub(super) fn pedir_permiso() {
    let avisar = (CFString::from_static_string("AXTrustedCheckOptionPrompt"), CFBoolean::true_value());
    let opciones = CFDictionary::from_CFType_pairs(&[avisar]);
    // SAFETY: el diccionario vive durante la llamada.
    unsafe { AXIsProcessTrustedWithOptions(opciones.as_concrete_TypeRef()) };
}

/// Un control, una ventana o un programa entero.
#[derive(Clone, Debug, PartialEq)]
pub struct Elemento(CFType);

/// Un control tal como estaba al leerlo.
#[derive(Clone, Debug)]
pub struct Visto {
    pub el: Elemento,
    pub papel: String,
    pub subpapel: String,
    pub titulo: String,
    pub descripcion: String,
    pub valor: Option<CFType>,
    pub sitio: Option<Bordes>,
    pub hijos: Vec<Elemento>,
    pub elegido: bool,
}

const LO_QUE_SE_LEE: [&str; 10] = [
    "AXRole", "AXSubrole", "AXTitle", "AXDescription", "AXValue", "AXPosition", "AXSize", "AXChildren", "AXSelected", "AXPlaceholderValue",
];

pub fn texto(v: &CFType) -> Option<String> {
    if let Some(s) = v.downcast::<CFString>() {
        return Some(s.to_string());
    }
    if let Some(n) = v.downcast::<CFNumber>() {
        return n.to_i64().map(|n| n.to_string()).or_else(|| n.to_f64().map(|n| n.to_string()));
    }
    v.downcast::<CFURL>().map(|u| u.get_string().to_string())
}

pub fn si(v: &CFType) -> Option<bool> {
    v.downcast::<CFBoolean>().map(bool::from).or_else(|| v.downcast::<CFNumber>()?.to_i64().map(|n| n != 0))
}

fn lista(v: &CFType) -> Vec<CFType> {
    let Some(a) = v.downcast::<CFArray>() else { return Vec::new() };
    // SAFETY: todo lo que Accesibilidad mete en una lista es un objeto de CoreFoundation, vivo mientras viva la lista.
    a.iter().map(|p| unsafe { CFType::wrap_under_get_rule(*p) }).collect()
}

fn elementos(v: &CFType) -> Vec<Elemento> {
    lista(v).into_iter().filter_map(Elemento::de).collect()
}

fn par<T: Default>(v: &CFType, tipo: u32) -> Option<T> {
    let mut t = T::default();
    // SAFETY: se comprueba que es un AXValue; si no guarda ese tipo, no escribe y lo dice.
    unsafe { v.type_of() == AXValueGetTypeID() && AXValueGetValue(v.as_CFTypeRef(), tipo, (&raw mut t).cast()) != 0 }.then_some(t)
}

fn cuadro(sitio: Option<&CFType>, medida: Option<&CFType>) -> Option<Bordes> {
    let p: CGPoint = par(sitio?, PUNTO)?;
    let m: CGSize = par(medida?, MEDIDA)?;
    Some((p.x.round() as i32, p.y.round() as i32, (p.x + m.width).round() as i32, (p.y + m.height).round() as i32))
}

impl Elemento {
    fn de(v: CFType) -> Option<Elemento> {
        // SAFETY: sin parámetros.
        (v.type_of() == unsafe { AXUIElementGetTypeID() }).then_some(Elemento(v))
    }

    fn puntero(&self) -> CFTypeRef {
        self.0.as_CFTypeRef()
    }

    /// Un programa abierto.
    pub fn programa(pid: i32) -> Elemento {
        static ESPERA: Once = Once::new();
        // SAFETY: las dos funciones crean un objeto nuevo, nunca nulo.
        unsafe {
            ESPERA.call_once(|| {
                let todo = CFType::wrap_under_create_rule(AXUIElementCreateSystemWide());
                AXUIElementSetMessagingTimeout(todo.as_CFTypeRef(), ESPERA_S);
            });
            Elemento(CFType::wrap_under_create_rule(AXUIElementCreateApplication(pid)))
        }
    }

    fn pedir(&self, cual: &'static str) -> Result<CFType, i32> {
        let mut v: CFTypeRef = std::ptr::null();
        // SAFETY: si sale bien, deja un objeto que es nuestro.
        let r = unsafe { AXUIElementCopyAttributeValue(self.puntero(), CFString::from_static_string(cual).as_concrete_TypeRef(), &mut v) };
        if r != 0 || v.is_null() {
            return Err(r);
        }
        // SAFETY: no es nulo y hay que soltarlo.
        Ok(unsafe { CFType::wrap_under_create_rule(v) })
    }

    pub fn dato(&self, cual: &'static str) -> Option<CFType> {
        self.pedir(cual).ok()
    }

    pub fn texto(&self, cual: &'static str) -> Option<String> {
        self.dato(cual).as_ref().and_then(texto)
    }

    pub fn si(&self, cual: &'static str) -> Option<bool> {
        self.dato(cual).as_ref().and_then(si)
    }

    pub fn uno(&self, cual: &'static str) -> Option<Elemento> {
        self.dato(cual).and_then(Elemento::de)
    }

    pub fn varios(&self, cual: &'static str) -> Vec<Elemento> {
        self.dato(cual).as_ref().map(elementos).unwrap_or_default()
    }

    pub fn sitio(&self) -> Option<Bordes> {
        cuadro(self.dato("AXPosition").as_ref(), self.dato("AXSize").as_ref())
    }

    /// Todo lo que hace falta de un control, en una sola pregunta.
    pub fn ver(&self) -> Option<Visto> {
        let cuales = CFArray::from_CFTypes(&LO_QUE_SE_LEE.map(CFString::from_static_string));
        let mut v: CFArrayRef = std::ptr::null();
        // SAFETY: si sale bien, deja una lista nuestra con un valor por pregunta (o un error en su lugar).
        let datos = unsafe {
            if AXUIElementCopyMultipleAttributeValues(self.puntero(), cuales.as_concrete_TypeRef(), 0, &mut v) != 0 || v.is_null() {
                return None;
            }
            lista(&CFType::wrap_under_create_rule(v.cast()))
        };
        let t = |i: usize| datos.get(i).and_then(texto).unwrap_or_default();
        let titulo = Some(t(2)).filter(|t| !t.trim().is_empty()).unwrap_or_else(|| t(9));
        Some(Visto {
            el: self.clone(),
            papel: t(0),
            subpapel: t(1),
            titulo,
            descripcion: t(3),
            // Un valor que no está llega como un error dentro de un AXValue: no es ni texto ni número.
            valor: datos.get(4).filter(|v| texto(v).is_some() || si(v).is_some()).cloned(),
            sitio: cuadro(datos.get(5), datos.get(6)),
            hijos: datos.get(7).map(elementos).unwrap_or_default(),
            elegido: datos.get(8).and_then(si).unwrap_or(false),
        })
    }

    pub fn poner(&self, cual: &'static str, valor: bool) -> bool {
        let v = CFBoolean::from(valor);
        // SAFETY: los dos objetos viven durante la llamada.
        unsafe { AXUIElementSetAttributeValue(self.puntero(), CFString::from_static_string(cual).as_concrete_TypeRef(), v.as_CFTypeRef()) == 0 }
    }

    pub fn hacer(&self, accion: &'static str) -> bool {
        // SAFETY: igual que arriba. Un aviso que se abre puede tardar en contestar: también cuenta como hecho.
        let r = unsafe { AXUIElementPerformAction(self.puntero(), CFString::from_static_string(accion).as_concrete_TypeRef()) };
        r == 0 || r == NO_RESPONDE
    }

    /// El número de su ventana en la pantalla.
    pub fn ventana(&self) -> Option<u32> {
        let mut id = 0;
        // SAFETY: escribe un número, y solo si lo sabe.
        (unsafe { _AXUIElementGetWindow(self.puntero(), &mut id) } == 0 && id != 0).then_some(id)
    }

    /// ¿No contesta a tiempo?
    pub fn colgado(&self) -> bool {
        self.pedir("AXRole").is_err_and(|e| e == NO_RESPONDE)
    }
}
