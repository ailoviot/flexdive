//! Herramienta de desarrollo que mide cosas propias de Windows: está en `windows/retratar.rs`.
#[cfg(windows)]
#[path = "windows/retratar.rs"]
mod herramienta;

#[cfg(windows)]
fn main() -> impl std::process::Termination {
    herramienta::main()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("esta herramienta solo funciona en Windows");
}
