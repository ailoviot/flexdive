//! Instala y encuentra los agentes de suscripción (ChatGPT con Codex, Gemini con Antigravity…), cada uno en
//! `datos\agentes\<id>\<versión>`: nada va al disco C ni a tu configuración de npm.
//!
//! - Qué bajar y cómo arrancarlo lo dice el registro oficial de ACP (`nucleo::agentes::REGISTRO`).
//! - Una descarga directa se verifica con su SHA-256 (si el registro lo publica) y se descomprime con el `tar`
//!   del sistema; un paquete de npm se instala con npm en su carpeta, con su propia caché.
//! - Lo instalado queda descrito en `instalado.json`: así el cerebro sabe qué arrancar sin preguntar a internet.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use nucleo::agentes::{self, Distribucion, Instalado};
use plataforma::procesos::{self, Consola, buscar_node, del_sistema};
use serde_json::Value;

/// Lo más que se espera a una instalación (npm con un paquete grande y una conexión lenta).
const LIMITE: Duration = Duration::from_secs(15 * 60);

/// Cómo va la instalación, para mostrarlo en la pestaña IA.
pub enum Paso {
    /// Consultando el registro de ACP.
    Registro,
    /// Megas bajados y, si se sabe, el total.
    Descargando { megas: f64, total: Option<f64> },
    Verificando,
    Descomprimiendo,
    /// npm trabajando (segundos que lleva).
    Npm { segundos: u64 },
}

/// Por qué no se pudo instalar.
#[derive(Debug)]
pub enum Fallo {
    /// El agente va por npm y este PC no tiene Node.js.
    SinNode,
    Otro(String),
}

impl From<String> for Fallo {
    fn from(s: String) -> Fallo {
        Fallo::Otro(s)
    }
}

impl std::fmt::Display for Fallo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fallo::SinNode => write!(f, "hace falta Node.js"),
            Fallo::Otro(s) => write!(f, "{s}"),
        }
    }
}

/// Lo instalado de un agente, si su programa sigue ahí (con la ruta completa del programa). En `instalado.json`
/// la ruta va relativa a la carpeta del agente: la carpeta se puede copiar a otro flexDive sin volver a bajarla.
pub fn instalado(base: &Path, id: &str) -> Option<Instalado> {
    let carpeta = base.join(id);
    let texto = std::fs::read(carpeta.join("instalado.json")).ok()?;
    let mut i: Instalado = serde_json::from_slice(&texto).ok()?;
    let ruta = carpeta.join(&i.programa);
    i.programa = ruta.to_string_lossy().into_owned();
    ruta.is_file().then_some(i)
}

/// La ruta del programa relativa a la carpeta del agente (como se guarda).
fn relativa(carpeta_agente: &Path, ruta: &Path) -> String {
    ruta.strip_prefix(carpeta_agente).unwrap_or(ruta).to_string_lossy().into_owned()
}

/// «./bin/x» del registro, con las barras de este sistema.
fn ruta_de_aqui(ruta: &str) -> String {
    ruta.trim_start_matches("./").replace('/', std::path::MAIN_SEPARATOR_STR)
}

/// Con qué se arranca lo instalado: el programa, sus argumentos y su entorno.
pub fn comando(i: &Instalado) -> Result<(PathBuf, Vec<String>, Vec<(String, String)>), String> {
    let entorno: Vec<(String, String)> = i.entorno.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    if i.con_node {
        let node = buscar_node().ok_or("hace falta Node.js para este agente")?;
        let mut args = vec![i.programa.clone()];
        args.extend(i.argumentos.iter().cloned());
        Ok((node, args, entorno))
    } else {
        Ok((PathBuf::from(&i.programa), i.argumentos.clone(), entorno))
    }
}

/// Baja `url` sin `curl`, que Linux no siempre trae: por la conexión de flexDive (sigue redirecciones y usa el proxy).
fn bajar(url: &str, tope: Duration, al_llegar: &mut dyn FnMut(&[u8])) -> Result<(), String> {
    use plataforma::red::{Cliente, Corte};
    let mal = |e: anyhow::Error| format!("no pude traer {url}: {e}");
    let c = Cliente::nuevo(url).map_err(mal)?;
    let d = c.direccion();
    let ruta = if d.consulta.is_empty() { d.ruta.clone() } else { format!("{}?{}", d.ruta, d.consulta) };
    let (inicio, mut tarde) = (Instant::now(), false);
    c.get_trozos(&ruta, "", &Corte::default(), None, |t| {
        al_llegar(t);
        tarde = inicio.elapsed() > tope;
        !tarde
    })
    .map_err(mal)?;
    if tarde { Err("la descarga tardó demasiado".into()) } else { Ok(()) }
}

