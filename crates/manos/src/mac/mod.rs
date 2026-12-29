//! Las manos en Mac: las ventanas y sus controles por Accesibilidad (`plataforma::mac`), los programas por sus carpetas y lo
//! que suena por el servicio del sistema. Todo va en puntos, que es como cuentan el ratón y los controles: en una pantalla
//! Retina cada punto son varios píxeles.

mod accesible;
pub mod controles;
pub mod entrada;
pub mod escritorio;
#[path = "../otros/lienzo.rs"]
pub mod lienzo;
pub mod medios;
pub mod navegador;
pub mod pantalla;
pub mod programas;
