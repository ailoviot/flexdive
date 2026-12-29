use std::path::{Path, PathBuf};
use std::process::{Child, Command};

pub const NPM: &str = "npm";
pub const MUDO: &str = "true";

/// Aquí un programa de consola no abre ninguna ventana.
pub fn sin_ventana(_c: &mut Command) {}

pub fn en_su_ventana(_c: &mut Command) {}

/// En estos sistemas el hijo ve cerrarse su entrada cuando flexDive se cierra, y ahí termina.
pub fn atar_a_flexdive(_hijo: &Child) {}

/// Una aplicación de Mac se abre con `open`, como desde el Dock: así conserva su identidad y sus permisos.
pub fn para_reabrir(programa: &Path) -> Command {
    let app = programa.ancestors().find(|p| p.extension().is_some_and(|e| e == "app"));
    let mut c = match app {
        Some(app) if cfg!(target_os = "macos") => {
            let mut c = Command::new("/usr/bin/open");
            c.arg("-n").arg(app);
            c
        }
        _ => Command::new(programa),
    };
    if let Some(d) = programa.parent() {
        c.current_dir(d);
    }
    c
}

/// Aquí el sistema no lleva una lista con la versión.
pub fn anotar_version(_carpeta: &Path, _version: &str) {}

pub fn del_sistema(nombre: &str) -> PathBuf {
    ["/usr/bin", "/bin"].iter().map(|d| Path::new(d).join(nombre)).find(|p| p.is_file()).unwrap_or_else(|| nombre.into())
}

pub fn carpetas_de_node() -> Vec<PathBuf> {
    ["/usr/local/bin", "/opt/homebrew/bin", "/usr/bin"].iter().map(PathBuf::from).collect()
}

pub fn carpeta_de_npm() -> Option<PathBuf> {
    None
}

pub fn sha256(archivo: &Path) -> std::io::Result<String> {
    // Linux trae `sha256sum`; macOS, `shasum`.
    let salida = Command::new("sha256sum")
        .arg(archivo)
        .output()
        .or_else(|_| Command::new("shasum").args(["-a", "256"]).arg(archivo).output())?;
    Ok(String::from_utf8_lossy(&salida.stdout).into_owned())
}
