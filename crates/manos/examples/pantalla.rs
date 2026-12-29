//! Herramienta de desarrollo: guarda la pantalla principal entera (píxeles reales) en un PNG.
//! Uso: cargo run --release -p manos --example pantalla -- salida.png
use anyhow::{Context, Result};

fn main() -> Result<()> {
    let salida = std::env::args().nth(1).context("uso: pantalla <salida.png>")?;
    manos::sistema::activar_dpi();
    let monitor = xcap::Monitor::all()?.into_iter().find(|m| m.is_primary().unwrap_or(false)).context("sin pantalla")?;
    monitor.capture_image()?.save(&salida)?;
    Ok(())
}
