//! Herramienta de desarrollo: qué ventanas abiertas encajan con un nombre dicho (solo lee, no toca nada).
//! Uso: cargo run -p manos --example encajan -- WhatsApp Paint Chrome
fn main() {
    for nombre in std::env::args().skip(1) {
        let lista = manos::sistema::buscar_ventanas(&nombre);
        println!("«{nombre}»: {} ventana(s)", lista.len());
        for c in lista {
            println!("   {} · {} · pestaña: {}", c.ventana.programa, c.ventana.titulo, c.pestana);
        }
    }
    if let Some(d) = manos::sistema::ventana_de_delante() {
        println!("delante: {} · {} · pestaña: {}", d.ventana.programa, d.ventana.titulo, d.pestana);
    }
}
