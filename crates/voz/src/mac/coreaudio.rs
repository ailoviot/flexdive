//! Quién tiene abierto el micrófono, según CoreAudio (macOS 14.2 o más nuevo; antes no se puede saber).

use std::ffi::{CStr, c_char, c_void};

unsafe extern "C" {
    fn mac_grabando(ver: extern "C" fn(*mut c_void, *const c_char), dato: *mut c_void);
}

pub(super) fn grabando() -> Vec<String> {
    extern "C" fn ver(dato: *mut c_void, programa: *const c_char) {
        // SAFETY: `dato` es el vector de abajo, que vive durante toda la llamada, y el nombre termina en cero.
        let (v, programa) = unsafe { (&mut *dato.cast::<Vec<String>>(), CStr::from_ptr(programa)) };
        v.push(programa.to_string_lossy().into_owned());
    }
    let mut v: Vec<String> = Vec::new();
    // SAFETY: solo llama a `ver` antes de volver.
    unsafe { mac_grabando(ver, (&raw mut v).cast()) };
    v
}
