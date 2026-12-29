//! Abrir archivos y ajustes con los programas del sistema.

use std::path::Path;

/// Un archivo de texto, en el editor sencillo del sistema.
pub fn texto(archivo: &Path) -> std::io::Result<()> {
    crate::so::abrir::texto(archivo)
}

/// Donde el sistema deja o no deja usar el micrófono.
pub fn permisos_del_microfono() -> std::io::Result<()> {
    crate::so::abrir::permisos_del_microfono()
}

/// El programa que se abra después puede ponerse delante (el navegador con la página de entrada de una cuenta).
pub fn ceder_el_frente() {
    crate::so::abrir::ceder_el_frente();
}
