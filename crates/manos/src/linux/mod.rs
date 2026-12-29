//! Las manos en Linux: las ventanas por X11 (`plataforma::x11`) o, en GNOME con Wayland, por su extensión (`plataforma::gnome`), los controles por AT-SPI (lo que usan los lectores de
//! pantalla), lo que suena por MPRIS y los programas por sus archivos `.desktop`.

mod accesible;
pub mod controles;
mod dbus;
pub mod entrada;
pub mod escritorio;
#[path = "../otros/lienzo.rs"]
pub mod lienzo;
pub mod medios;
pub mod navegador;
pub mod pantalla;
pub mod programas;
