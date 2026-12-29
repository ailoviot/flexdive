use std::fs::File;
use std::thread;
use std::time::{Duration, Instant};

/// Un archivo bloqueado: el sistema lo suelta solo si el programa se cierra.
pub struct Turno(File);

impl Turno {
    pub fn pedir(nombre: &str, espera: Duration) -> Option<Self> {
        let archivo = File::create(crate::carpeta_de_recados().join(format!("flexdive-{nombre}.turno"))).ok()?;
        let limite = Instant::now() + espera;
        while archivo.try_lock().is_err() {
            if Instant::now() >= limite {
                return None;
            }
            thread::sleep(Duration::from_millis(5));
        }
        Some(Self(archivo))
    }
}

impl Drop for Turno {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}
