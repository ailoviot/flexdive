//! Los programas instalados y cómo abrirlos.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::Result;
use objc2_foundation::{NSFileManager, NSString};

use crate::dominio::Programa;

const CARPETAS: [&str; 3] = ["/Applications", "/System/Applications", "/System/Cryptexes/App/System/Applications"];
const FINDER: &str = "/System/Library/CoreServices/Finder.app";

fn juntar(carpeta: &Path, hondo: usize, salida: &mut Vec<PathBuf>) {
    let Ok(dentro) = carpeta.read_dir() else { return };
    for p in dentro.flatten().map(|e| e.path()) {
        if p.extension().is_some_and(|e| e == "app") {
            salida.push(p);
        } else if hondo < 2 && p.is_dir() {
            juntar(&p, hondo + 1, salida);
        }
    }
}

fn instalados() -> Vec<PathBuf> {
    static GUARDADOS: Mutex<Option<(Instant, Vec<PathBuf>)>> = Mutex::new(None);
    if let Ok(g) = GUARDADOS.lock()
        && let Some((_, v)) = g.as_ref().filter(|(c, _)| c.elapsed() < Duration::from_secs(120))
    {
        return v.clone();
    }
    let casa = std::env::var_os("HOME").map(|c| PathBuf::from(c).join("Applications"));
    let mut v = vec![PathBuf::from(FINDER)];
    for c in casa.into_iter().chain(CARPETAS.map(PathBuf::from)) {
        juntar(&c, 0, &mut v);
    }
    // El mismo programa puede verse desde dos carpetas (Safari).
    let mut ya = std::collections::HashSet::new();
    v.retain(|p| ya.insert(p.file_name().map(ToOwned::to_owned)));
    if let Ok(mut g) = GUARDADOS.lock() {
        *g = Some((Instant::now(), v.clone()));
    }
    v
}

fn nombre_de_archivo(p: &Path) -> String {
    p.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Con su nombre en el idioma de la persona («Calculadora») y con el de su archivo («Calculator»): vale decir cualquiera.
pub fn leer() -> Result<Vec<Programa>> {
    let archivos = NSFileManager::defaultManager();
    let mut v = Vec::new();
    for p in instalados() {
        let id = p.to_string_lossy().into_owned();
        let suyo = archivos.displayNameAtPath(&NSString::from_str(&id)).to_string();
        let suyo = suyo.trim_end_matches(".app").to_string();
        let archivo = nombre_de_archivo(&p);
        if archivo != suyo {
            v.push(Programa { nombre: archivo, id: id.clone() });
        }
        v.push(Programa { nombre: suyo, id });
    }
    Ok(v)
}

/// El programa instalado al que pertenece un ejecutable («/Applications/X.app/Contents/MacOS/X»); vacío si no es de ninguno.
pub(super) fn el_de(ejecutable: &Path) -> String {
    // El de más afuera: un navegador lleva otros programas dentro.
    let Some(app) = ejecutable.ancestors().filter(|p| p.extension().is_some_and(|e| e == "app")).last() else { return String::new() };
    let todos = instalados();
    let e = todos.iter().find(|p| p.as_path() == app).or_else(|| todos.iter().find(|p| p.file_name() == app.file_name()));
    e.map_or(app, PathBuf::as_path).to_string_lossy().into_owned()
}

/// `open` vuelve enseguida, con un error si no hay con qué abrirlo.
fn con_open(que: &str, argumentos: &[String]) -> bool {
    let mut c = Command::new("/usr/bin/open");
    c.arg(que);
    if !argumentos.is_empty() {
        c.arg("--args").args(argumentos);
    }
    let Ok(mut hijo) = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { return false };
    let fin = Instant::now() + Duration::from_secs(3);
    while Instant::now() < fin {
        match hijo.try_wait() {
            Ok(Some(s)) => return s.success(),
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(_) => return false,
        }
    }
    std::thread::spawn(move || hijo.wait());
    true
}

/// Abre uno instalado por su archivo.
pub fn abrir_del_inicio(id: &str) -> bool {
    Path::new(id).extension().is_some_and(|e| e == "app") && Path::new(id).is_dir() && con_open(id, &[])
}

/// Un programa por su nombre o, si es un archivo o una dirección, con lo que el sistema tenga para ello.
pub fn abrir(archivo: &str, argumentos: Option<&str>) -> bool {
    let partes: Vec<String> = argumentos.unwrap_or_default().split_whitespace().map(Into::into).collect();
    let archivo = archivo.strip_prefix("~/").map_or_else(|| archivo.to_string(), |r| format!("{}/{r}", std::env::var("HOME").unwrap_or_default()));
    if let Some(p) = instalados().iter().find(|p| nombre_de_archivo(p).eq_ignore_ascii_case(&archivo)) {
        return con_open(&p.to_string_lossy(), &partes);
    }
    let direccion = archivo.split_once(':').is_some_and(|(e, r)| e.len() > 1 && !r.is_empty() && e.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)));
    // Con «/» delante: un nombre que empiece por «-» sería una opción de `open`.
    let ruta = Path::new(&archivo);
    (direccion || ruta.is_absolute() && ruta.exists()) && con_open(&archivo, &partes)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn los_programas_del_mac() {
        let p = leer().unwrap();
        assert!(p.len() > 15, "{}", p.len());
        for n in ["TextEdit", "Finder", "Calculator", "Safari"] {
            assert!(p.iter().any(|p| p.nombre == n), "falta {n}: {:?}", p.iter().map(|p| &p.nombre).collect::<Vec<_>>());
        }
    }

    #[test]
    fn de_quien_es_un_ejecutable() {
        assert_eq!(el_de(Path::new("/System/Applications/TextEdit.app/Contents/MacOS/TextEdit")), "/System/Applications/TextEdit.app");
        let dentro = "/Applications/Un Navegador.app/Contents/Frameworks/x/Ayuda.app/Contents/MacOS/Ayuda";
        assert_eq!(el_de(Path::new(dentro)), "/Applications/Un Navegador.app");
        assert_eq!(el_de(Path::new("/usr/bin/true")), "");
    }

    #[test]
    fn no_abre_lo_que_no_existe() {
        assert!(!abrir("programa-que-no-existe", None) && !abrir("-a", Some("Calculator")) && !abrir("/no/existe.txt", None));
        assert!(!abrir_del_inicio("/Applications/No existe.app") && !abrir_del_inicio("/usr/bin/true"));
    }
}
