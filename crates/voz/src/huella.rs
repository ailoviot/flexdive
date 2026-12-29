//! La huella de la voz de cada frase (`escucha.exe --huella`), en su propio proceso y su propio hilo: se calcula a la vez
//! que la transcripción, así que no la hace esperar. Si no está lista a tiempo, la frase sigue sin ella.

use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use nucleo::quien::Huella;

use crate::motor::Proceso;

/// Con esto basta para reconocerla; más audio solo tardaría más.
const MUESTRAS: usize = 4 * crate::vad::HZ as usize;
/// Lo que se espera, como mucho, cuando el texto ya está.
const ESPERA: Duration = Duration::from_millis(60);

struct Pedido {
    audio: Vec<f32>,
    respuesta: mpsc::Sender<Huella>,
}

/// Una huella que se está calculando.
pub struct Pendiente(mpsc::Receiver<Huella>);

impl Pendiente {
    pub fn esperar(self) -> Option<Huella> {
        self.0.recv_timeout(ESPERA).ok()
    }
}

pub struct Huellas(Option<mpsc::Sender<Pedido>>);

impl Huellas {
    /// `None`: sin huellas (falta el modelo o no se quieren).
    pub fn nuevas(programa_y_modelo: Option<(PathBuf, PathBuf)>) -> Huellas {
        Huellas(programa_y_modelo.map(|(exe, modelo)| {
            let (tx, rx) = mpsc::channel::<Pedido>();
            thread::spawn(move || {
                let Ok(mut p) = Proceso::lanzar(&exe, &["--huella".as_ref(), modelo.as_os_str(), "1".as_ref()]) else { return };
                while let Ok(primero) = rx.recv() {
                    // Solo sirve el último: los anteriores eran pausas dentro de la misma frase.
                    let pedido = rx.try_iter().last().unwrap_or(primero);
                    let Ok(linea) = p.pedir(&pedido.audio, "") else { return };
                    if let Some(h) = leer(&linea) {
                        let _ = pedido.respuesta.send(h);
                    }
                }
            });
            tx
        }))
    }

    pub fn pedir(&self, audio: &[f32]) -> Pendiente {
        let (tx, rx) = mpsc::channel();
        if let Some(cola) = &self.0 {
            // Con los primeros segundos tal cual, la voz que sonaba antes que la tuya te hacía parecer otra persona: 29 de 60
            // reconocidas; con la más cercana, 58 (`herramientas/medir_parte_fuerte.py`, 27-12).
            let mut audio = crate::cercana::parte_cercana(audio);
            audio.truncate(MUESTRAS);
            let _ = cola.send(Pedido { audio, respuesta: tx });
        }
        Pendiente(rx)
    }
}

fn leer(linea: &str) -> Option<Huella> {
    let numeros = linea.trim_end().strip_prefix("HUELLA\t")?.split_once('\t')?.1;
    Huella::nueva(numeros.split(' ').map(str::parse).collect::<Result<_, _>>().ok()?)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lee_la_huella() {
        assert_eq!(leer("HUELLA\t27\t0.6 0.8\r\n"), Huella::nueva(vec![3.0, 4.0]));
        // Demasiado corta, rota u otra cosa.
        assert_eq!(leer("HUELLA\t0\t\n"), None);
        assert_eq!(leer("HUELLA\t5\t0.1 x\n"), None);
        assert_eq!(leer("TEXTO\t0\t5\t1\thola\n"), None);
    }

    #[test]
    fn sin_modelo_no_hace_esperar() {
        let t = std::time::Instant::now();
        assert_eq!(Huellas::nuevas(None).pedir(&[0.0; 16_000]).esperar(), None);
        assert!(t.elapsed() < ESPERA);
    }
}
