use anyhow::Result;
use plataforma::sin_hacer;

use crate::sistema::Ventana;

/// Lo que dura un cuadro en los programas que miran el ratón una vez por cuadro; 0 si reciben todos sus movimientos.
pub const CUADRO_US: u64 = 0;

/// Aquí las medidas ya son las reales.
pub fn pixeles_reales() {}

/// Sin la zona horaria (la biblioteca estándar no la da): hora universal.
pub fn hora_local() -> (u16, u16, u16, u16) {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let de = |cada: u128, tope: u128| (ms / cada % tope) as u16;
    (de(3_600_000, 24), de(60_000, 60), de(1_000, 60), de(1, 1_000))
}

pub fn vigilar_esc() {
    crate::sistema::anotar("ERROR", &sin_hacer("vigilar Esc").to_string());
}

pub fn ocupado() -> bool {
    false
}

pub fn esperar_atencion(_id: isize, _tope: std::time::Duration) {}

pub fn colgada(_id: isize) -> bool {
    false
}

pub fn app_de(_id: isize) -> String {
    String::new()
}

pub fn bordes(_id: isize) -> Option<(i32, i32, i32, i32)> {
    None
}

pub fn puntero() -> Option<(i32, i32)> {
    None
}

pub fn activa() -> isize {
    0
}

pub fn describir(id: isize) -> Ventana {
    Ventana { id, titulo: String::new(), programa: String::new(), minimizada: false, activa: false }
}

pub fn ventanas() -> Vec<Ventana> {
    Vec::new()
}

pub fn traer(_id: isize) {}

pub fn traer_con_alt_pulsada(_id: isize) {}

pub fn es_del_escritorio(_id: isize) -> bool {
    false
}

pub fn pedir_cierre(_id: isize) -> Result<()> {
    Err(sin_hacer("cerrar ventanas"))
}

pub fn existe(_id: isize) -> bool {
    false
}

pub fn se_ve(_id: isize) -> bool {
    false
}

pub fn proceso_de(_id: isize) -> u32 {
    0
}

pub fn del_proceso(_pid: u32) -> Vec<isize> {
    Vec::new()
}
