//! Prueba real de los trazos rápidos en Paint (mueve el ratón: solo con la persona lejos del PC).
//! Abre Paint, dibuja una línea quebrada con esquinas, un triángulo y un círculo rellenos, mide el tiempo, comprueba
//! en la captura que las líneas son continuas, que las esquinas no se cortan y que los rellenos no tienen huecos, y
//! cierra Paint sin guardar.
//! cargo run --release -p manos --example probar_trazos
use std::thread;
use std::time::{Duration, Instant};

use manos::dominio::{circulo, rayas_de_relleno};
use manos::sistema::{self, Boton};

fn pantalla() -> image::RgbaImage {
    let m = xcap::Monitor::all().unwrap().into_iter().find(|m| m.is_primary().unwrap_or(false)).unwrap();
    m.capture_image().unwrap()
}

fn oscuro(img: &image::RgbaImage, x: i32, y: i32, radio: i32) -> bool {
    for dy in -radio..=radio {
        for dx in -radio..=radio {
            let (px, py) = (x + dx, y + dy);
            if px < 0 || py < 0 || px >= img.width() as i32 || py >= img.height() as i32 {
                continue;
            }
            let p = img.get_pixel(px as u32, py as u32).0;
            if (p[0] as u32 + p[1] as u32 + p[2] as u32) < 300 {
                return true;
            }
        }
    }
    false
}

/// El lienzo: las filas con un tramo blanco largo (el blanco puro de Paint).
fn lienzo(img: &image::RgbaImage) -> Option<(i32, i32, i32, i32)> {
    let (w, h) = img.dimensions();
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, 0, 0);
    for y in (0..h).step_by(4) {
        let mut corrida = 0;
        let mut mejor = (0, 0);
        for x in 0..w {
            let p = img.get_pixel(x, y).0;
            if p[0] == 255 && p[1] == 255 && p[2] == 255 {
                corrida += 1;
                if corrida > mejor.1 - mejor.0 {
                    mejor = (x as i32 - corrida + 1, x as i32 + 1);
                }
            } else {
                corrida = 0;
            }
        }
        if mejor.1 - mejor.0 > (w as i32) / 3 {
            x0 = x0.min(mejor.0);
            x1 = x1.max(mejor.1);
            y0 = y0.min(y as i32);
            y1 = y1.max(y as i32);
        }
    }
    (x1 - x0 > 400 && y1 - y0 > 300).then_some((x0, y0, x1, y1))
}

