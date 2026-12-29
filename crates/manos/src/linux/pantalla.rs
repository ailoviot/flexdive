//! La pantalla principal: por X11 o, en GNOME con Wayland, por su extensión (si no, pediría permiso en cada captura).

use anyhow::{Context, Result, anyhow};
use image::RgbaImage;
use image::imageops::{FilterType, resize};
use plataforma::gnome::{Gnome, gnome};

pub enum Pantalla {
    X(xcap::Monitor),
    Gnome(&'static Gnome, (i32, i32, i32, i32)),
}

pub fn principal() -> Result<Pantalla> {
    match gnome() {
        Some(g) => Ok(Pantalla::Gnome(g, g.marco()?)),
        None => crate::sistema::monitor_principal().map(Pantalla::X),
    }
}

impl Pantalla {
    pub fn x(&self) -> Result<i32> {
        match self {
            Pantalla::X(m) => Ok(m.x()?),
            Pantalla::Gnome(_, m) => Ok(m.0),
        }
    }

    pub fn y(&self) -> Result<i32> {
        match self {
            Pantalla::X(m) => Ok(m.y()?),
            Pantalla::Gnome(_, m) => Ok(m.1),
        }
    }

    pub fn width(&self) -> Result<u32> {
        match self {
            Pantalla::X(m) => Ok(m.width()?),
            Pantalla::Gnome(_, m) => Ok(m.2.unsigned_abs()),
        }
    }

    pub fn height(&self) -> Result<u32> {
        match self {
            Pantalla::X(m) => Ok(m.height()?),
            Pantalla::Gnome(_, m) => Ok(m.3.unsigned_abs()),
        }
    }

    pub fn capture_image(&self) -> Result<RgbaImage> {
        match self {
            Pantalla::X(m) => Ok(m.capture_image()?),
            Pantalla::Gnome(g, _) => {
                let ((_, _, w, h), png) = g.pantalla()?;
                let img = image::load_from_memory_with_format(&png, image::ImageFormat::Png).context("captura ilegible")?.into_rgba8();
                let (w, h) = (u32::try_from(w)?, u32::try_from(h)?);
                if w == 0 || h == 0 {
                    return Err(anyhow!("no hay pantallas"));
                }
                // En una pantalla de alta densidad la imagen trae más píxeles que las medidas del ratón.
                Ok(if img.dimensions() == (w, h) { img } else { resize(&img, w, h, FilterType::Triangle) })
            }
        }
    }
}
