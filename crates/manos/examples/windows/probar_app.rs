//! Herramienta de desarrollo: usa flexDive como una persona (toca el punto de arriba, escribe la orden y
//! pulsa Enter), anota con su hora cada cambio de lo que muestra la cápsula y la va retratando.
//! Uso: cargo run --release -p manos --example probar_app -- "pausa" <segundos> <carpeta> [si|no]
//!      (con si|no pulsa ese botón cuando aparezca la pregunta de permiso; con la orden "--atajo" pulsa Ctrl+Alt+N;
//!       con "--botones=Ajustes,Mujer 3" pulsa esos botones por su nombre y, tras cada uno, retrata y anota lo que
//!       muestra; con "--encima" pasa el ratón sobre el punto sin tocarlo y cuenta lo que muestra)
//! Mientras trabaja, flexDive no sale en las capturas (está protegido): en esos retratos no se ve nada,
//! pero el texto sí queda anotado.

use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use manos::dominio::Tecla;
use manos::sistema::{self, Boton};
use uiautomation::UIAutomation;
use uiautomation::types::Handle;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowRect};
use windows::core::HSTRING;

fn ventana() -> Result<(HWND, RECT)> {
    // Una copia de prueba se llama «flexDive.prueba» (FLEXDIVE_VENTANA elige cuál).
    let titulo = std::env::var("FLEXDIVE_VENTANA").unwrap_or_else(|_| "flexDive".into());
    let h = unsafe { FindWindowW(None, &HSTRING::from(titulo)) }.context("flexDive no está abierto")?;
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r)? };
    Ok((h, r))
}

fn retratar(r: &RECT, salida: &str) -> Result<()> {
    let m = 16;
    let monitor = xcap::Monitor::all()?.into_iter().find(|m| m.is_primary().unwrap_or(false)).context("sin pantalla")?;
    let img = monitor.capture_image()?;
    let (mx, my) = (monitor.x()?, monitor.y()?);
    let x0 = (r.left - m - mx).clamp(0, img.width() as i32) as u32;
    let y0 = (r.top - my).clamp(0, img.height() as i32) as u32;
    let x1 = (r.right + m - mx).clamp(0, img.width() as i32) as u32;
    let y1 = (r.bottom + m - my).clamp(0, img.height() as i32) as u32;
    image::imageops::crop_imm(&img, x0, y0, x1 - x0, y1 - y0).to_image().save(salida)?;
    Ok(())
}

/// Busca un elemento de flexDive por su nombre accesible y lo pulsa como una persona.
fn pulsar_boton(h: HWND, nombre: &str) -> Result<bool> {
    let a = UIAutomation::new()?;
    let raiz = a.element_from_handle(Handle::from(h.0 as isize))?;
    let Ok(boton) = a.create_matcher().from(raiz).name(nombre).timeout(300).find_first() else { return Ok(false) };
    let r = boton.get_bounding_rectangle()?;
    sistema::clic((r.get_left() + r.get_right()) / 2, (r.get_top() + r.get_bottom()) / 2, Boton::Izquierdo, false)?;
    Ok(true)
}

/// Todo el texto que flexDive expone ahora mismo (fase, línea de estado, botones).
fn leer(h: HWND) -> String {
    let Ok(a) = UIAutomation::new() else { return String::new() };
    let Ok(raiz) = a.element_from_handle(Handle::from(h.0 as isize)) else { return String::new() };
    let Ok(todos) = a.create_matcher().from(raiz).timeout(0).find_all() else { return String::new() };
    todos.iter().filter_map(|e| e.get_name().ok()).filter(|n| !n.trim().is_empty()).collect::<Vec<_>>().join(" | ")
}

