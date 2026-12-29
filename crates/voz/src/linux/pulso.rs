//! Quién graba, preguntado a PulseAudio con su propia biblioteca. Se carga al usarla: en un equipo que no la tenga,
//! flexDive se abre igual. Las estructuras son las de `pulse/introspect.h` (estables desde la 1.0), hasta lo que se lee.

use std::collections::HashSet;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

type P = *mut c_void;

const LISTO: c_int = 4;
const FALLO: c_int = 5;
const SIN_ARRANCARLO: c_int = 1;
const NINGUNO: u32 = u32::MAX;
const PLAZO: Duration = Duration::from_millis(500);
const RTLD_NOW: c_int = 2;

#[repr(C)]
struct Muestra {
    formato: c_int,
    hz: u32,
    canales: u8,
}

#[repr(C)]
struct Canales {
    cuantos: u8,
    cuales: [c_int; 32],
}

#[repr(C)]
struct Volumen {
    canales: u8,
    valores: [u32; 32],
}

/// `pa_source_info`: una entrada (un micrófono, o el «monitor» de una salida).
#[repr(C)]
struct Entrada {
    nombre: *const c_char,
    indice: u32,
    descripcion: *const c_char,
    muestra: Muestra,
    canales: Canales,
    modulo: u32,
    volumen: Volumen,
    muda: c_int,
    monitor_de: u32,
}

/// `pa_source_output_info`: un programa que graba.
#[repr(C)]
struct Grabacion {
    indice: u32,
    nombre: *const c_char,
    modulo: u32,
    cliente: u32,
    entrada: u32,
    muestra: Muestra,
    canales: Canales,
    demora: u64,
    demora_entrada: u64,
    remuestreo: *const c_char,
    controlador: *const c_char,
    datos: P,
    en_pausa: c_int,
}

type Lista<T> = extern "C" fn(P, *const T, c_int, P);

unsafe extern "C" {
    fn dlopen(nombre: *const c_char, modo: c_int) -> P;
    fn dlsym(de: P, nombre: *const c_char) -> P;
}

macro_rules! funciones {
    ($($campo:ident = $nombre:literal: fn($($t:ty),*) $(-> $r:ty)?;)*) => {
        struct Pulso { $($campo: unsafe extern "C" fn($($t),*) $(-> $r)?,)* }
        impl Pulso {
            fn cargar() -> Option<Self> {
                // SAFETY: nombres acabados en cero; cada función se usa con la firma de sus cabeceras; la biblioteca no se cierra.
                unsafe {
                    let b = dlopen(c"libpulse.so.0".as_ptr(), RTLD_NOW);
                    if b.is_null() {
                        return None;
                    }
                    Some(Self { $($campo: {
                        let f = dlsym(b, $nombre.as_ptr());
                        if f.is_null() {
                            return None;
                        }
                        std::mem::transmute::<P, unsafe extern "C" fn($($t),*) $(-> $r)?>(f)
                    },)* })
                }
            }
        }
    };
}

funciones! {
    bucle = c"pa_mainloop_new": fn() -> P;
    bucle_api = c"pa_mainloop_get_api": fn(P) -> P;
    preparar = c"pa_mainloop_prepare": fn(P, c_int) -> c_int;
    esperar = c"pa_mainloop_poll": fn(P) -> c_int;
    repartir = c"pa_mainloop_dispatch": fn(P) -> c_int;
    soltar_bucle = c"pa_mainloop_free": fn(P);
    contexto = c"pa_context_new": fn(P, *const c_char) -> P;
    conectar = c"pa_context_connect": fn(P, *const c_char, c_int, P) -> c_int;
    estado = c"pa_context_get_state": fn(P) -> c_int;
    desconectar = c"pa_context_disconnect": fn(P);
    soltar_contexto = c"pa_context_unref": fn(P);
    entradas = c"pa_context_get_source_info_list": fn(P, Lista<Entrada>, P) -> P;
    grabaciones = c"pa_context_get_source_output_info_list": fn(P, Lista<Grabacion>, P) -> P;
    soltar_operacion = c"pa_operation_unref": fn(P);
    dato = c"pa_proplist_gets": fn(P, *const c_char) -> *const c_char;
}

