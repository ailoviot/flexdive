//! El portapapeles: leer lo copiado, copiar un texto y pegar imágenes sin perder lo que la persona tenía.

use anyhow::Result;

use crate::so::portapapeles as so;

/// Cuántas veces ha cambiado (sin abrirlo): para notar que copiaste algo nuevo.
pub fn cambios() -> u32 {
    so::cambios()
}

/// El texto copiado, si hay.
pub fn texto() -> Option<String> {
    so::texto()
}

/// Copia un texto (para el botón «Copiar enlace»). `false` si no se pudo.
pub fn poner(texto: &str) -> bool {
    so::poner(texto)
}

/// Lo que la persona tenía copiado. Al soltarlo, vuelve a su sitio (salvo que haya copiado otra cosa entre tanto).
pub struct Prestado(so::Prestado);

impl Prestado {
    pub fn tomar() -> Result<Self> {
        so::Prestado::tomar().map(Self)
    }

    /// Pone una imagen RGBA (filas de arriba abajo) y la misma en PNG, fuera del historial del sistema y de la nube.
    pub fn poner_imagen(&mut self, ancho: usize, alto: usize, px: &[[u8; 4]], png: Vec<u8>) -> Result<()> {
        self.0.poner_imagen(ancho, alto, px, png)
    }
}
