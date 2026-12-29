//! Prueba real de «seguir la orden sin frenarla»: le pide algo al cerebro y, mientras trabaja, le agrega una corrección.
//! Debe llegar un solo final, que ya tenga en cuenta la corrección.
//! cargo run -p cerebro --example agregar -- <manos.exe> <carpeta de trabajo> [ms antes de agregar]
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use cerebro::claude_code::{Ajustes, ClaudeCode, buscar_ejecutable};
use cerebro::{Cerebro, Pedido};
use nucleo::{Config, EventoCerebro};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(manos), Some(carpeta)) = (args.get(1), args.get(2)) else {
        eprintln!("uso: agregar <manos.exe> <carpeta de trabajo> [ms antes de agregar]");
        return;
    };
    let espera: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1_500);
    let carpeta = PathBuf::from(carpeta);
    let _ = std::fs::create_dir_all(&carpeta);
    let config = Config::default();
    let c = ClaudeCode::nuevo(Ajustes {
        ejecutable: buscar_ejecutable("").expect("Claude Code"),
        manos: PathBuf::from(manos),
        modelo: Some(config.cerebro.modelo.clone()),
        esfuerzo: None,
        instrucciones: cerebro::instrucciones::para(&config),
        carpeta: carpeta.clone(),
        registro: carpeta.join("registro.txt"),
    });
    c.preparar();
    let (tx, rx) = mpsc::channel();
    let inicio = Instant::now();
    c.pedir(
        Pedido { texto: "Escríbeme un poema de cuatro versos sobre el mar. No uses herramientas.".into(), captura: None },
        Box::new(move |e| {
            let _ = tx.send(e);
        }),
    )
    .expect("pedir");
    let mut agregado = false;
    let mut finales = 0;
    loop {
        let e = match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(e) => Some(e),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(_) => break,
        };
        let t = inicio.elapsed().as_millis();
        if !agregado && t as u64 >= espera {
            agregado = true;
            let r = c.agregar("Mejor que sea sobre las montañas, no sobre el mar.".into());
            println!("{t:>6} ms  AGREGADO ({r:?})");
        }
        match e {
            Some(EventoCerebro::Termino { respuesta, error, .. }) => {
                finales += 1;
                println!("{t:>6} ms  FINAL {finales} (error {error}): {}", respuesta.replace('\n', " / "));
                // Se espera un poco más por si llegara un segundo final (no debería).
                if let Ok(e2) = rx.recv_timeout(Duration::from_secs(8)) {
                    println!("{:>6} ms  DESPUÉS DEL FINAL: {e2:?}", inicio.elapsed().as_millis());
                }
                break;
            }
            Some(EventoCerebro::Fallo(m)) => {
                println!("{t:>6} ms  FALLO {m}");
                break;
            }
            Some(otro) => println!("{t:>6} ms  {}", format!("{otro:?}").chars().take(110).collect::<String>()),
            None => {}
        }
        if t > 90_000 {
            println!("sin final en 90 s");
            break;
        }
    }
}
