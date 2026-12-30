//! Lo que flexDive crea desde cero: una animación, un juego, un gráfico. Es una página que se guarda en la carpeta
//! `flexDive` de la persona y se abre en su navegador.
//!
//! La escribe una IA que lee pantallas ajenas, así que va encerrada: no puede cargar nada de internet ni enviar nada.

use std::fs;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

/// Más que esto no lo escribe nadie de una vez.
const TOPE: usize = 1_000_000;

/// Va lo primero: rige para todo lo que venga después, también si la página trae otra regla (solo pueden estrecharla).
const REGLAS: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; \
media-src data: blob:; font-src data:; worker-src blob:; base-uri 'none'; form-action 'none'";

/// Con esto empieza el título de una página que falló: así se sabe desde fuera, en cualquier navegador.
const FALLO: &str = "⚠ flexDive: ";

/// Lo que la casa pone en cada página (`creaciones.js`): un color o un radio mal escrito ya no deja el lienzo en negro, lo que
/// falle de verdad se cuenta en el título, y `shader(…)` monta una escena de GPU con solo su `mainImage`.
const CASA: &str = include_str!("creaciones.js");

/// Lo que falló en la página, si el título de su ventana lo cuenta.
pub fn fallo_en(titulo_de_ventana: &str) -> Option<&str> {
    titulo_de_ventana.split_once(FALLO).map(|(_, f)| f)
}

/// Guarda la página y dice dónde quedó.
pub fn guardar(titulo: &str, html: &str) -> Result<PathBuf> {
    let casa = std::env::home_dir().context("no encontré tu carpeta de usuario")?;
    guardar_en(&casa.join("flexDive"), titulo, html)
}

fn guardar_en(carpeta: &Path, titulo: &str, html: &str) -> Result<PathBuf> {
    if html.trim().is_empty() {
        bail!("la página está vacía");
    }
    // Algún modelo manda solo el esqueleto.
    if html.len() < 300 && !["<script", "<svg", "<p", "<h1", "<table"].iter().any(|e| html.contains(e)) {
        bail!("la página no tiene nada que ver: manda en html la página entera");
    }
    if html.len() > TOPE {
        bail!("la página es demasiado grande");
    }
    fs::create_dir_all(carpeta).context("no pude crear la carpeta flexDive")?;
    let nombre = nombre_de_archivo(titulo);
    // Nunca encima de otra: la anterior puede gustar más.
    for n in 1..1000 {
        let ruta = carpeta.join(if n == 1 { format!("{nombre}.html") } else { format!("{nombre} {n}.html") });
        match fs::OpenOptions::new().write(true).create_new(true).open(&ruta) {
            Ok(mut f) => {
                f.write_all(cerrada(html).as_bytes())?;
                return Ok(ruta);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e).context("no pude guardar la página"),
        }
    }
    bail!("ya hay demasiadas páginas con ese nombre")
}

fn cerrada(html: &str) -> String {
    format!("<!doctype html><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"{REGLAS}\"><script>{}</script>\n{html}", en_una_linea(CASA))
}

/// En una línea, para que los números de línea de un fallo sean los de la página. Los saltos dentro de un texto de JavaScript
/// se conservan escapados: GLSL los necesita tras cada `#`.
fn en_una_linea(js: &str) -> String {
    js.split('`').enumerate().map(|(i, t)| t.lines().collect::<Vec<_>>().join(if i % 2 == 1 { "\\n" } else { " " }) + if i % 2 == 1 { "\\n" } else { "" }).collect::<Vec<_>>().join("`")
}

/// Letras y números del título, en cualquier alfabeto. El prefijo evita los nombres que Windows se reserva (CON, NUL…).
fn nombre_de_archivo(titulo: &str) -> String {
    let limpio: String = titulo.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { ' ' }).take(60).collect();
    let limpio = limpio.split_whitespace().collect::<Vec<_>>().join(" ");
    if limpio.is_empty() { "flexDive".into() } else { format!("flexDive - {limpio}") }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_nombre_no_sale_de_la_carpeta_ni_choca_con_windows() {
        assert_eq!(nombre_de_archivo("Solar system"), "flexDive - Solar system");
        assert_eq!(nombre_de_archivo("../../Inicio\\mal:o?"), "flexDive - Inicio mal o");
        assert_eq!(nombre_de_archivo("CON"), "flexDive - CON");
        assert_eq!(nombre_de_archivo("太陽系"), "flexDive - 太陽系");
        assert_eq!(nombre_de_archivo("  / "), "flexDive");
        assert!(nombre_de_archivo(&"é".repeat(500)).chars().count() < 80);
    }

    #[test]
    fn guarda_sin_pisar_la_anterior_y_cerrada_a_internet() {
        let c = std::env::temp_dir().join(format!("flexdive-creaciones-{}", std::process::id()));
        let a = guardar_en(&c, "Juego", "<html><p>hola</p></html>").unwrap();
        let b = guardar_en(&c, "Juego", "<p>otro").unwrap();
        assert_ne!(a, b);
        let t = fs::read_to_string(&a).unwrap();
        assert!(t.find("Content-Security-Policy").unwrap() < t.find("<html>").unwrap(), "la regla va antes que nada");
        assert!(t.contains("default-src 'none'") && !t.contains("http:") && !t.contains("https:"));
        assert_eq!(t.lines().nth(1), Some("<html><p>hola</p></html>"), "lo de la casa, en una sola línea");
        assert!(CASA.contains(FALLO), "la página avisa con la misma marca que se busca");
        assert_eq!(fallo_en("⚠ flexDive: x is not defined (12) - Edge"), Some("x is not defined (12) - Edge"));
        assert_eq!(fallo_en("Solar system - Edge"), None);
        assert!(guardar_en(&c, "Vacía", "  ").is_err());
        assert!(guardar_en(&c, "Esqueleto", "<html><body style=\"margin:0\"></body></html>").is_err());
        assert!(guardar_en(&c, "Enorme", &"a".repeat(TOPE + 1)).is_err());
        fs::remove_dir_all(&c).unwrap();
    }
}
