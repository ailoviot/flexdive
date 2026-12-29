use std::os::unix::net::{UnixListener, UnixStream};
use std::thread;
use std::time::Duration;

use crate::instancia::Instancia;
use crate::so::candado::Turno;

/// Lo que se le espera a la anterior si se está cerrando. Si sigue abierta ya recibió el aviso, así que no retrasa nada.
const CERRANDOSE: Duration = Duration::from_secs(10);

/// El candado dice quién es la primera; el enchufe, en la carpeta de la persona, sirve para despertarla: conectarse basta.
pub fn asegurar_unica(sufijo: &str, al_despertar: impl Fn() + Send + 'static) -> Instancia {
    let enchufe = crate::carpeta_de_recados().join(format!("flexdive-Despertar{sufijo}"));
    let unica = format!("Unica{sufijo}");
    let candado = Turno::pedir(&unica, Duration::ZERO).or_else(|| {
        let _ = UnixStream::connect(&enchufe);
        Turno::pedir(&unica, CERRANDOSE)
    });
    let Some(candado) = candado else { return Instancia::YaAbierta };
    // Vive mientras viva el proceso.
    std::mem::forget(candado);
    // Con el candado en la mano, el que haya es de una que ya se cerró.
    let _ = std::fs::remove_file(&enchufe);
    if let Ok(oyente) = UnixListener::bind(&enchufe) {
        thread::spawn(move || {
            for aviso in oyente.incoming() {
                match aviso {
                    Ok(_) => al_despertar(),
                    Err(_) => thread::sleep(Duration::from_millis(100)),
                }
            }
        });
    }
    Instancia::Primera
}
