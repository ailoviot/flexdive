//! Herramienta de desarrollo: retrata solo una ventana (por su título) con un margen, sin el resto de la pantalla.
//! Uso: cargo run --release -p manos --example retratar -- "flexDive" salida.png [margen]

use anyhow::{Context, Result, bail};
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowRect};
use windows::core::HSTRING;

pub fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (titulo, salida) = match args.as_slice() {
        [t, s, ..] => (t.clone(), s.clone()),
        _ => bail!("uso: retratar <título> <salida.png> [margen]"),
    };
    let margen: i32 = args.get(2).and_then(|m| m.parse().ok()).unwrap_or(24);
    manos::sistema::activar_dpi();
    let h = unsafe { FindWindowW(None, &HSTRING::from(titulo.as_str())) }.context("no encuentro esa ventana")?;
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r)? };
    let monitor = xcap::Monitor::all()?
        .into_iter()
        .find(|m| m.is_primary().unwrap_or(false))
        .context("sin pantalla principal")?;
    let (mx, my) = (monitor.x()?, monitor.y()?);
    let img = monitor.capture_image()?;
    let x0 = (r.left - margen - mx).clamp(0, img.width() as i32) as u32;
    let y0 = (r.top - margen - my).clamp(0, img.height() as i32) as u32;
    let x1 = (r.right + margen - mx).clamp(0, img.width() as i32) as u32;
    let y1 = (r.bottom + margen - my).clamp(0, img.height() as i32) as u32;
    let recorte = image::imageops::crop_imm(&img, x0, y0, x1 - x0, y1 - y0).to_image();
    recorte.save(&salida)?;
    println!("{},{} {}x{}", r.left, r.top, r.right - r.left, r.bottom - r.top);
    Ok(())
}
