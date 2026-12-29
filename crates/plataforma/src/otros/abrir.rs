use std::path::Path;
use std::process::Command;

const ABRIDOR: &str = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };

pub fn texto(archivo: &Path) -> std::io::Result<()> {
    let mut c = Command::new(ABRIDOR);
    if cfg!(target_os = "macos") {
        c.arg("-t");
    }
    c.arg(archivo).spawn().map(drop)
}

pub fn permisos_del_microfono() -> std::io::Result<()> {
    if cfg!(target_os = "macos") {
        return Command::new(ABRIDOR)
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone")
            .spawn()
            .map(drop);
    }
    // En Linux no hay una página común a todos los escritorios.
    Err(std::io::ErrorKind::Unsupported.into())
}

/// Solo Windows impide que un programa se ponga delante sin permiso.
pub fn ceder_el_frente() {}