fn main() {
    sistema::activar_dpi();
    let antes: Vec<isize> = sistema::ventanas().iter().map(|v| v.id).collect();
    println!("abriendo Paint…");
    sistema::abrir_programa("Paint").expect("abrir").expect("no encontré Paint");
    let mut paint = None;
    for _ in 0..40 {
        thread::sleep(Duration::from_millis(250));
        paint = sistema::ventanas().into_iter().find(|v| !antes.contains(&v.id) && v.titulo.contains("Paint"));
        if paint.is_some() {
            break;
        }
    }
    let paint = paint.expect("Paint no abrió");
    thread::sleep(Duration::from_millis(1500));
    let _ = sistema::enfocar(paint.id);
    thread::sleep(Duration::from_millis(400));
    let img = pantalla();
    let Some((x0, y0, x1, y1)) = lienzo(&img) else {
        println!("no encontré el lienzo blanco");
        return;
    };
    println!("lienzo ({x0}, {y0})–({x1}, {y1})");
    let (ox, oy) = (x0 + 40, y0 + 40);

    // 1) Línea quebrada con esquinas agudas (un zigzag de 6 tramos).
    let quebrada: Vec<(i32, i32)> = (0..7).map(|i| (ox + i * 70, oy + if i % 2 == 0 { 0 } else { 160 })).collect();
    // 2) Una línea larga recta (antes: 0,64 s por 590 px).
    let larga = vec![(ox, oy + 220), (ox + 590, oy + 220)];
    let t = Instant::now();
    sistema::arrastrar_varios(&[quebrada.clone(), larga.clone()], Boton::Izquierdo, &[]).expect("trazos");
    let ms_lineas = t.elapsed().as_millis();

    // 3) Triángulo y círculo macizos con el lápiz de 1 px (separación 1: así se ve cualquier hueco).
    let tri = [(ox as f64 + 60.0, oy as f64 + 260.0), (ox as f64 + 140.0, oy as f64 + 360.0), (ox as f64, oy as f64 + 360.0)];
    let circ = circulo(ox as f64 + 300.0, oy as f64 + 310.0, 50.0);
    let mut rayas = rayas_de_relleno(&tri, 1.0);
    rayas.extend(rayas_de_relleno(&circ, 1.0));
    let t = Instant::now();
    sistema::arrastrar_varios(&rayas, Boton::Izquierdo, &[]).expect("rellenos");
    let ms_rellenos = t.elapsed().as_millis();
    // 4) Una franja ancha como las de una bandera (900 × 60 px, rayas cada 6 px como el pincel de 8).
    let ancho = (x1 - ox - 40).clamp(200, 900) as f64;
    let franja = [(ox as f64 + 420.0, oy as f64 - 30.0), (ox as f64 + 420.0 + ancho, oy as f64 - 30.0),
        (ox as f64 + 420.0 + ancho, oy as f64 + 30.0), (ox as f64 + 420.0, oy as f64 + 30.0)];
    let rayas_franja = rayas_de_relleno(&franja, 6.0);
    let t = Instant::now();
    sistema::arrastrar_varios(&rayas_franja, Boton::Izquierdo, &[]).expect("franja");
    let ms_franja = t.elapsed().as_millis();
    thread::sleep(Duration::from_millis(400));

    let img = pantalla();
    // Continuidad: un punto cada 4 px a lo largo de cada tramo; esquinas: cada vértice.
    let mut puntos = 0;
    let mut bien = 0;
    for tramo in quebrada.windows(2).chain(std::iter::once(&larga[..])) {
        let (a, b) = (tramo[0], tramo[1]);
        let largo = (((b.0 - a.0).pow(2) + (b.1 - a.1).pow(2)) as f64).sqrt();
        let n = (largo / 4.0) as i32;
        for i in 0..=n {
            let (x, y) = (a.0 + (b.0 - a.0) * i / n.max(1), a.1 + (b.1 - a.1) * i / n.max(1));
            puntos += 1;
            if oscuro(&img, x, y, 2) {
                bien += 1;
            }
        }
    }
    let esquinas = quebrada[1..quebrada.len() - 1].iter().filter(|(x, y)| oscuro(&img, *x, *y, 2)).count();
    // Relleno: puntos del interior (rejilla de 3 px, 4 px hacia dentro del borde).
    let (mut dentro, mut lleno) = (0, 0);
    for y in (oy + 270..oy + 355).step_by(3) {
        for x in (ox - 10..ox + 360).step_by(3) {
            let en_tri = {
                let f = (y - (oy + 260)) as f64 / 100.0;
                let (l, r) = (ox as f64 + 60.0 - 60.0 * f, ox as f64 + 60.0 + 80.0 * f);
                (x as f64) > l + 4.0 && (x as f64) < r - 4.0 && y < oy + 356
            };
            let en_circ = (((x - ox - 300).pow(2) + (y - oy - 310).pow(2)) as f64).sqrt() < 46.0;
            if en_tri || en_circ {
                dentro += 1;
                if oscuro(&img, x, y, 0) {
                    lleno += 1;
                }
            }
        }
    }
    println!("líneas: {ms_lineas} ms (2 trazos, {} px) · continuidad {bien}/{puntos} · esquinas {esquinas}/{}",
        70 * 6 * 2 + 590, quebrada.len() - 2);
    println!("rellenos: {ms_rellenos} ms ({} rayas de 1 px) · cubierto {lleno}/{dentro} ({:.1} %)",
        rayas.iter().map(Vec::len).sum::<usize>() / 2, 100.0 * lleno as f64 / dentro.max(1) as f64);
    println!("franja: {ms_franja} ms ({} filas de {ancho} px)", rayas_franja.iter().map(Vec::len).sum::<usize>() / 2);
    let _ = img.save("resultados/trazos_paint.png");

    // Cerrar sin guardar, como «cierra Paint y no guardes nada» (sin la IA).
    let t = Instant::now();
    let r = sistema::cerrar_sin_guardar(paint.id);
    println!("cerrar sin guardar: {r:?} en {} ms · ¿sigue abierta? {}", t.elapsed().as_millis(),
        sistema::ventanas().iter().any(|v| v.id == paint.id));
}
