//! Pinta figuras en memoria con bordes suaves (sin Windows: se prueba solo).

use anyhow::Result;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder};
use nucleo::dibujo::{Caja, Figura, Forma, Punto, Trazo};

/// Subfilas por píxel: bordes suaves sin costar tiempo (una capa de 1600 × 720 tarda milisegundos).
const SUB: usize = 4;

/// Una capa transparente en RGBA (color sin multiplicar por la opacidad), de arriba abajo.
pub struct Capa {
    pub ancho: usize,
    pub alto: usize,
    pub px: Vec<[u8; 4]>,
}

impl Capa {
    pub fn nueva(ancho: usize, alto: usize) -> Self {
        Capa { ancho, alto, px: vec![[0; 4]; ancho * alto] }
    }

    /// Pinta los trazos, del lienzo ideal a píxeles con `escala`.
    pub fn pintar(&mut self, trazos: &[Trazo], escala: f32) {
        for t in trazos {
            let (partes, color) = match t {
                Trazo::Limpiar(Caja(x0, y0, x1, y1)) => (vec![vec![(*x0, *y0), (*x1, *y0), (*x1, *y1), (*x0, *y1)]], [255; 3]),
                Trazo::Pintar(f) => (contornos(f, escala), f.color),
            };
            let partes: Vec<Vec<Punto>> = partes.into_iter().map(|p| p.into_iter().map(|(x, y)| (x * escala, y * escala)).collect()).collect();
            self.llenar(&partes, color);
        }
    }

    /// Llena la unión de varios polígonos, fila a fila.
    fn llenar(&mut self, partes: &[Vec<Punto>], color: [u8; 3]) {
        let ys = || partes.iter().flatten().map(|p| p.1);
        let desde = ys().fold(f32::MAX, f32::min).floor().max(0.0) as usize;
        let hasta = (ys().fold(f32::MIN, f32::max).ceil().max(0.0) as usize).min(self.alto);
        let mut cubre = vec![0f32; self.ancho];
        for fila in desde..hasta {
            cubre.fill(0.0);
            for s in 0..SUB {
                let y = fila as f32 + (s as f32 + 0.5) / SUB as f32;
                for (a, b) in unir(partes.iter().flat_map(|p| cortes(p, y)).collect()) {
                    let (a, b) = (a.max(0.0), b.min(self.ancho as f32));
                    let mut x = a as usize;
                    while (x as f32) < b && x < self.ancho {
                        cubre[x] += (b.min(x as f32 + 1.0) - a.max(x as f32)) / SUB as f32;
                        x += 1;
                    }
                }
            }
            for (px, c) in self.px[fila * self.ancho..][..self.ancho].iter_mut().zip(&cubre) {
                if *c > 0.0 {
                    *px = encima(*px, color, c.min(1.0));
                }
            }
        }
    }
}

fn encima(debajo: [u8; 4], color: [u8; 3], a: f32) -> [u8; 4] {
    let b = debajo[3] as f32 / 255.0 * (1.0 - a);
    let total = a + b;
    let mut r = [0, 0, 0, (total * 255.0).round() as u8];
    for i in 0..3 {
        r[i] = ((color[i] as f32 * a + debajo[i] as f32 * b) / total).round() as u8;
    }
    r
}

/// Los tramos de una fila que quedan dentro del polígono.
fn cortes(p: &[Punto], y: f32) -> Vec<(f32, f32)> {
    let mut xs: Vec<f32> = (0..p.len())
        .filter_map(|i| {
            let ((x0, y0), (x1, y1)) = (p[i], p[(i + 1) % p.len()]);
            ((y0 <= y) != (y1 <= y)).then(|| x0 + (y - y0) * (x1 - x0) / (y1 - y0))
        })
        .collect();
    xs.sort_by(f32::total_cmp);
    xs.chunks_exact(2).map(|c| (c[0], c[1])).collect()
}

fn unir(mut tramos: Vec<(f32, f32)>) -> Vec<(f32, f32)> {
    tramos.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut r: Vec<(f32, f32)> = Vec::with_capacity(tramos.len());
    for t in tramos {
        match r.last_mut() {
            Some(u) if t.0 <= u.1 => u.1 = u.1.max(t.1),
            _ => r.push(t),
        }
    }
    r
}

fn elipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<Punto> {
    const N: usize = 96;
    (0..N).map(|i| (std::f32::consts::TAU * i as f32 / N as f32).sin_cos()).map(|(s, c)| (cx + rx * c, cy + ry * s)).collect()
}

