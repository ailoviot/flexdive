//! Herramienta de desarrollo: trae el catálogo real de OpenCode (o de un servicio compatible con OpenAI) y muestra
//! cómo lo ordena `nucleo::modelos` y cuál recomienda.
//! Uso: cargo run -p cerebro --example catalogo -- opencode <carpeta>
//!      cargo run -p cerebro --example catalogo -- api <url>        (la clave, si hace falta, en FLEXDIVE_CLAVE_PRUEBA)
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let tipo = args.get(1).map(String::as_str).unwrap_or("opencode");
    let inicio = Instant::now();
    let lista = if tipo == "api" {
        let url = args.get(2).expect("falta la dirección");
        let clave = std::env::var("FLEXDIVE_CLAVE_PRUEBA").ok();
        cerebro::api::catalogo(url, clave.as_deref()).expect("no pude traer la lista")
    } else {
        let carpeta = PathBuf::from(args.get(2).map(String::as_str).unwrap_or("resultados/catalogo"));
        std::fs::create_dir_all(&carpeta).expect("carpeta");
        let exe = cerebro::acp::buscar_opencode().expect("no encuentro OpenCode");
        cerebro::acp::catalogo_opencode_modelos(&exe, &carpeta).expect("OpenCode no devolvió el catálogo")
    };
    println!("{} modelos en {:.1} s", lista.len(), inicio.elapsed().as_secs_f64());
    let medidos = HashMap::new();
    for v in nucleo::modelos::ordenar(&lista, &medidos) {
        let m = &v.modelo;
        println!(
            "{:>6.2} {} {:<45} imágenes={:?} razona={:?} salida={:?} beta={}",
            v.puntos,
            if v.apto { " " } else { "x" },
            m.id,
            m.imagenes,
            m.razona,
            m.costo_salida,
            m.beta
        );
    }
    println!("recomendado: {:?}", nucleo::modelos::recomendado(&lista, &medidos));
    println!("a medir: {:?}", nucleo::modelos::a_medir(&lista, 3));
}
