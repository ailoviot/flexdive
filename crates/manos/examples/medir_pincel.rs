//! Mide en Paint el grosor real del pincel según la posición de su barra de tamaño (mueve el ratón: solo con la
//! persona lejos del PC). Abre Paint, pone la barra en varias alturas, raya y mide lo que cambió; cierra sin guardar.
//! cargo run --release -p manos --example medir_pincel -- <x de la barra> <y arriba> <y abajo>
use std::thread;
use std::time::Duration;

use manos::dominio::{grosor_de_raya, grosor_mediano};
use manos::sistema::{self, Boton};

fn captura() -> image::RgbaImage {
    let m = xcap::Monitor::all().unwrap().into_iter().find(|m| m.is_primary().unwrap_or(false)).unwrap();
    m.capture_image().unwrap()
}

fn main() {
    sistema::activar_dpi();
    let a: Vec<i32> = std::env::args().skip(1).filter_map(|s| s.parse().ok()).collect();
    let (bx, arriba, abajo) = (a.first().copied().unwrap_or(40), a.get(1).copied().unwrap_or(420), a.get(2).copied().unwrap_or(785));
    let antes: Vec<isize> = sistema::ventanas().iter().map(|v| v.id).collect();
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
    let mut perilla = abajo;
    for (i, frac) in [1.0f64, 0.75, 0.5, 0.25, 0.0].iter().enumerate() {
        let y_barra = arriba + ((abajo - arriba) as f64 * frac) as i32;
        sistema::arrastrar(&[(bx, perilla), (bx, y_barra)], Boton::Izquierdo, &[]).expect("barra");
        perilla = y_barra;
        thread::sleep(Duration::from_millis(300));
        let y = 330 + i as i32 * 130;
        let antes = captura();
        sistema::arrastrar(&[(500, y), (1300, y)], Boton::Izquierdo, &[]).expect("raya");
        thread::sleep(Duration::from_millis(250));
        let despues = captura();
        let cambio = |x: i32, yy: i32| {
            (x >= 0 && yy >= 0 && (x as u32) < despues.width() && (yy as u32) < despues.height()).then(|| {
                let (p, q) = (antes.get_pixel(x as u32, yy as u32).0, despues.get_pixel(x as u32, yy as u32).0);
                if (0..3).any(|k| p[k].abs_diff(q[k]) > 40) { [255u8, 255, 255] } else { [0, 0, 0] }
            })
        };
        let medidas: Vec<Option<u32>> = [700, 900, 1100].iter().map(|x| grosor_de_raya(&cambio, *x, y, 600)).collect();
        println!("barra en y={y_barra} ({:.0} % desde arriba): grosor {:?} (medidas {medidas:?})", (1.0 - frac) * 100.0,
            grosor_mediano(&medidas));
    }
    let _ = img_guardar();
    println!("cerrar: {:?}", sistema::cerrar_sin_guardar(paint.id));
}

fn img_guardar() -> Option<()> {
    captura().save("resultados/medir_pincel.png").ok()
}
