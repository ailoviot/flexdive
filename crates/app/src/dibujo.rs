//! `flexdive --dibujo`: solo la ventana de dibujo, en su propio proceso (Linux y macOS; en Windows se dibuja en Paint).

use std::cell::Cell;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use anyhow::{Context, Result};
use manos::hoja;
use manos::tinta::{Capa, png};
use nucleo::Idioma;
use slint::{CloseRequestResponse, ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer, Timer, TimerMode};

use crate::VentanaDibujo;

/// Cada cuánto se mira si cambió la hoja: menos de lo que nota la vista, y mirar no cuesta casi nada.
const MIRAR: Duration = Duration::from_millis(40);

pub fn abrir(idioma: Idioma) -> Result<()> {
    // Ya hay una: enseña la misma hoja.
    let Some(_turno) = hoja::abrir_ventana() else { return Ok(()) };
    let ui = VentanaDibujo::new()?;
    ui.set_idioma(idioma.indice() as i32);
    if idioma != Idioma::Es {
        let _ = slint::select_bundled_translation(idioma.codigo());
    }
    let vista = Rc::new(Cell::new(None));
    let mirar = {
        let (ui, vista) = (ui.as_weak(), vista.clone());
        move || {
            let (Some(ui), Some(v)) = (ui.upgrade(), hoja::version()) else { return };
            if vista.get() == Some(v) {
                return;
            }
            let Some(capa) = hoja::leer() else { return };
            vista.set(Some(v));
            ui.set_por_guardar(capa.px.iter().any(|p| p[3] > 0));
            ui.set_donde("".into());
            ui.set_fallo("".into());
            ui.set_preguntando(false);
            ui.set_hoja(Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(sobre_blanco(&capa).as_flattened(), capa.ancho as u32, capa.alto as u32)));
        }
    };
    mirar();
    let reloj = Timer::default();
    reloj.start(TimerMode::Repeated, MIRAR, mirar);

    let debil = ui.as_weak();
    ui.on_guardar(move || {
        let Some(ui) = debil.upgrade().filter(|u| u.get_por_guardar()) else { return };
        let cerrando = ui.get_preguntando();
        match hoja::leer().context("no hay dibujo").and_then(|c| guardar(&c, &ui.get_nombre(), &imagenes())) {
            Ok(donde) => {
                ui.set_por_guardar(false);
                ui.set_donde(donde.display().to_string().into());
                if cerrando {
                    let _ = slint::quit_event_loop();
                }
            }
            Err(e) => ui.set_fallo(e.to_string().into()),
        }
        ui.set_preguntando(false);
    });
    ui.on_cerrar(|| {
        let _ = slint::quit_event_loop();
    });
    let debil = ui.as_weak();
    ui.window().on_close_requested(move || match debil.upgrade() {
        Some(ui) if ui.get_por_guardar() => {
            ui.set_preguntando(true);
            CloseRequestResponse::KeepWindowShown
        }
        _ => CloseRequestResponse::HideWindow,
    });
    Ok(ui.run()?)
}

fn sobre_blanco(capa: &Capa) -> Vec<[u8; 4]> {
    let mezcla = |v: u8, a: u8| ((u32::from(v) * u32::from(a) + 255 * (255 - u32::from(a)) + 127) / 255) as u8;
    capa.px.iter().map(|&[r, g, b, a]| [mezcla(r, a), mezcla(g, a), mezcla(b, a), 255]).collect()
}

/// En PNG, como se ve; nunca encima de otro archivo.
fn guardar(capa: &Capa, nombre: &str, carpeta: &Path) -> Result<PathBuf> {
    let datos = png(capa.ancho, capa.alto, &sobre_blanco(capa))?;
    std::fs::create_dir_all(carpeta)?;
    for n in 1.. {
        let ruta = carpeta.join(if n == 1 { format!("{nombre}.png") } else { format!("{nombre} {n}.png") });
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&ruta) {
            Ok(mut f) => {
                f.write_all(&datos).inspect_err(|_| drop(std::fs::remove_file(&ruta)))?;
                return Ok(ruta);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
    }
    unreachable!("siempre hay un número libre")
}

/// La carpeta de imágenes de la persona, se llame como se llame en su idioma.
fn imagenes() -> PathBuf {
    let casa = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let ajustes = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| casa.join(".config"));
    let dirs = std::fs::read_to_string(ajustes.join("user-dirs.dirs")).unwrap_or_default();
    de_user_dirs(&dirs, &casa).unwrap_or_else(|| casa.join("Pictures"))
}

/// `XDG_PICTURES_DIR="$HOME/Imágenes"`.
fn de_user_dirs(texto: &str, casa: &Path) -> Option<PathBuf> {
    let v = texto.lines().find_map(|l| l.trim().strip_prefix("XDG_PICTURES_DIR="))?.trim_matches('"');
    let r = match v.strip_prefix("$HOME") {
        Some(dentro) => casa.join(dentro.trim_start_matches('/')),
        None => PathBuf::from(v),
    };
    r.is_absolute().then_some(r)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_carpeta_de_imagenes() {
        let casa = Path::new("/home/ana");
        let v = |t: &str| de_user_dirs(t, casa);
        assert_eq!(v("# x\nXDG_MUSIC_DIR=\"$HOME/M\"\nXDG_PICTURES_DIR=\"$HOME/Imágenes\"\n"), Some(casa.join("Imágenes")));
        assert_eq!(v("XDG_PICTURES_DIR=\"/datos/fotos\""), Some("/datos/fotos".into()));
        assert_eq!(v("XDG_PICTURES_DIR=\"\""), None);
        assert_eq!(v(""), None);
    }

    #[test]
    fn guardar_nunca_pisa_otro_dibujo() {
        let c = std::env::temp_dir().join(format!("flexdive-guardar-{}", std::process::id()));
        let capa = Capa::nueva(4, 4);
        let a = guardar(&capa, "Dibujo", &c).unwrap();
        let b = guardar(&capa, "Dibujo", &c).unwrap();
        assert_eq!((a, b), (c.join("Dibujo.png"), c.join("Dibujo 2.png")));
        assert!(std::fs::read(c.join("Dibujo.png")).unwrap().starts_with(b"\x89PNG"));
        std::fs::remove_dir_all(c).unwrap();
    }
}
