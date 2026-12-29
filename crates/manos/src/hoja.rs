//! La hoja de dibujo de flexDive en Linux y macOS, donde no hay un programa de dibujo de serie. Quien dibuja (la app o
//! las manos) la deja en la carpeta de recados y la ventana, que es otro proceso (`flexdive --dibujo`), la enseña según
//! cambia. Así el dibujo sigue ahí aunque flexDive se cierre.

use std::fs;
use std::io::{BufRead, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use plataforma::candado::Turno;

use crate::tinta::Capa;

/// El argumento con que flexDive abre solo la ventana de dibujo.
pub const ARGUMENTO: &str = "--dibujo";

const MARCA: &str = "hoja 1";
/// Nadie dibuja más grande: con más, el archivo no es nuestro.
const TOPE: usize = 16_000_000;

fn carpeta() -> Result<PathBuf> {
    let c = plataforma::carpeta_de_recados().join(format!("flexdive-dibujo{}", plataforma::instancia::sufijo()));
    match fs::DirBuilder::new().mode(0o700).create(&c) {
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e).context("no pude preparar la hoja de dibujo"),
        _ => {}
    }
    // Sin XDG_RUNTIME_DIR es la carpeta temporal de todos: que nadie la haya puesto antes.
    let m = fs::symlink_metadata(&c)?;
    if !m.is_dir() || m.mode() & 0o077 != 0 {
        bail!("la carpeta de la hoja de dibujo no es solo tuya");
    }
    Ok(c)
}

/// Escribe `datos` en un archivo de la carpeta, de una vez: la ventana nunca ve media hoja.
fn escribir(nombre: &str, partes: &[&[u8]]) -> Result<()> {
    let c = carpeta()?;
    let nuevo = c.join(format!("{nombre}.{}", std::process::id()));
    let mut f = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&nuevo)?;
    for p in partes {
        f.write_all(p)?;
    }
    drop(f);
    Ok(fs::rename(&nuevo, c.join(nombre))?)
}

pub fn guardar(capa: &Capa) -> Result<()> {
    escribir("hoja", &[format!("{MARCA} {} {}\n", capa.ancho, capa.alto).as_bytes(), capa.px.as_flattened()])
}

pub fn leer() -> Option<Capa> {
    let datos = fs::read(carpeta().ok()?.join("hoja")).ok()?;
    let mut resto = datos.as_slice();
    let mut linea = String::new();
    resto.read_line(&mut linea).ok()?;
    let (ancho, alto) = linea.trim_end().strip_prefix(MARCA)?.trim().split_once(' ')?;
    let (ancho, alto): (usize, usize) = (ancho.parse().ok()?, alto.parse().ok()?);
    let (px, sobra) = resto.as_chunks::<4>();
    let cabe = ancho.checked_mul(alto).is_some_and(|n| n > 0 && n <= TOPE && n == px.len());
    (cabe && sobra.is_empty()).then(|| Capa { ancho, alto, px: px.to_vec() })
}

/// Cambia cada vez que se guarda la hoja.
pub fn version() -> Option<(u64, i64, i64)> {
    let m = fs::metadata(carpeta().ok()?.join("hoja")).ok()?;
    Some((m.ino(), m.mtime(), m.mtime_nsec()))
}

fn turno(espera: Duration) -> Option<Turno> {
    Turno::pedir(&format!("Dibujo{}", plataforma::instancia::sufijo()), espera)
}

/// La ventana se queda con la hoja mientras está abierta. `None`: ya hay otra.
pub fn abrir_ventana() -> Option<Turno> {
    let t = turno(Duration::from_millis(500))?;
    let _ = escribir("ventana", &[std::process::id().to_string().as_bytes()]);
    Some(t)
}

pub fn abierta() -> bool {
    turno(Duration::ZERO).is_none()
}

/// El proceso de la ventana, si está abierta.
pub fn proceso() -> Option<u32> {
    let p = fs::read_to_string(carpeta().ok()?.join("ventana")).ok()?.parse().ok()?;
    abierta().then_some(p)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lo_que_se_guarda_se_lee_igual() {
        // Una carpeta propia: no toca la hoja de nadie.
        // SAFETY: ninguna otra prueba de este crate lee esta variable.
        unsafe { std::env::set_var("FLEXDIVE_INSTANCIA", format!("hoja-{}", std::process::id())) };
        assert!(leer().is_none());
        let mut capa = Capa::nueva(3, 2);
        capa.px[4] = [1, 2, 3, 4];
        guardar(&capa).unwrap();
        let antes = version().unwrap();
        let l = leer().unwrap();
        assert_eq!((l.ancho, l.alto, &l.px), (3, 2, &capa.px));
        guardar(&capa).unwrap();
        assert_ne!(version().unwrap(), antes);
        for mala in ["hoja 1 9 9\n123", "hoja 1 0 0\n", "hoja 1 99999999999 99999999999\n", "otra cosa"] {
            escribir("hoja", &[mala.as_bytes()]).unwrap();
            assert!(leer().is_none(), "{mala}");
        }
        assert!(!abierta());
        let t = abrir_ventana().unwrap();
        assert!(abierta() && proceso() == Some(std::process::id()) && abrir_ventana().is_none());
        drop(t);
        assert!(proceso().is_none());
        fs::remove_dir_all(carpeta().unwrap()).unwrap();
    }
}
