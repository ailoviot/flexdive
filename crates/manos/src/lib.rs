//! Las manos de flexDive.
//!
//! Capas: `dominio` (reglas puras, con pruebas) · `sistema`, `navegador` y `medios` (el escritorio; lo que cambia
//! de un sistema operativo a otro está en `windows/` y `otros/`) · `plan` (planes de varios pasos,
//! probados con un escritorio de mentira) · `herramientas` (MCP).
//! La app usa `sistema` y `medios` directamente (freno, órdenes locales); el cerebro usa `herramientas`
//! a través del programa `manos` (servidor MCP por stdio).

/// Donde se dibuja: Paint en Windows; en los demás, la ventana de dibujo de flexDive.
pub use so::lienzo;

pub mod aperturas;
pub mod creaciones;
pub mod dominio;
pub mod herramientas;
#[cfg(not(windows))]
pub mod hoja;
pub mod medios;
pub mod navegador;
pub mod plan;
pub mod sistema;
pub mod tinta;
pub mod trabajo;
pub mod youtube;

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
#[path = "otros/mod.rs"]
mod so;
#[cfg(target_os = "linux")]
#[path = "linux/mod.rs"]
mod so;
#[cfg(target_os = "macos")]
#[path = "mac/mod.rs"]
mod so;
#[cfg(windows)]
#[path = "windows/mod.rs"]
mod so;
