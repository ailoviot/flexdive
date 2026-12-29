//! Mide cuánto tarda UI Automation en leer los controles de una ventana (sin tocar el ratón ni el teclado, ni
//! traerla al frente). Uso: cargo run -p manos --example medir_uia -- "Sin título - Paint" [veces]
use std::time::Instant;

use uiautomation::UIAutomation;
use uiautomation::types::{Handle, TreeScope};
use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
use windows::core::PCWSTR;

pub fn main() {
    let titulo = std::env::args().nth(1).expect("título exacto de la ventana");
    let veces: usize = std::env::args().nth(2).and_then(|v| v.parse().ok()).unwrap_or(2);
    let ancho: Vec<u16> = titulo.encode_utf16().chain([0]).collect();
    let hwnd = unsafe { FindWindowW(PCWSTR::null(), PCWSTR(ancho.as_ptr())) }.unwrap_or_default();
    if hwnd.0.is_null() {
        println!("no hay una ventana con ese título");
        return;
    }
    let auto = UIAutomation::new().expect("UI Automation");
    let raiz = auto.element_from_handle(Handle::from(hwnd.0 as isize)).expect("elemento");
    let condicion = auto.get_control_view_condition().expect("condición");
    for i in 1..=veces {
        let t = Instant::now();
        let r = raiz.find_all(TreeScope::Descendants, &condicion);
        match r {
            Ok(v) => println!("lectura {i}: {} controles en {:.1} s", v.len(), t.elapsed().as_secs_f32()),
            Err(e) => println!("lectura {i}: error en {:.1} s: {e}", t.elapsed().as_secs_f32()),
        }
    }
}
