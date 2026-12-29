//! Herramienta de desarrollo: el primer vídeo de YouTube para una búsqueda (sin abrir nada) y cuánto tarda.
//! Uso: youtube "podcast paranormal"
fn main() {
    let consulta = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let t = std::time::Instant::now();
    let r = manos::youtube::primer_video(&consulta);
    println!("{:?} en {} ms", r, t.elapsed().as_millis());
}
