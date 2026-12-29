//! Herramienta de desarrollo: lista los programas del menú Inicio y cuál elegiría para cada nombre.
//! Uso: programas [nombre…]
fn main() {
    let t = std::time::Instant::now();
    let lista = manos::sistema::programas();
    println!("{} programas en {} ms", lista.len(), t.elapsed().as_millis());
    for pedido in std::env::args().skip(1) {
        let r = manos::dominio::elegir_programa(&lista, &pedido);
        println!("«{pedido}» → {:?}", r.map(|p| (&p.nombre, &p.id)));
    }
}
