//! La pantalla principal, en puntos: la captura de una Retina trae más píxeles que las medidas del ratón.

use anyhow::Result;
use image::RgbaImage;
use image::imageops::thumbnail;

pub struct Pantalla(xcap::Monitor);

pub fn principal() -> Result<Pantalla> {
    crate::sistema::monitor_principal().map(Pantalla)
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
        let img = self.0.capture_image()?;
        let (w, h) = (self.width()?, self.height()?);
        Ok(if img.dimensions() == (w, h) { img } else { thumbnail(&img, w, h) })
    }
}
