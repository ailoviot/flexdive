//! Herramienta de desarrollo: recorta un PNG. Uso: recortar <entrada.png> <salida.png> <x> <y> <ancho> <alto>
use anyhow::{Context, Result};

fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize| -> Result<u32> { a.get(i).context("faltan números")?.parse().context("número") };
    let img = image::open(a.first().context("entrada")?)?;
    img.crop_imm(n(2)?, n(3)?, n(4)?, n(5)?).save(a.get(1).context("salida")?)?;
    Ok(())
}
