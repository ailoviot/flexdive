//! Lo que hace la persona con el ratón y el teclado, en cualquier programa. Lo que envían las manos se distingue: lleva el
//! número del proceso que lo envió, y lo de un aparato de verdad no.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::sleep;
use std::time::Duration;

use anyhow::{Result, anyhow};
use core_foundation::base::TCFType;
use core_foundation::mach_port::CFMachPortRef;
use core_foundation::runloop::{CFRunLoop, kCFRunLoopCommonModes};
use core_graphics::event::{
    CGEvent, CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventType, CallbackResult, EventField,
};

use super::ax;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventTapEnable(grifo: CFMachPortRef, si: bool);
}

pub const TECLA_ESC: i64 = 53;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Que {
    /// Una tecla, por su número (sin las repeticiones de dejarla pulsada).
    Tecla(i64),
    Mover,
    Pulsar,
    Soltar,
}

#[derive(Clone, Copy, Debug)]
pub struct Gesto {
    pub que: Que,
    /// ¿Lo hizo la persona, y no un programa?
    pub suyo: bool,
    pub x: f64,
    pub y: f64,
}

fn gesto(tipo: CGEventType, e: &CGEvent) -> Option<Gesto> {
    let que = match tipo {
        CGEventType::KeyDown if e.get_integer_value_field(EventField::KEYBOARD_EVENT_AUTOREPEAT) != 0 => return None,
        CGEventType::KeyDown => Que::Tecla(e.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE)),
        CGEventType::MouseMoved | CGEventType::LeftMouseDragged => Que::Mover,
        CGEventType::LeftMouseDown => Que::Pulsar,
        CGEventType::LeftMouseUp => Que::Soltar,
        _ => return None,
    };
    let p = e.location();
    Some(Gesto { que, suyo: e.get_integer_value_field(EventField::EVENT_SOURCE_UNIX_PROCESS_ID) == 0, x: p.x, y: p.y })
}

/// Vigila en este hilo, sin volver. `f` dice si se queda con el gesto; solo cuenta con el ratón, y entonces el programa de
/// abajo no lo recibe. Sin el permiso de Accesibilidad espera a que la persona lo dé.
pub fn vigilar(raton: bool, f: impl Fn(Gesto) -> bool + Send + 'static) -> Result<()> {
    while !ax::permitido() {
        sleep(Duration::from_secs(1));
    }
    let (eventos, opciones) = if raton {
        let v = vec![CGEventType::MouseMoved, CGEventType::LeftMouseDragged, CGEventType::LeftMouseDown, CGEventType::LeftMouseUp];
        (v, CGEventTapOptions::Default)
    } else {
        (vec![CGEventType::KeyDown], CGEventTapOptions::ListenOnly)
    };
    let puerto = Arc::new(AtomicUsize::new(0));
    let suyo = puerto.clone();
    let grifo = CGEventTap::new(CGEventTapLocation::Session, CGEventTapPlacement::HeadInsertEventTap, opciones, eventos, move |_, tipo, e| {
        // Si un día tarda, el sistema lo apaga: se vuelve a encender.
        if matches!(tipo, CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput) {
            // SAFETY: el puerto vive tanto como el grifo que llama aquí.
            unsafe { CGEventTapEnable(suyo.load(Ordering::SeqCst) as CFMachPortRef, true) };
            return CallbackResult::Keep;
        }
        if gesto(tipo, e).is_some_and(&f) { CallbackResult::Drop } else { CallbackResult::Keep }
    })
    .map_err(|()| anyhow!("el sistema no dejó vigilar el {}", if raton { "ratón" } else { "teclado" }))?;
    puerto.store(grifo.mach_port().as_concrete_TypeRef() as usize, Ordering::SeqCst);
    let fuente = grifo.mach_port().create_runloop_source(0).map_err(|()| anyhow!("no pude vigilar"))?;
    // SAFETY: es una constante del sistema.
    CFRunLoop::get_current().add_source(&fuente, unsafe { kCFRunLoopCommonModes });
    grifo.enable();
    CFRunLoop::run_current();
    Ok(())
}
