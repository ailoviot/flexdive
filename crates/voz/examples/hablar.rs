//! Prueba de la boca: dice un texto con la voz natural (y, con FISH_PRUEBA=<clave>, primero con Fish Audio).
//! cargo run -p voz --example hablar -- <boca.exe> <carpeta del modelo> [voz F1..M5] [texto]
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use nucleo::Idioma;
use voz::fish::AjustesFish;
use voz::natural::AjustesNatural;
use voz::{AjustesBoca, Boca};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(exe), Some(modelo)) = (args.get(1), args.get(2)) else {
        eprintln!("uso: hablar <boca.exe> <carpeta del modelo> [voz] [texto]");
        return;
    };
    let voz = args.get(3).cloned().unwrap_or_else(|| "F1".into());
    let texto = args.get(4).cloned().unwrap_or_else(|| "Listo, ya está sonando.".into());
    let boca = Boca::nueva();
    let inicio = Instant::now();
    boca.al_avisar(move |m| println!("{:>6} ms  VOZ {m}", inicio.elapsed().as_millis()));
    let fish = std::env::var("FISH_PRUEBA")
        .ok()
        .map(|clave| AjustesFish { clave, voz: String::new(), modelo: "s3-pro".into(), velocidad: 1.0 });
    boca.ajustar(AjustesBoca {
        natural: Some(AjustesNatural {
            exe: PathBuf::from(exe),
            modelo: PathBuf::from(modelo),
            voz,
            velocidad: 1.0,
            hilos: std::env::var("HILOS").ok().and_then(|h| h.parse().ok()).unwrap_or(2),
        }),
        fish,
        // SALIDA=«Altavoces (Realtek(R) Audio)» para sonar por esa salida.
        salida: std::env::var("SALIDA").unwrap_or_default(),
    });
    let (tx, rx) = mpsc::channel();
    let pedido = Instant::now();
    boca.hablar(&texto, Idioma::Es, "", move || {
        let _ = tx.send(());
    });
    match rx.recv_timeout(Duration::from_secs(30)) {
        Ok(()) => println!("terminó de hablar a los {} ms del pedido", pedido.elapsed().as_millis()),
        Err(_) => println!("no avisó el final en 30 s"),
    }
}