/// La figura como polígonos macizos; nada queda más fino que un píxel.
fn contornos(f: &Figura, escala: f32) -> Vec<Vec<Punto>> {
    let (puntos, trazo, cerrada) = match &f.forma {
        Forma::Rect(x, y, w, h) => (vec![(*x, *y), (x + w, *y), (x + w, y + h), (*x, y + h)], f.borde, true),
        Forma::Elipse(x, y, w, h) => (elipse(x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0), f.borde, true),
        Forma::Poligono(p) => (p.clone(), f.borde, true),
        Forma::Linea(g, p) => (p.clone(), Some(*g), false),
    };
    let Some(g) = trazo else { return vec![puntos] };
    let r = (g / 2.0).max(0.5 / escala.max(0.01));
    let tramos = if cerrada { puntos.len() } else { puntos.len() - 1 };
    let mut partes: Vec<Vec<Punto>> = puntos.iter().map(|&(x, y)| elipse(x, y, r, r)).collect();
    for i in 0..tramos {
        let ((x0, y0), (x1, y1)) = (puntos[i], puntos[(i + 1) % puntos.len()]);
        let largo = (x1 - x0).hypot(y1 - y0);
        if largo > 0.0 {
            let (nx, ny) = (-(y1 - y0) / largo * r, (x1 - x0) / largo * r);
            partes.push(vec![(x0 + nx, y0 + ny), (x1 + nx, y1 + ny), (x1 - nx, y1 - ny), (x0 - nx, y0 - ny)]);
        }
    }
    partes
}

/// En PNG, comprimida lo justo para no hacer esperar.
pub fn png(ancho: usize, alto: usize, px: &[[u8; 4]]) -> Result<Vec<u8>> {
    let mut d = Vec::new();
    PngEncoder::new_with_quality(&mut d, CompressionType::Fast, FilterType::Sub).write_image(
        px.as_flattened(),
        ancho as u32,
        alto as u32,
        ExtendedColorType::Rgba8,
    )?;
    Ok(d)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_png_conserva_la_transparencia() {
        let d = png(1, 2, &[[1, 2, 3, 4], [0; 4]]).unwrap();
        assert_eq!(image::load_from_memory(&d).unwrap().to_rgba8().into_raw(), [1, 2, 3, 4, 0, 0, 0, 0]);
    }

    fn pinta(forma: Forma, borde: Option<f32>) -> Capa {
        let mut c = Capa::nueva(100, 50);
        c.pintar(&[Trazo::Pintar(Figura { color: [10, 20, 30], forma, borde })], 0.1);
        c
    }

    #[test]
    fn macizo_contorno_y_transparente() {
        let en = |c: &Capa, x: usize, y: usize| c.px[y * c.ancho + x];
        let c = pinta(Forma::Rect(200.0, 100.0, 400.0, 200.0), None);
        assert_eq!((en(&c, 40, 20), en(&c, 10, 20), en(&c, 40, 5)), ([10, 20, 30, 255], [0; 4], [0; 4]));
        let c = pinta(Forma::Rect(200.0, 100.0, 400.0, 200.0), Some(40.0));
        assert_eq!((en(&c, 40, 20)[3], en(&c, 40, 10)[3]), (0, 255), "solo el contorno");
        let c = pinta(Forma::Elipse(0.0, 0.0, 500.0, 500.0), None);
        let lleno = c.px.iter().map(|p| p[3] as f32 / 255.0).sum::<f32>();
        assert!((lleno - std::f32::consts::PI * 625.0).abs() < 12.0, "área del círculo: {lleno}");
        let c = pinta(Forma::Linea(1.0, vec![(0.0, 250.0), (1000.0, 250.0)]), None);
        assert!(en(&c, 50, 25)[3] >= 120, "una línea fina se ve");
        // Fuera del lienzo no se rompe.
        pinta(Forma::Poligono(vec![(-3000.0, -3000.0), (4000.0, -10.0), (50.0, 4000.0)]), Some(60.0));
    }

    #[test]
    fn limpiar_tapa_lo_de_debajo() {
        let mut c = pinta(Forma::Rect(0.0, 0.0, 1000.0, 500.0), None);
        c.pintar(&[Trazo::Limpiar(Caja(0.0, 0.0, 1000.0, 500.0))], 0.1);
        assert!(c.px.iter().all(|p| *p == [255; 4]));
    }
}