/// Una página o un archivo pequeño, con el `curl` del sistema (sigue redirecciones; tope de 30 s).
fn traer(url: &str) -> Result<Vec<u8>, String> {
    if !cfg!(windows) {
        let mut datos = Vec::new();
        bajar(url, Duration::from_secs(30), &mut |t| datos.extend_from_slice(t))?;
        return Ok(datos);
    }
    let salida = Command::new(del_sistema("curl"))
        .args(["-sSL", "--fail", "--max-time", "30", url])
        .sin_ventana()
        .output()
        .map_err(|e| format!("no pude usar curl: {e}"))?;
    if !salida.status.success() {
        return Err(format!("no pude traer {url}: {}", String::from_utf8_lossy(&salida.stderr).trim()));
    }
    Ok(salida.stdout)
}

/// El tamaño de una descarga en megas, si el servidor lo dice (sin bajarla).
fn tamano(url: &str) -> Option<f64> {
    let salida = Command::new(del_sistema("curl"))
        .args(["-sIL", "--max-time", "15", url])
        .sin_ventana()
        .output()
        .ok()?;
    let texto = String::from_utf8_lossy(&salida.stdout);
    // Con redirecciones vienen varias cabeceras: vale la última.
    texto
        .lines()
        .filter_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim().eq_ignore_ascii_case("content-length").then(|| v.trim().parse::<f64>().ok()).flatten()
        })
        .last()
        .filter(|b| *b > 0.0)
        .map(|b| b / 1_048_576.0)
}

/// Baja `url` a `destino` contando los megas mientras llegan.
fn descargar(url: &str, destino: &Path, avance: &dyn Fn(Paso)) -> Result<(), String> {
    if !cfg!(windows) {
        let mut f = std::fs::File::create(destino).map_err(|e| e.to_string())?;
        let (mut bien, mut bytes, mut dicho) = (Ok(()), 0usize, Instant::now());
        bajar(url, LIMITE, &mut |t| {
            if bien.is_ok() {
                bien = std::io::Write::write_all(&mut f, t);
            }
            bytes += t.len();
            if dicho.elapsed() > Duration::from_millis(400) {
                dicho = Instant::now();
                avance(Paso::Descargando { megas: bytes as f64 / 1_048_576.0, total: None });
            }
        })?;
        return bien.map_err(|e| e.to_string());
    }
    let total = tamano(url);
    let mut hijo = Command::new(del_sistema("curl"))
        .args(["-sSL", "--fail", "--retry", "2", "-o"])
        .arg(destino)
        .arg(url)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .sin_ventana()
        .spawn()
        .map_err(|e| format!("no pude usar curl: {e}"))?;
    let inicio = Instant::now();
    loop {
        if let Some(estado) = hijo.try_wait().map_err(|e| e.to_string())? {
            if !estado.success() {
                let mut error = String::new();
                if let Some(mut e) = hijo.stderr.take() {
                    let _ = std::io::Read::read_to_string(&mut e, &mut error);
                }
                return Err(format!("la descarga falló: {}", error.trim()));
            }
            return Ok(());
        }
        if inicio.elapsed() > LIMITE {
            let _ = hijo.kill();
            return Err("la descarga tardó demasiado".into());
        }
        let megas = std::fs::metadata(destino).map(|m| m.len() as f64 / 1_048_576.0).unwrap_or(0.0);
        avance(Paso::Descargando { megas, total });
        thread::sleep(Duration::from_millis(400));
    }
}

/// Corre un programa sin ventana hasta que termina, avisando los segundos que lleva.
fn esperar(mut c: Command, que: &str, avance: &dyn Fn(Paso)) -> Result<(), String> {
    let mut hijo = c
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .sin_ventana()
        .spawn()
        .map_err(|e| format!("no pude usar {que}: {e}"))?;
    // El error se lee mientras corre (si no, un error largo llenaría la tubería y lo trabaría).
    let errores = hijo.stderr.take();
    let lector = thread::spawn(move || {
        let mut t = String::new();
        if let Some(mut e) = errores {
            let _ = std::io::Read::read_to_string(&mut e, &mut t);
        }
        t
    });
    let inicio = Instant::now();
    loop {
        if let Some(estado) = hijo.try_wait().map_err(|e| e.to_string())? {
            let error = lector.join().unwrap_or_default();
            if estado.success() {
                return Ok(());
            }
            let ultima = error.lines().rev().map(str::trim).find(|l| !l.is_empty()).unwrap_or("sin detalle").to_string();
            return Err(format!("{que} falló: {ultima}"));
        }
        if inicio.elapsed() > LIMITE {
            let _ = hijo.kill();
            return Err(format!("{que} tardó demasiado"));
        }
        if que == "npm" {
            avance(Paso::Npm { segundos: inicio.elapsed().as_secs() });
        }
        thread::sleep(Duration::from_millis(500));
    }
}

