//! Los programas del menú del escritorio (sus archivos `.desktop`) y cómo abrirlos.

use std::collections::HashSet;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::Result;
use plataforma::procesos::del_sistema;

use crate::dominio::Programa;

/// Lo que interesa de un `.desktop`.
#[derive(Clone, Debug, Default, PartialEq)]
struct Ficha {
    nombre: String,
    orden: String,
    clase: String,
    carpeta: String,
    en_terminal: bool,
    oculto: bool,
}

/// Los idiomas de la persona, del más al menos preciso: «es_CO», «es».
fn idiomas() -> Vec<String> {
    let v = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|n| std::env::var(n).ok().filter(|v| !v.is_empty())).unwrap_or_default();
    let entero = v.split(['.', '@']).next().unwrap_or_default().to_string();
    let corto = entero.split('_').next().unwrap_or_default().to_string();
    vec![entero, corto]
}

fn leer_ficha(texto: &str, idiomas: &[String]) -> Option<Ficha> {
    let mut f = Ficha::default();
    let mut mejor = usize::MAX;
    let mut dentro = false;
    let mut es_programa = false;
    for l in texto.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        if l.starts_with('[') {
            dentro = l == "[Desktop Entry]";
            continue;
        }
        let Some((clave, valor)) = l.split_once('=').filter(|_| dentro) else { continue };
        let (clave, valor) = (clave.trim(), valor.trim());
        let si = valor.eq_ignore_ascii_case("true");
        match clave {
            "Type" => es_programa = valor == "Application",
            "Exec" => f.orden = valor.into(),
            "Path" => f.carpeta = valor.into(),
            "StartupWMClass" => f.clase = valor.into(),
            "Terminal" => f.en_terminal = si,
            "NoDisplay" | "Hidden" => f.oculto |= si,
            _ => {
                let puesto = match clave.strip_prefix("Name") {
                    Some("") => Some(idiomas.len()),
                    Some(r) => r.strip_prefix('[').and_then(|r| r.strip_suffix(']')).and_then(|r| idiomas.iter().position(|i| i == r)),
                    None => None,
                };
                if let Some(p) = puesto.filter(|p| *p < mejor) {
                    (mejor, f.nombre) = (p, valor.into());
                }
            }
        }
    }
    (es_programa && !f.nombre.is_empty() && !f.orden.is_empty()).then_some(f)
}

/// Las carpetas de programas, la de la persona primero.
fn carpetas() -> Vec<PathBuf> {
    let casa = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let suya = std::env::var_os("XDG_DATA_HOME").map_or_else(|| casa.join(".local/share"), PathBuf::from);
    let datos = std::env::var("XDG_DATA_DIRS").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut v = vec![suya, casa.join(".local/share/flatpak/exports/share")];
    v.extend(datos.split(':').map(PathBuf::from));
    v.extend(["/var/lib/flatpak/exports/share", "/var/lib/snapd/desktop"].map(PathBuf::from));
    v.into_iter().map(|d| d.join("applications")).collect()
}

fn juntar(carpeta: &Path, raiz: &Path, hondo: usize, salida: &mut Vec<(String, PathBuf)>) {
    let Ok(dentro) = carpeta.read_dir() else { return };
    for p in dentro.flatten().map(|e| e.path()) {
        if p.is_dir() && hondo < 3 {
            juntar(&p, raiz, hondo + 1, salida);
        } else if p.extension().is_some_and(|e| e == "desktop") {
            let nombre = p.strip_prefix(raiz).unwrap_or(&p).to_string_lossy().replace('/', "-");
            salida.push((nombre, p));
        }
    }
}

fn fichas() -> Vec<(PathBuf, Ficha)> {
    static GUARDADAS: Mutex<Option<(Instant, Vec<(PathBuf, Ficha)>)>> = Mutex::new(None);
    if let Ok(g) = GUARDADAS.lock() {
        if let Some((_, v)) = g.as_ref().filter(|(c, _)| c.elapsed() < Duration::from_secs(120)) {
            return v.clone();
        }
    }
    let idiomas = idiomas();
    let mut ya = HashSet::new();
    let mut v = Vec::new();
    for carpeta in carpetas() {
        let mut archivos = Vec::new();
        juntar(&carpeta, &carpeta, 0, &mut archivos);
        archivos.sort();
        for (nombre, ruta) in archivos {
            // El de la persona tapa al del sistema, también para esconderlo.
            if !ya.insert(nombre) {
                continue;
            }
            if let Some(f) = std::fs::read_to_string(&ruta).ok().and_then(|t| leer_ficha(&t, &idiomas)) {
                v.push((ruta, f));
            }
        }
    }
    if let Ok(mut g) = GUARDADAS.lock() {
        *g = Some((Instant::now(), v.clone()));
    }
    v
}

pub fn leer() -> Result<Vec<Programa>> {
    let visibles = fichas().into_iter().filter(|(_, f)| !f.oculto);
    Ok(visibles.map(|(ruta, f)| Programa { nombre: f.nombre, id: ruta.to_string_lossy().into_owned() }).collect())
}

/// El `.desktop` de una ventana, por cómo se presenta.
pub(super) fn el_de_la_ventana(clase: &str, instancia: &str) -> Option<String> {
    let igual = |a: &str| !a.is_empty() && [clase, instancia].iter().any(|b| a.eq_ignore_ascii_case(b));
    let todas = fichas();
    let nombre = |r: &Path| r.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    // «org.gnome.TextEditor» también se presenta como «TextEditor».
    let final_ = |r: &Path| nombre(r).rsplit('.').next().unwrap_or_default().to_string();
    let e = todas.iter().find(|(_, f)| igual(&f.clase));
    let e = e.or_else(|| todas.iter().find(|(r, _)| igual(&nombre(r)))).or_else(|| todas.iter().find(|(r, _)| igual(&final_(r))))?;
    Some(e.0.to_string_lossy().into_owned())
}

