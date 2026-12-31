//! Instala y encuentra los agentes de suscripción (ChatGPT con Codex, Gemini con Antigravity…), cada uno en
//! `datos\agentes\<id>\<versión>`: nada va al disco C ni a tu configuración de npm.
//!
//! - Qué bajar y cómo arrancarlo lo dice el registro oficial de ACP (`nucleo::agentes::REGISTRO`).
//! - Una descarga directa se verifica con su SHA-256 (si el registro lo publica) y se descomprime con el `tar`
//!   del sistema; un paquete de npm se instala con npm en su carpeta, con su propia caché.
//! - Lo instalado queda descrito en `instalado.json`: así el cerebro sabe qué arrancar sin preguntar a internet.

use std::path::{Path, PathBuf};
use std::process::Command;

use nucleo::agentes::{self, Distribucion, Instalado};
use plataforma::procesos::{self, buscar_node};
use serde_json::Value;

use crate::descargas::{descargar, descomprimir, esperar, traer};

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

/// Un programa bajado suelto llega sin permiso para ejecutarse (en Windows no hace falta).
fn hacer_ejecutable(ruta: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(ruta, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    let _ = ruta;
    Ok(())
}

/// El programa de un agente que puso flexDive.
fn propio(base: &Path, id: &str) -> Option<PathBuf> {
    instalado(base, id).map(|i| PathBuf::from(i.programa))
}

/// OpenCode: el que ya tengas para la terminal o, si no, el que puso flexDive. La aplicación de escritorio de
/// OpenCode no sirve: no trae el programa con el que se habla (31-12).
pub fn opencode(base: &Path) -> Option<PathBuf> {
    cerebro::acp::buscar_opencode().or_else(|| propio(base, agentes::OPENCODE))
}

/// Claude Code: el tuyo o, si no, el que puso flexDive (la aplicación de escritorio de Claude tampoco lo trae).
pub fn claude(base: &Path, configurado: &str) -> Option<PathBuf> {
    cerebro::claude_code::buscar_ejecutable(configurado).or_else(|| propio(base, agentes::CLAUDE))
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

/// La última versión de un agente para este sistema: Claude Code, de su página oficial; los demás, del registro de ACP.
fn disponible(id: &str) -> Result<(String, Distribucion), String> {
    let leer = |url: &str| -> Result<Value, String> { serde_json::from_slice(&traer(url)?).map_err(|e| format!("no se entiende {url}: {e}")) };
    if id == agentes::CLAUDE {
        let base = agentes::DESCARGAS_DE_CLAUDE;
        let version = String::from_utf8_lossy(&traer(&format!("{base}/latest"))?).trim().to_string();
        let m = leer(&format!("{base}/{version}/manifest.json"))?;
        return agentes::distribucion_de_claude(&m, std::env::consts::OS, std::env::consts::ARCH).ok_or_else(|| "no hay Claude Code para este sistema".into());
    }
    agentes::distribucion(&leer(agentes::REGISTRO)?, id, &agentes::plataforma()).ok_or_else(|| format!("el registro de ACP no trae {id} para este sistema"))
}

/// Instala la última versión de un agente (o la deja como está si ya es esa) y dice cómo arrancarlo. Bloquea:
/// llamarlo en su propio hilo.
pub fn instalar(base: &Path, id: &str, avance: &dyn Fn(Paso)) -> Result<Instalado, Fallo> {
    avance(Paso::Registro);
    let (version, d) = disponible(id)?;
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
            descargar(&url, &destino, &|megas, total| avance(Paso::Descargando { megas, total }))?;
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
                let r = descomprimir(&destino, &dir);
                let _ = std::fs::remove_file(&destino);
                r?;
            } else {
                hacer_ejecutable(&destino)?;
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
            esperar(c, "npm", &|segundos| avance(Paso::Npm { segundos }))?;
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
    fn hay_opencode_y_claude_para_este_sistema() {
        for id in [agentes::OPENCODE, agentes::CLAUDE] {
            let (v, d) = disponible(id).unwrap();
            println!("{id} {v}: {d:?}");
        }
    }

    /// Los baja y los instala de verdad en FLEXDIVE_AGENTES_PRUEBA (unos 450 MB): solo a mano.
    #[test]
    #[ignore]
    fn instala_opencode_y_claude() {
        let base = PathBuf::from(std::env::var("FLEXDIVE_AGENTES_PRUEBA").unwrap());
        for id in [agentes::OPENCODE, agentes::CLAUDE] {
            let i = instalar(&base, id, &|_| {}).unwrap();
            let o = Command::new(propio(&base, id).unwrap()).arg("--version").output().unwrap();
            println!("{id} {}: responde {}", i.version, String::from_utf8_lossy(&o.stdout).trim());
            assert!(o.status.success());
        }
    }

    /// Sale a internet: solo a mano.
    #[test]
    #[ignore]
    fn trae_el_registro() {
        let r: Value = serde_json::from_slice(&traer(agentes::REGISTRO).unwrap()).unwrap();
        assert!(r["agents"].as_array().is_some_and(|a| !a.is_empty()));
        assert!(traer("https://github.com/no-existe-flexdive/nada/releases/download/x/y").is_err());
    }
}
