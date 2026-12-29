//! `manos`: servidor MCP por stdio que el cerebro arranca para actuar en el PC.
//! `manos --probar` hace una revisión sin tocar nada: pantallas, ventanas, medios y controles de la ventana activa.

use manos::{dominio, herramientas, medios, sistema};
use rmcp::ServiceExt;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    sistema::activar_dpi();
    if std::env::args().any(|a| a == "--probar") {
        return probar();
    }
    sistema::vigilar_esc();
    sistema::anotar("INICIO", "manos listas (Esc dos veces frena)");
    let servicio = herramientas::Manos::new().serve(rmcp::transport::stdio()).await?;
    servicio.waiting().await?;
    sistema::anotar("FIN", "el cerebro cerró la conexión");
    Ok(())
}

/// Revisión de solo lectura: no mueve el ratón ni pulsa teclas.
fn probar() -> anyhow::Result<()> {
    let marco = sistema::marco_principal(1366)?;
    println!(
        "Pantalla principal: {}×{} en ({}, {}); marco {}×{}",
        marco.ancho_pantalla, marco.alto_pantalla, marco.origen_x, marco.origen_y, marco.ancho, marco.alto
    );
    let (jpg, _) = sistema::capturar(1366)?;
    println!("Captura JPEG: {} KB", jpg.len() / 1024);
    let ventanas = sistema::ventanas();
    println!("Ventanas de usuario: {}", ventanas.len());
    for v in ventanas.iter().take(12) {
        println!("  {} · {} · «{}»{}", v.id, v.programa, dominio::recortar(&v.titulo, 70), if v.activa { " (activa)" } else { "" });
    }
    match medios::listar() {
        Ok(lista) => {
            println!("Medios: {}", lista.len());
            for m in lista {
                println!("  {} · «{}» {}{}", m.app, dominio::recortar(&m.titulo, 60), m.artista, if m.sonando { " (sonando)" } else { "" });
            }
        }
        Err(e) => println!("Medios: error {e}"),
    }
    let t = std::time::Instant::now();
    let l = sistema::leer_interfaz(&marco, None, 40)?;
    println!("Leer la ventana activa tardó {} ms", t.elapsed().as_millis());
    print!("{}", dominio::formatear_lista(&l.titulo, &l.elementos, l.recortados));
    Ok(())
}
