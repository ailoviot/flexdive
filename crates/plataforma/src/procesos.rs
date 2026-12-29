//! Arrancar otros programas: sin ventana de consola, atados a flexDive y con el nombre que tienen en cada sistema.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// Cómo se ve un programa de consola al arrancarlo.
pub trait Consola {
    /// Sin ventana: la app es gráfica.
    fn sin_ventana(&mut self) -> &mut Self;
    /// En una ventana suya, para que la persona escriba en ella.
    fn en_su_ventana(&mut self) -> &mut Self;
}

impl Consola for Command {
    fn sin_ventana(&mut self) -> &mut Self {
        crate::so::procesos::sin_ventana(self);
        self
    }

    fn en_su_ventana(&mut self) -> &mut Self {
        crate::so::procesos::en_su_ventana(self);
        self
    }
}

/// El programa se cierra si flexDive se cierra de cualquier forma (también de golpe): nunca quedan procesos huérfanos.
/// Lo que ese programa abra para la persona no entra y sigue abierto.
pub fn atar_a_flexdive(hijo: &Child) {
    crate::so::procesos::atar_a_flexdive(hijo);
}

/// Abre otra vez flexDive, suelto de este proceso. La copia nueva espera a que esta se cierre (`instancia`).
pub fn reabrir(programa: &Path) -> std::io::Result<()> {
    let mut c = crate::so::procesos::para_reabrir(programa);
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(|_| ())
}

/// En «Aplicaciones instaladas» de Windows sale la versión de ahora, no la del instalador.
pub fn anotar_version(carpeta: &Path, version: &str) {
    crate::so::procesos::anotar_version(carpeta, version);
}

/// Cómo se llama el archivo de un programa: «manos» → «manos.exe» en Windows.
pub fn ejecutable(nombre: &str) -> String {
    format!("{nombre}{}", std::env::consts::EXE_SUFFIX)
}

/// Un programa que trae el sistema (curl, tar), por su ruta completa si se sabe: así nadie lo suplanta desde el PATH.
pub fn del_sistema(nombre: &str) -> PathBuf {
    crate::so::procesos::del_sistema(nombre)
}

/// Un programa que recibe lo que sea y no hace nada: donde un agente abriría él el navegador.
pub fn programa_mudo() -> PathBuf {
    del_sistema(crate::so::procesos::MUDO)
}

/// Donde `npm` deja los programas instalados para el usuario, si no es una carpeta del PATH.
pub fn carpeta_de_npm() -> Option<PathBuf> {
    crate::so::procesos::carpeta_de_npm()
}

/// El `npm` que va con un `node`.
pub fn npm_de(node: &Path) -> PathBuf {
    node.with_file_name(crate::so::procesos::NPM)
}

/// Las carpetas donde mirar programas: las del PATH y, tras ellas, las habituales de Node.js.
pub fn buscar_node() -> Option<PathBuf> {
    let camino = std::env::var_os("PATH").unwrap_or_default();
    let carpetas = std::env::split_paths(&camino).chain(crate::so::procesos::carpetas_de_node());
    carpetas.map(|d| d.join(ejecutable("node"))).find(|p| p.is_file())
}

/// El SHA-256 de un archivo (en minúsculas), con lo que trae el sistema.
pub fn sha256(archivo: &Path) -> Result<String, String> {
    let salida = crate::so::procesos::sha256(archivo).map_err(|e| format!("no pude verificar la descarga: {e}"))?;
    resumen_en(&salida).ok_or_else(|| "no pude verificar la descarga".to_string())
}

/// El resumen dentro de lo que escriben `certutil` (en su línea, a veces con espacios) y `sha256sum` (antes del nombre).
fn resumen_en(salida: &str) -> Option<String> {
    let vale = |t: &str| t.len() == 64 && t.chars().all(|c| c.is_ascii_hexdigit());
    salida.lines().find_map(|l| {
        let junta: String = l.chars().filter(|c| !c.is_whitespace()).collect();
        let primera = l.split_whitespace().next().unwrap_or_default();
        [junta.as_str(), primera].into_iter().find(|t| vale(t)).map(str::to_lowercase)
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_resumen_de_cada_sistema() {
        let r = "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD";
        let bien = Some(r.to_lowercase());
        assert_eq!(resumen_en(&format!("SHA256 hash de x:\r\n{r}\r\nCertUtil: correcto")), bien);
        assert_eq!(resumen_en(&format!("{} {}", &r[..2], &r[2..])), bien);
        assert_eq!(resumen_en(&format!("{}  /tmp/x.zip", r.to_lowercase())), bien);
        assert_eq!(resumen_en("nada"), None);
    }

    #[test]
    fn verifica_un_archivo_de_verdad() {
        let a = std::env::temp_dir().join(format!("flexdive-resumen-{}.txt", std::process::id()));
        std::fs::write(&a, "abc").unwrap();
        let r = sha256(&a);
        let _ = std::fs::remove_file(&a);
        assert_eq!(r.unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
