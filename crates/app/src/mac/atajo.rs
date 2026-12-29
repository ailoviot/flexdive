//! El atajo, por el registro de atajos del sistema: no pide permisos y no ve ninguna otra tecla. Se registra y se suelta en
//! el hilo de la interfaz.

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::{Mutex, Once};

use crate::atajo::{Atajo, SinAtajo, Tecla};

#[repr(C)]
#[derive(Clone, Copy)]
struct Marca {
    firma: u32,
    id: u32,
}

#[repr(C)]
struct Suceso {
    clase: u32,
    cual: u32,
}

type Aviso = extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(a: *mut c_void, f: Aviso, cuantos: usize, sucesos: *const Suceso, dato: *mut c_void, salida: *mut *mut c_void) -> i32;
    fn RegisterEventHotKey(tecla: u32, modificadores: u32, marca: Marca, a: *mut c_void, opciones: u32, salida: *mut *mut c_void) -> i32;
    fn UnregisterEventHotKey(cual: *mut c_void) -> i32;
}

const MARCA: Marca = Marca { firma: u32::from_be_bytes(*b"flxD"), id: 1 };
const AL_PULSAR_ATAJO: Suceso = Suceso { clase: u32::from_be_bytes(*b"keyb"), cual: 5 };
const YA_LO_TIENE_OTRO: i32 = -9878;

static AL_PULSAR: Mutex<Option<Box<dyn Fn() + Send>>> = Mutex::new(None);

extern "C" fn pulsado(_: *mut c_void, _: *mut c_void, _: *mut c_void) -> i32 {
    if let Ok(f) = AL_PULSAR.lock()
        && let Some(f) = f.as_ref()
    {
        f();
    }
    0
}

pub struct Registrado(*mut c_void);

impl Registrado {
    pub fn soltar(&self) {
        // SAFETY: lo dio `RegisterEventHotKey`, y la app suelta cada atajo una sola vez.
        unsafe { UnregisterEventHotKey(self.0) };
        if let Ok(mut f) = AL_PULSAR.lock() {
            *f = None;
        }
    }
}

/// El número de la tecla: el sitio que ocupa en el teclado.
fn numero(t: Tecla) -> Option<u32> {
    const LETRAS: &[u8; 36] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    const NUMEROS: [u32; 36] = [
        0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13, 7, 16, 6, 29, 18, 19, 20, 21, 23, 22, 26, 28, 25,
    ];
    const FUNCIONES: [u32; 12] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111];
    match t {
        Tecla::Espacio => Some(49),
        Tecla::Enter => Some(36),
        Tecla::Caracter(c) => LETRAS.iter().position(|l| char::from(*l) == c.to_ascii_uppercase()).map(|i| NUMEROS[i]),
        Tecla::F(n) => FUNCIONES.get(usize::from(n).checked_sub(1)?).copied(),
    }
}

/// «Win» es aquí la tecla Cmd.
fn modificadores(a: &Atajo) -> u32 {
    [(a.win, 0x100), (a.mayus, 0x200), (a.alt, 0x800), (a.ctrl, 0x1000)].iter().filter(|(si, _)| *si).map(|(_, m)| m).sum()
}

pub fn registrar(atajo: &Atajo, al_pulsar: impl Fn() + Send + 'static) -> Result<Registrado, SinAtajo> {
    static AVISAR: Once = Once::new();
    let tecla = numero(atajo.tecla).ok_or_else(|| SinAtajo::NoSePuede("esa tecla no vale para un atajo".into()))?;
    let mut cual = null_mut();
    // SAFETY: las estructuras viven durante las llamadas; `pulsado` es una función fija y no usa ningún dato.
    let r = unsafe {
        let a = GetApplicationEventTarget();
        AVISAR.call_once(|| {
            InstallEventHandler(a, pulsado, 1, &AL_PULSAR_ATAJO, null_mut(), null_mut());
        });
        RegisterEventHotKey(tecla, modificadores(atajo), MARCA, a, 0, &mut cual)
    };
    match r {
        0 => {
            if let Ok(mut f) = AL_PULSAR.lock() {
                *f = Some(Box::new(al_pulsar));
            }
            Ok(Registrado(cual))
        }
        YA_LO_TIENE_OTRO => Err(SinAtajo::Ocupado("lo usa otro programa".into())),
        e => Err(SinAtajo::NoSePuede(format!("el sistema respondió {e}"))),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::atajo::parsear;

    #[test]
    fn las_teclas_en_su_sitio() {
        let de = |t| parsear(t).map(|a| (numero(a.tecla), modificadores(&a))).unwrap();
        assert_eq!(de("ctrl+alt+espacio"), (Some(49), 0x1800));
        assert_eq!(de("win+shift+k"), (Some(40), 0x300));
        assert_eq!(de("alt+f9"), (Some(101), 0x800));
        assert_eq!((de("ctrl+0").0, de("ctrl+9").0, de("ctrl+z").0), (Some(29), Some(25), Some(6)));
    }
}
