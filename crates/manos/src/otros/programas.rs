use anyhow::Result;
use plataforma::procesos::Consola;

use crate::dominio::Programa;

pub fn abrir_del_inicio(_id: &str) -> bool {
    false
}

/// Con lo que el sistema tenga para ese archivo o esa dirección; con argumentos, es un programa.
pub fn abrir(archivo: &str, argumentos: Option<&str>) -> bool {
    let mut c = match argumentos {
        Some(a) => {
            let mut c = std::process::Command::new(archivo);
            c.args(a.split_whitespace());
            c
        }
        None => {
            let mut c = std::process::Command::new(if cfg!(target_os = "macos") { "open" } else { "xdg-open" });
            c.arg(archivo);
            c
        }
    };
    c.sin_ventana().spawn().is_ok()
}

pub fn leer() -> Result<Vec<Programa>> {
    Ok(Vec::new())
}