/// Instala la última versión de un agente (o la deja como está si ya es esa) y dice cómo arrancarlo. Bloquea:
/// llamarlo en su propio hilo.
pub fn instalar(base: &Path, id: &str, avance: &dyn Fn(Paso)) -> Result<Instalado, Fallo> {
    avance(Paso::Registro);
    let registro: Value = serde_json::from_slice(&traer(agentes::REGISTRO)?).map_err(|e| format!("el registro de ACP no se entiende: {e}"))?;
    let (version, d) = agentes::distribucion(&registro, id, &agentes::plataforma())
        .ok_or_else(|| format!("el registro de ACP no trae {id} para este sistema"))?;
    if let Some(ya) = instalado(base, id).filter(|i| i.version == version) {
        return Ok(ya);
    }
    let carpeta_agente = base.join(id);
    let nombre_version: String = if version.is_empty() { "actual".into() } else { version.chars().map(|c| if c.is_ascii_alphanumeric() || ".-_".contains(c) { c } else { '_' }).collect() };
    let dir = carpeta_agente.join(&nombre_version);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("no pude crear {}: {e}", dir.display()))?;
    let resultado = match d {
        Distribucion::Binario { url, programa, argumentos, entorno, sha256: esperado } => {
            let relativo = ruta_de_aqui(&programa);
            let archivo = agentes::archivo_de_url(&url);
            let comprimido = agentes::es_comprimido(&archivo);
            // Un .exe suelto se guarda con el nombre con que el registro lo arranca.
            let destino = if comprimido { carpeta_agente.join(&archivo) } else { dir.join(&relativo) };
            descargar(&url, &destino, avance)?;
            if let Some(esperado) = esperado {
                avance(Paso::Verificando);
                let real = procesos::sha256(&destino)?;
                if real != esperado {
                    let _ = std::fs::remove_file(&destino);
                    return Err(Fallo::Otro(format!("la descarga no coincide con la publicada (SHA-256 {real})")));
                }
            }
            if comprimido {
                avance(Paso::Descomprimiendo);
                let mut c = Command::new(del_sistema("tar"));
                c.arg("-xf").arg(&destino).arg("-C").arg(&dir);
                let r = esperar(c, "tar", avance);
                let _ = std::fs::remove_file(&destino);
                r?;
            }
            let ruta = dir.join(&relativo);
            if !ruta.is_file() {
                return Err(Fallo::Otro(format!("no encuentro {relativo} en lo descargado")));
            }
            Instalado {
                version: version.clone(),
                programa: relativa(&carpeta_agente, &ruta),
                argumentos,
                entorno: entorno.into_iter().collect(),
                con_node: false,
            }
        }
        Distribucion::Npm { paquete, argumentos, entorno } => {
            let node = buscar_node().ok_or(Fallo::SinNode)?;
            let npm = procesos::npm_de(&node);
            if !npm.is_file() {
                return Err(Fallo::SinNode);
            }
            let mut c = Command::new(&npm);
            c.args(["install", "--prefix"])
                .arg(&dir)
                .arg("--cache")
                .arg(base.join(".npm"))
                .args(["--no-audit", "--no-fund", "--no-update-notifier", "--loglevel=error", "--omit=dev"])
                .arg(&paquete)
                .current_dir(&dir);
            esperar(c, "npm", avance)?;
            let nombre = agentes::nombre_de_paquete(&paquete);
            let carpeta_paquete = nombre.split('/').fold(dir.join("node_modules"), |r, parte| r.join(parte));
            let pj: Value = std::fs::read(carpeta_paquete.join("package.json"))
                .ok()
                .and_then(|t| serde_json::from_slice(&t).ok())
                .ok_or_else(|| format!("npm no dejó {nombre}"))?;
            let relativo = agentes::programa_de_paquete(&pj, &paquete).ok_or_else(|| format!("{nombre} no dice qué programa arranca"))?;
            let ruta = carpeta_paquete.join(ruta_de_aqui(&relativo));
            if !ruta.is_file() {
                return Err(Fallo::Otro(format!("no encuentro {} en lo instalado", ruta.display())));
            }
            let con_node = !ruta.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"));
            Instalado {
                version: version.clone(),
                programa: relativa(&carpeta_agente, &ruta),
                argumentos,
                entorno: entorno.into_iter().collect(),
                con_node,
            }
        }
    };
    let json = serde_json::to_vec_pretty(&resultado).map_err(|e| e.to_string())?;
    std::fs::write(carpeta_agente.join("instalado.json"), json).map_err(|e| e.to_string())?;
    let resultado = instalado(base, id).ok_or_else(|| format!("no encuentro {} tras instalarlo", resultado.programa))?;
    // Las versiones viejas sobran (si alguna está en uso, se queda hasta la próxima vez).
    if let Ok(entradas) = std::fs::read_dir(&carpeta_agente) {
        for e in entradas.flatten() {
            if e.path().is_dir() && e.file_name() != nombre_version.as_str() {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
    Ok(resultado)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Sale a internet: solo a mano.
    #[test]
    #[ignore]
    fn trae_el_registro() {
        let r: Value = serde_json::from_slice(&traer(agentes::REGISTRO).unwrap()).unwrap();
        assert!(r["agents"].as_array().is_some_and(|a| !a.is_empty()));
        assert!(traer("https://github.com/no-existe-flexdive/nada/releases/download/x/y").is_err());
    }
}
