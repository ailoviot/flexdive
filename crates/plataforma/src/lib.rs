//! Lo que flexDive le pide al sistema operativo y usan varias de sus partes.
//!
//! Cada módulo es la cara común (y sus reglas, con pruebas); el trabajo lo hace `so`, que es `windows/` en Windows y
//! `otros/` en los demás. Lo propio de una sola parte (el audio, las manos, la cápsula) vive en la carpeta `windows/` de
//! esa parte. Fuera de esas carpetas nadie llama a Windows: lo vigila `tests/capas.rs`.

pub mod abrir;
pub mod candado;
pub mod firma;
#[cfg(target_os = "linux")]
pub mod gnome;
pub mod instancia;
#[cfg(target_os = "linux")]
mod llavero;
#[cfg(target_os = "macos")]
pub mod mac;
pub mod portapapeles;
pub mod procesos;
pub mod red;
pub mod secretos;
#[cfg(target_os = "linux")]
pub mod x11;

#[cfg(not(windows))]
#[path = "otros/mod.rs"]
mod so;
#[cfg(windows)]
#[path = "windows/mod.rs"]
mod so;

/// Deja el escritorio listo para las manos y el atajo. `true`: hace falta que la persona vuelva a entrar en su sesión una
/// vez (GNOME con Wayland, por la extensión). En Mac pide los permisos que falten.
pub fn preparar_escritorio() -> anyhow::Result<bool> {
    #[cfg(target_os = "linux")]
    return gnome::instalar().map(|e| e == Some(gnome::Estado::FaltaVolverAEntrar));
    #[cfg(target_os = "macos")]
    mac::pedir_permisos();
    #[cfg(not(target_os = "linux"))]
    Ok(false)
}

/// Donde la app y las manos se dejan recados que no duran. En Linux la carpeta temporal es de todos los usuarios del
/// equipo: ahí va en la de la sesión, que es solo de la persona.
pub fn carpeta_de_recados() -> std::path::PathBuf {
    let de_la_sesion = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).filter(|d| cfg!(target_os = "linux") && d.is_dir());
    de_la_sesion.unwrap_or_else(std::env::temp_dir)
}

/// Lo que se dice de algo que este sistema operativo todavía no tiene hecho.
pub fn sin_hacer(que: &str) -> anyhow::Error {
    anyhow::anyhow!("{que}: flexDive todavía no lo hace en {}", std::env::consts::OS)
}