/// Lo que van dejando las respuestas.
struct Visto {
    pulso: &'static Pulso,
    monitores: HashSet<u32>,
    graban: Vec<(u32, String)>,
    faltan: u32,
}

extern "C" fn ver_entrada(_c: P, e: *const Entrada, fin: c_int, visto: P) {
    // SAFETY: `visto` es el de `preguntar`, que vive hasta soltar el bucle; `e` vale durante la llamada si no es el fin.
    unsafe {
        let visto = &mut *visto.cast::<Visto>();
        match e.as_ref() {
            Some(e) if fin == 0 && e.monitor_de != NINGUNO => drop(visto.monitores.insert(e.indice)),
            Some(_) if fin == 0 => {}
            _ => visto.faltan = visto.faltan.saturating_sub(1),
        }
    }
}

extern "C" fn ver_grabacion(_c: P, g: *const Grabacion, fin: c_int, visto: P) {
    // SAFETY: igual que arriba; los textos de PulseAudio terminan en cero.
    unsafe {
        let visto = &mut *visto.cast::<Visto>();
        match g.as_ref() {
            Some(g) if fin == 0 => {
                let dato = |cual: &CStr| {
                    let t = (visto.pulso.dato)(g.datos, cual.as_ptr());
                    (!t.is_null()).then(|| CStr::from_ptr(t).to_string_lossy().into_owned())
                };
                let programa = dato(c"application.process.binary").or_else(|| dato(c"application.name"));
                if let Some(p) = programa.filter(|_| g.en_pausa == 0 && !g.datos.is_null()) {
                    visto.graban.push((g.entrada, p));
                }
            }
            _ => visto.faltan = visto.faltan.saturating_sub(1),
        }
    }
}

/// Los programas que graban de un micrófono. Quien graba lo que suena (nuestro eco, un grabador de pantalla) no cuenta.
pub fn grabando() -> Option<Vec<String>> {
    static PULSO: OnceLock<Option<Pulso>> = OnceLock::new();
    let p = PULSO.get_or_init(Pulso::cargar).as_ref()?;
    let mut visto = Visto { pulso: p, monitores: HashSet::new(), graban: Vec::new(), faltan: 2 };
    // SAFETY: el bucle y el contexto se usan solo en este hilo y se sueltan antes que `visto`, al que apuntan los avisos.
    let bien = unsafe {
        let bucle = (p.bucle)();
        let contexto = (p.contexto)((p.bucle_api)(bucle), c"flexDive".as_ptr());
        let bien = !contexto.is_null() && preguntar(p, bucle, contexto, (&raw mut visto).cast());
        if !contexto.is_null() {
            (p.desconectar)(contexto);
            (p.soltar_contexto)(contexto);
        }
        (p.soltar_bucle)(bucle);
        bien
    };
    let Visto { monitores, graban, .. } = visto;
    bien.then(|| graban.into_iter().filter(|(e, _)| !monitores.contains(e)).map(|(_, p)| p).collect())
}

unsafe fn preguntar(p: &Pulso, bucle: P, contexto: P, visto: P) -> bool {
    let limite = Instant::now() + PLAZO;
    // SAFETY: lo garantiza `grabando`.
    unsafe {
        let girar = || Instant::now() < limite && (p.preparar)(bucle, 50_000) >= 0 && (p.esperar)(bucle) >= 0 && (p.repartir)(bucle) >= 0;
        if (p.conectar)(contexto, std::ptr::null(), SIN_ARRANCARLO, std::ptr::null_mut()) < 0 {
            return false;
        }
        loop {
            match (p.estado)(contexto) {
                LISTO => break,
                e if e >= FALLO => return false,
                _ if !girar() => return false,
                _ => {}
            }
        }
        for o in [(p.entradas)(contexto, ver_entrada, visto), (p.grabaciones)(contexto, ver_grabacion, visto)] {
            if o.is_null() {
                return false;
            }
            (p.soltar_operacion)(o);
        }
        while (*visto.cast::<Visto>()).faltan > 0 {
            if (p.estado)(contexto) != LISTO || !girar() {
                return false;
            }
        }
        true
    }
}
