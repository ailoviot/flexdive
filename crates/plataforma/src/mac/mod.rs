//! Lo que Mac deja hacer con los demás programas: sus controles (`ax`, Accesibilidad), sus ventanas (`ventanas`) y ver lo
//! que hace la persona con el ratón y el teclado (`grifo`). Todo pide el permiso de Accesibilidad, que da la persona.

pub mod ax;
pub mod grifo;
pub mod ventanas;

pub use core_foundation;
pub use core_graphics;

/// Izquierda, arriba, derecha y abajo, en puntos de la pantalla (los que usan el ratón y los controles).
pub type Bordes = (i32, i32, i32, i32);

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

/// Mac enseña su propio aviso, con el botón que lleva a Ajustes, por cada permiso que falte: usar otros programas y ver la
/// pantalla. En cuanto la persona los da, sirven; ver la pantalla pide abrir flexDive otra vez.
pub fn pedir_permisos() {
    ax::pedir_permiso();
    // SAFETY: sin parámetros.
    unsafe {
        if !CGPreflightScreenCaptureAccess() {
            CGRequestScreenCaptureAccess();
        }
    }
}