/// Parte una orden `Exec` en sus palabras, sin los huecos para archivos (`%u`, `%F`…).
fn palabras(orden: &str) -> Vec<String> {
    let (mut v, mut una, mut hay, mut comillas) = (Vec::new(), String::new(), false, false);
    let mut letras = orden.chars();
    while let Some(c) = letras.next() {
        match c {
            '"' => comillas = !comillas,
            '\\' => una.extend(letras.next()),
            '%' => match letras.next() {
                Some('%') => una.push('%'),
                _ => continue,
            },
            c if c.is_whitespace() && !comillas => {
                if hay {
                    v.push(std::mem::take(&mut una));
                }
                hay = false;
                continue;
            }
            c => una.push(c),
        }
        hay = true;
    }
    if hay {
        v.push(una);
    }
    v
}

/// Lo arranca suelto: sigue abierto aunque flexDive se cierre.
fn soltar(mut c: Command) -> bool {
    let r = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0).spawn();
    // Alguien tiene que recoger su final, o quedaría como un proceso muerto en la lista.
    r.map(|mut h| std::thread::spawn(move || h.wait())).is_ok()
}

fn terminal() -> Option<PathBuf> {
    ["x-terminal-emulator", "gnome-terminal", "konsole", "xfce4-terminal", "xterm"].iter().find_map(|t| en_el_camino(t))
}

fn en_el_camino(nombre: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt as _;
    let vale = |p: &PathBuf| p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
    if nombre.contains('/') {
        return Some(PathBuf::from(nombre)).filter(vale);
    }
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(nombre)).find(vale)
}

/// Abre uno del menú por su archivo.
pub fn abrir_del_inicio(id: &str) -> bool {
    let ficha = fichas().into_iter().find(|(r, _)| r.as_os_str() == id).map(|(_, f)| f);
    let Some(f) = ficha else { return false };
    let partes = palabras(&f.orden);
    let Some((programa, resto)) = partes.split_first() else { return false };
    let Some(programa) = en_el_camino(programa) else { return false };
    let mut c = if f.en_terminal {
        let Some(t) = terminal() else { return false };
        let mut c = Command::new(t);
        c.arg("-e").arg(programa);
        c
    } else {
        Command::new(programa)
    };
    c.args(resto);
    if !f.carpeta.is_empty() {
        c.current_dir(&f.carpeta);
    }
    soltar(c)
}

/// Un programa por su nombre o, si es un archivo o una dirección, con lo que el sistema tenga para ello.
pub fn abrir(archivo: &str, argumentos: Option<&str>) -> bool {
    if let Some(p) = en_el_camino(archivo) {
        let mut c = Command::new(p);
        c.args(argumentos.map(palabras).unwrap_or_default());
        return soltar(c);
    }
    let direccion = archivo.split_once(':').is_some_and(|(e, r)| e.len() > 1 && !r.is_empty() && e.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)));
    if argumentos.is_some() || !direccion && !Path::new(archivo).exists() {
        return false;
    }
    let mut c = match del_sistema("xdg-open") {
        p if p.is_absolute() => Command::new(p),
        _ => {
            let mut c = Command::new(del_sistema("gio"));
            c.arg("open");
            c
        }
    };
    c.arg(archivo);
    // Vuelve enseguida, con un error si no hay ningún programa para eso.
    let Ok(mut hijo) = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0).spawn() else { return false };
    let fin = Instant::now() + Duration::from_millis(250);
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

#[cfg(test)]
mod pruebas {
    use super::*;

    const EDITOR: &str = "[Desktop Entry]\nType=Application\nName=Text Editor\nName[es]=Editor de textos\nName[es_AR]=Editor\n\
        Exec=editor --nuevo %U\nStartupWMClass=Editor\n[Desktop Action nueva]\nName=Ventana nueva\nExec=editor -w\n";

    #[test]
    fn la_ficha_en_el_idioma_de_la_persona() {
        let de = |i: &[&str]| leer_ficha(EDITOR, &i.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap();
        assert_eq!(de(&["es_CO", "es"]).nombre, "Editor de textos");
        assert_eq!(de(&["es_AR", "es"]).nombre, "Editor");
        assert_eq!(de(&["fr_FR", "fr"]).nombre, "Text Editor");
        assert_eq!((de(&[]).orden.as_str(), de(&[]).clase.as_str()), ("editor --nuevo %U", "Editor"));
        assert_eq!(leer_ficha("[Desktop Entry]\nType=Link\nName=a\nExec=b", &[]), None);
        assert!(leer_ficha("[Desktop Entry]\nType=Application\nName=a\nExec=b\nNoDisplay=true", &[]).unwrap().oculto);
    }

    #[test]
    fn las_palabras_de_una_orden() {
        assert_eq!(palabras("editor --nuevo %U"), ["editor", "--nuevo"]);
        assert_eq!(palabras(r#""/opt/mi app/x" --a="b c" 100%% %f"#), ["/opt/mi app/x", "--a=b c", "100%"]);
        assert_eq!(palabras(r#"sh -c "echo \"hola\" \$X""#), ["sh", "-c", r#"echo "hola" $X"#]);
        assert_eq!(palabras(r#"a "" b"#), ["a", "", "b"]);
    }

    #[test]
    fn no_abre_lo_que_no_existe() {
        assert!(!abrir("programa-que-no-existe", None) && !abrir("programa-que-no-existe", Some("x")) && !abrir("/no/existe.txt", None));
    }
}
