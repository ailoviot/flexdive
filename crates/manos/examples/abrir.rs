//! Herramienta de desarrollo: abre algo como lo hace flexDive (en un hilo aparte, sin COM).
//! Uso: abrir <objetivo>
fn main() {
    let objetivo = std::env::args().nth(1).unwrap_or_else(|| "mspaint".into());
    let h = std::thread::spawn(move || manos::sistema::abrir(&objetivo, None));
    println!("{:?}", h.join().unwrap());
}
