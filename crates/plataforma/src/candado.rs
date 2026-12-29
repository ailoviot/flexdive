//! Un turno compartido entre los programas de flexDive (la app y las manos): lo tiene uno a la vez.

use std::time::Duration;

/// Se suelta al salir de alcance.
pub struct Turno(#[allow(dead_code, reason = "vale por lo que hace al soltarse")] crate::so::candado::Turno);

impl Turno {
    /// Espera su turno. `None` si no llega a tiempo o el sistema no lo da.
    pub fn pedir(nombre: &str, espera: Duration) -> Option<Self> {
        crate::so::candado::Turno::pedir(nombre, espera).map(Self)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn pasan_de_uno_en_uno() {
        use std::sync::atomic::{AtomicU32, Ordering};
        static DENTRO: AtomicU32 = AtomicU32::new(0);
        let hilos: Vec<_> = (0..8)
            .map(|_| {
                std::thread::spawn(|| {
                    let _turno = Turno::pedir("Prueba", Duration::from_secs(10)).expect("turno");
                    assert_eq!(DENTRO.fetch_add(1, Ordering::SeqCst), 0, "dos a la vez");
                    std::thread::sleep(Duration::from_millis(5));
                    DENTRO.fetch_sub(1, Ordering::SeqCst);
                })
            })
            .collect();
        hilos.into_iter().for_each(|h| h.join().expect("hilo"));
    }
}
