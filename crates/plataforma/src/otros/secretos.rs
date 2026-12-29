//! En Linux, en el llavero del escritorio. Donde no hay (y en macOS, por ahora), en un archivo que solo puede leer la
//! persona, en su carpeta de datos: la misma protección que las variables de usuario de Windows.

use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, Result};

/// Lo ya leído: preguntar al llavero en cada frase la retrasaría. Nadie más cambia estas claves.
static LEIDAS: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);

fn recordar(nombre: &str, valor: Option<&str>) {
    if let Ok(mut l) = LEIDAS.lock() {
        l.get_or_insert_default().insert(nombre.into(), valor.map(Into::into));
    }
}

pub fn guardar(nombre: &str, valor: &str) -> Result<()> {
    if !en_el_llavero(nombre, valor)? {
        Archivo::de_la_persona()?.cambiar(nombre, Some(valor))?;
    }
    recordar(nombre, Some(valor));
    Ok(())
}

pub fn borrar(nombre: &str) -> Result<()> {
    #[cfg(target_os = "linux")]
    if let Some(l) = crate::llavero::Llavero::abrir() {
        l.borrar(nombre)?;
    }
    Archivo::de_la_persona()?.cambiar(nombre, None)?;
    recordar(nombre, None);
    Ok(())
}

pub fn leer(nombre: &str) -> Option<String> {
    if let Some(v) = LEIDAS.lock().ok()?.as_ref().and_then(|l| l.get(nombre)) {
        return v.clone();
    }
    #[cfg(target_os = "linux")]
    if let Some(l) = crate::llavero::Llavero::abrir() {
        use crate::llavero::Leida;
        match l.leer(nombre, crate::secretos::avisar_cambio) {
            Ok(Leida::Valor(v)) => {
                recordar(nombre, Some(&v));
                return Some(v);
            }
            Ok(Leida::NoEsta) => {}
            // No se recuerda: al abrirse, se lee.
            Ok(Leida::Cerrado) | Err(_) => return None,
        }
    }
    let v = Archivo::de_la_persona().ok().and_then(|a| a.todas().remove(nombre));
    recordar(nombre, v.as_deref());
    v
}

/// `false`: no hay llavero.
#[cfg(target_os = "linux")]
fn en_el_llavero(nombre: &str, valor: &str) -> Result<bool> {
    let Some(l) = crate::llavero::Llavero::abrir() else { return Ok(false) };
    if l.listo_para_guardar() {
        l.guardar(nombre, valor)?;
        // Una anterior, de cuando no había llavero, ya sobra.
        let _ = Archivo::de_la_persona().and_then(|a| a.cambiar(nombre, None));
        return Ok(true);
    }
    // El escritorio le va a pedir abrirlo. La clave ya sirve mientras tanto; si no quiere, dura hasta cerrar flexDive.
    let (nombre, valor) = (nombre.to_string(), valor.to_string());
    std::thread::spawn(move || l.guardar(&nombre, &valor));
    Ok(true)
}

#[cfg(not(target_os = "linux"))]
fn en_el_llavero(_nombre: &str, _valor: &str) -> Result<bool> {
    Ok(false)
}

struct Archivo(PathBuf);

impl Archivo {
    fn de_la_persona() -> Result<Self> {
        let casa = || std::env::var_os("HOME").map(PathBuf::from);
        let datos = if cfg!(target_os = "macos") {
            casa().map(|c| c.join("Library/Application Support"))
        } else {
            std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|d| d.is_absolute()).or_else(|| casa().map(|c| c.join(".local/share")))
        };
        Ok(Self(datos.context("no encuentro tu carpeta de datos")?.join("flexdive/claves.json")))
    }

    fn todas(&self) -> BTreeMap<String, String> {
        let datos = std::fs::read(&self.0).unwrap_or_default();
        let v: serde_json::Value = serde_json::from_slice(&datos).unwrap_or_default();
        let pares = v.as_object().into_iter().flatten();
        pares.filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect()
    }

    /// Se escribe aparte, ya cerrado a los demás, y se cambia de una vez: un corte no deja las claves a medias.
    fn cambiar(&self, nombre: &str, valor: Option<&str>) -> Result<()> {
        let mut todas = self.todas();
        let antes = todas.get(nombre).cloned();
        if antes.as_deref() == valor {
            return Ok(());
        }
        match valor {
            Some(v) => drop(todas.insert(nombre.into(), v.into())),
            None => drop(todas.remove(nombre)),
        }
        let carpeta = self.0.parent().unwrap_or(Path::new("/"));
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(carpeta).context("no pude crear la carpeta de claves")?;
        let nuevo = self.0.with_extension(format!("{}.nuevo", std::process::id()));
        let escribir = || -> std::io::Result<()> {
            let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&nuevo)?;
            f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
            f.write_all(serde_json::json!(todas).to_string().as_bytes())?;
            f.sync_all()?;
            std::fs::rename(&nuevo, &self.0)
        };
        escribir().inspect_err(|_| drop(std::fs::remove_file(&nuevo))).context("no pude guardar la clave")
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_archivo_es_solo_de_la_persona() {
        let carpeta = std::env::temp_dir().join(format!("flexdive-claves-{}", std::process::id()));
        let a = Archivo(carpeta.join("claves.json"));
        a.cambiar("UNA", Some("1")).unwrap();
        a.cambiar("OTRA", Some("ñ\"2")).unwrap();
        a.cambiar("UNA", None).unwrap();
        assert_eq!(a.todas(), BTreeMap::from([("OTRA".to_string(), "ñ\"2".to_string())]));
        assert_eq!(std::fs::metadata(&a.0).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::metadata(&carpeta).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(carpeta.read_dir().unwrap().count(), 1, "quedó algo a medias");
        std::fs::remove_dir_all(&carpeta).unwrap();
    }
}