pub fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (orden, segundos, carpeta, respuesta) = match args.as_slice() {
        [o, s, c] => (o, s, c, None),
        [o, s, c, r] => (o, s, c, Some(if r == "si" { "Sí" } else { "No" })),
        _ => bail!("uso: probar_app <orden> <segundos> <carpeta> [si|no]"),
    };
    let mut respondida = false;
    let segundos: u64 = segundos.parse()?;
    std::fs::create_dir_all(carpeta)?;
    sistema::activar_dpi();

    if let Some(nombres) = orden.strip_prefix("--botones=") {
        for (n, nombre) in nombres.split(',').enumerate() {
            let (h, _) = ventana()?;
            let ok = pulsar_boton(h, nombre)?;
            std::thread::sleep(Duration::from_millis(segundos * 1000));
            let (_, r) = ventana()?;
            retratar(&r, &format!("{carpeta}/boton-{n:02}.png"))?;
            println!("«{nombre}»: {}", if ok { "pulsado" } else { "no encontrado" });
            if let Ok((h, _)) = ventana() {
                println!("    {}", leer(h));
            }
        }
        return Ok(());
    }

    if orden == "--encima" {
        // Pasa el ratón por encima del punto (sin tocarlo), cuenta lo que muestra y luego se aparta.
        use enigo::{Coordinate, Enigo, Mouse, Settings};
        let mut e = Enigo::new(&Settings::default())?;
        let (_, r) = ventana()?;
        let (cx, arriba) = ((r.left + r.right) / 2, r.top);
        e.move_mouse(cx, arriba + 8, Coordinate::Abs)?;
        std::thread::sleep(Duration::from_millis(segundos * 1000));
        let (h, r) = ventana()?;
        retratar(&r, &format!("{carpeta}/encima.png"))?;
        println!("encima ({}x{}): {}", r.right - r.left, r.bottom - r.top, leer(h));
        e.move_mouse(cx, arriba + 400, Coordinate::Abs)?;
        std::thread::sleep(Duration::from_millis(900));
        let (h, r) = ventana()?;
        println!("fuera ({}x{}): {}", r.right - r.left, r.bottom - r.top, leer(h));
        return Ok(());
    }

    if orden == "--atajo" {
        sistema::pulsar(&[Tecla::Ctrl, Tecla::Alt, Tecla::Caracter('n')], 1)?;
    } else {
        let (h, r) = ventana()?;
        if !pulsar_boton(h, "Orden")? {
            // En reposo es un punto: se toca (se abre y escucha; al escribir deja de escuchar).
            if !pulsar_boton(h, "Abrir flexDive")? {
                sistema::clic((r.left + r.right) / 2, r.top + 6, Boton::Izquierdo, false)?;
            }
            std::thread::sleep(Duration::from_millis(450));
            // Solo se escribe si la cápsula está abierta: nunca en otra ventana.
            let (h, _) = ventana()?;
            if !pulsar_boton(h, "Orden")? {
                bail!("la cápsula no se abrió: no escribo nada");
            }
        }
        let (h, _) = ventana()?;
        std::thread::sleep(Duration::from_millis(120));
        if unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() } != h {
            bail!("flexDive no tiene el foco: no escribo nada");
        }
        sistema::escribir(orden)?;
        std::thread::sleep(Duration::from_millis(100));
        sistema::pulsar(&[Tecla::Enter], 1)?;
    }
    let inicio = Instant::now();
    let mut n = 0;
    let mut ultimo_texto = String::new();
    let mut ultimo_retrato = Duration::ZERO;
    while inicio.elapsed() < Duration::from_secs(segundos) {
        std::thread::sleep(Duration::from_millis(250));
        let Ok((h, r)) = ventana() else { continue };
        let texto = leer(h);
        let t = inicio.elapsed();
        if texto != ultimo_texto {
            println!("{:>5.1} s  {}x{}  {texto}", t.as_secs_f32(), r.right - r.left, r.bottom - r.top);
            ultimo_texto = texto;
        }
        if t - ultimo_retrato >= Duration::from_millis(1500) {
            ultimo_retrato = t;
            retratar(&r, &format!("{carpeta}/paso-{n:02}.png"))?;
            n += 1;
        }
        if let (Some(nombre), false) = (respuesta, respondida) {
            if pulsar_boton(h, nombre)? {
                respondida = true;
                println!("{:>5.1} s  pulsé «{nombre}»", inicio.elapsed().as_secs_f32());
            }
        }
    }
    Ok(())
}
