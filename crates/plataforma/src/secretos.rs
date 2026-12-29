//! Las claves de la persona: en su usuario del sistema, nunca en la configuración ni en la carpeta de flexDive.

use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;

static CAMBIARON: AtomicBool = AtomicBool::new(false);

/// Ya se pueden leer claves que antes no: la persona abrió su llavero (Linux).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn avisar_cambio() {
    CAMBIARON.store(true, Ordering::SeqCst);
}

/// ¿Hay claves nuevas desde la última vez que se preguntó?
pub fn cambiaron() -> bool {
    CAMBIARON.swap(false, Ordering::SeqCst)
}

/// Como se llamaba esa clave cuando flexDive era ControDesk.
fn de_antes(nombre: &str) -> Option<String> {
    nombre.strip_prefix("FLEXDIVE_").map(|r| format!("CONTRODESK_{r}"))
}

pub fn guardar(nombre: &str, valor: &str) -> Result<()> {
    crate::so::secretos::guardar(nombre, valor)?;
    // Ya está con su nombre nuevo: la antigua sobra.
    de_antes(nombre).map_or(Ok(()), |n| crate::so::secretos::borrar(&n))
}

/// Borrar una que no está no es un error.
pub fn borrar(nombre: &str) -> Result<()> {
    crate::so::secretos::borrar(nombre)?;
    de_antes(nombre).map_or(Ok(()), |n| crate::so::secretos::borrar(&n))
}

/// La guardada (aunque flexDive se haya abierto antes) o, si no, la del entorno con que se abrió. Nunca vacía. Vale también la
/// que guardaste cuando se llamaba ControDesk.
pub fn leer(nombre: &str) -> Option<String> {
    leer_una(nombre).or_else(|| leer_una(&de_antes(nombre)?))
}

fn leer_una(nombre: &str) -> Option<String> {
    crate::so::secretos::leer(nombre)
        .or_else(|| std::env::var(nombre).ok())
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Escribe, lee y borra una variable de prueba en tu usuario (no una clave): `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn guarda_lee_y_borra_en_el_usuario() {
        let nombre = "FLEXDIVE_PRUEBA_TEMPORAL";
        guardar(nombre, "abc-123").unwrap();
        assert_eq!(leer(nombre).as_deref(), Some("abc-123"));
        borrar(nombre).unwrap();
        assert_eq!(leer(nombre), None);
        borrar(nombre).unwrap();
        // La de antes se lee y, al guardar otra, se va.
        let antes = "CONTRODESK_PRUEBA_TEMPORAL";
        crate::so::secretos::guardar(antes, "vieja").unwrap();
        assert_eq!(leer(nombre).as_deref(), Some("vieja"));
        guardar(nombre, "nueva").unwrap();
        assert_eq!((leer(nombre).as_deref(), crate::so::secretos::leer(antes)), (Some("nueva"), None));
        borrar(nombre).unwrap();
        assert_eq!(leer(nombre), None);
    }
}
