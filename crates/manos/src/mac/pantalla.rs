//! La pantalla principal, en puntos: la captura de una Retina trae más píxeles que las medidas del ratón.

use anyhow::{Context as _, Result};
use image::RgbaImage;
use image::imageops::thumbnail;
use plataforma::mac::ventanas;

pub struct Pantalla(xcap::Monitor);

pub fn principal() -> Result<Pantalla> {
    crate::sistema::monitor_principal().map(Pantalla)
}

fn sin(fuera: &[u32], marco: (i32, i32, u32, u32)) -> Option<RgbaImage> {
    let (w, h, fila, p) = ventanas::pantalla_sin(fuera, marco)?;
    let mut img = RgbaImage::new(w, h);
    for (y, linea) in img.chunks_exact_mut(w as usize * 4).enumerate() {
        for (d, o) in linea.chunks_exact_mut(4).zip(p.get(y * fila..)?.chunks_exact(4)) {
            d.copy_from_slice(&[o[2], o[1], o[0], 255]);
        }
    }
    Some(img)
}

impl Pantalla {
    pub fn x(&self) -> Result<i32> {
        Ok(self.0.x()?)
    }

    pub fn y(&self) -> Result<i32> {
        Ok(self.0.y()?)
    }

    pub fn width(&self) -> Result<u32> {
        Ok(self.0.width()?)
    }

    pub fn height(&self) -> Result<u32> {
        Ok(self.0.height()?)
    }

    pub fn capture_image(&self) -> Result<RgbaImage> {
        let (w, h) = (self.width()?, self.height()?);
        let reservadas: Vec<u32> = ventanas::en_pantalla().iter().filter(|v| v.reservada).map(|v| v.id).collect();
        let img = match reservadas.is_empty() {
            true => self.0.capture_image()?,
            false => sin(&reservadas, (self.x()?, self.y()?, w, h)).context("la pantalla no se dejó capturar")?,
        };
        Ok(if img.dimensions() == (w, h) { img } else { thumbnail(&img, w, h) })
    }
}
