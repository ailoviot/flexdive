//! Prueba de las pestañas con un navegador aparte (lo prepara `herramientas/probar_pestanas.py`). Solo toca las de ese sitio.
//! cargo run -p manos --example pestanas -- ir|mostrar|cerrar|cerrar_titulo|cuantas <dirección, nombre o título>
use std::time::Instant;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (que, valor) = (a[1].as_str(), a.get(2).cloned().unwrap_or_default());
    let t = Instant::now();
    let r = match que {
        "ir" => format!("{:?}", manos::navegador::ir(&valor, false)),
        "abre" => format!("{:?}", manos::navegador::ir(&valor, true)),
        "mostrar" => format!("{:?}", manos::navegador::mostrar(&valor)),
        "cerrar" => format!("{:?}", manos::navegador::cerrar(&valor)),
        "cerrar_titulo" => format!("{:?}", manos::navegador::cerrar_titulo(&valor)),
        // Solo cuántas hay por ventana: los títulos son de la persona.
        _ => format!("{:?}", manos::navegador::lista().iter().map(|(_, p)| (p.len(), p.iter().filter(|x| x.1).count())).collect::<Vec<_>>()),
    };
    println!("{r} · {} ms", t.elapsed().as_millis());
}
