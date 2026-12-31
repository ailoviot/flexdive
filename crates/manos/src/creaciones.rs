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
pub const FALLO: &str = "⚠ flexDive: ";

/// Lo que la casa pone en cada página (`creaciones.js`): un color o un radio mal escrito ya no deja el lienzo en negro, lo que
/// falle de verdad se cuenta en el título, y `shader(…)` monta una escena de GPU con solo su `mainImage`.
const CASA: &str = include_str!("creaciones.js");

/// Lo que falló en la página, si el título de su ventana lo cuenta.
pub fn fallo_en(titulo_de_ventana: &str) -> Option<&str> {
    titulo_de_ventana.split_once(FALLO).map(|(_, f)| f)
}

/// La escena se está compilando todavía (`creaciones.js` lo dice al final del título).
pub fn preparando(titulo: &str) -> bool {
    titulo.contains(" ⋯")
}

/// La carpeta de la persona donde queda lo creado.
fn carpeta() -> Result<PathBuf> {
    Ok(std::env::home_dir().context("no encontré tu carpeta de usuario")?.join("flexDive"))
}

/// Guarda la página y dice dónde quedó.
pub fn guardar(titulo: &str, html: &str) -> Result<PathBuf> {
    guardar_en(&carpeta()?, titulo, html)
}

/// Una página ya creada: lo que escribió la IA, sin lo que pone la casa.
#[derive(Debug)]
pub struct Creacion {
    pub ruta: PathBuf,
    pub html: String,
}

/// Un trozo del código y lo que va en su lugar.
pub struct Cambio<'a> {
    pub buscar: &'a str,
    pub poner: &'a str,
}

/// Aquí van las versiones de antes de cada cambio, para poder deshacerlo.
const ANTERIORES: &str = "anteriores";
/// Las que se guardan de cada página.
const MAX_ANTERIORES: usize = 30;

impl Creacion {
    /// La última que se creó o se cambió.
    pub fn ultima() -> Result<Creacion> {
        Creacion::ultima_en(&carpeta()?)
    }

    fn ultima_en(carpeta: &Path) -> Result<Creacion> {
        let ruta = paginas(carpeta)
            .into_iter()
            .max_by_key(|r| fs::metadata(r).and_then(|m| m.modified()).ok())
            .context("todavía no has creado nada: usa crear")?;
        let entera = fs::read_to_string(&ruta).context("no pude leer la página")?;
        // La primera línea es de la casa (`cerrada`).
        let html = entera.split_once('\n').map(|(_, h)| h.to_string()).context("la página está vacía")?;
        Ok(Creacion { ruta, html })
    }

    /// El título de su pestaña.
    pub fn titulo(&self) -> String {
        let dentro = |abre: &str, cierra: &str| {
            let i = self.html.find(abre)? + abre.len();
            Some(self.html[i..i + self.html[i..].find(cierra)?].trim().to_string())
        };
        let nombre = || self.ruta.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        dentro("<title>", "</title>").filter(|t| !t.is_empty()).unwrap_or_else(nombre)
    }

    /// Hace los cambios, todos o ninguno, y guarda la versión de antes.
    pub fn cambiar(&mut self, cambios: &[Cambio]) -> Result<()> {
        if cambios.is_empty() {
            bail!("no hay ningún cambio");
        }
        let mut html = self.html.clone();
        for (i, c) in cambios.iter().enumerate() {
            match html.matches(c.buscar).count() {
                _ if c.buscar.trim().is_empty() => bail!("cambio {}: falta buscar", i + 1),
                0 => bail!("cambio {}: ese trozo no está tal cual en el código. No cambié nada: míralo con ver_creacion", i + 1),
                1 => html = html.replacen(c.buscar, c.poner, 1),
                n => bail!("cambio {}: ese trozo está {n} veces; copia más texto de alrededor para que sea único. No cambié nada", i + 1),
            }
        }
        if html.len() > TOPE {
            bail!("la página es demasiado grande");
        }
        let anteriores = self.anteriores();
        let n = anteriores.last().map_or(1, |(n, _)| n + 1);
        let carpeta = self.carpeta_de_anteriores()?;
        fs::create_dir_all(&carpeta).context("no pude guardar la versión anterior")?;
        fs::copy(&self.ruta, carpeta.join(format!("{}.{n}.html", self.nombre()))).context("no pude guardar la versión anterior")?;
        for (_, vieja) in anteriores.iter().take((anteriores.len() + 1).saturating_sub(MAX_ANTERIORES)) {
            let _ = fs::remove_file(vieja);
        }
        fs::write(&self.ruta, cerrada(&html)).context("no pude guardar la página")?;
        self.html = html;
        Ok(())
    }

    /// Vuelve a como estaba antes del último cambio.
    pub fn deshacer(&self) -> Result<()> {
        let (_, anterior) = self.anteriores().pop().context("no hay ningún cambio que deshacer")?;
        fs::copy(&anterior, &self.ruta).context("no pude volver a la versión anterior")?;
        let _ = fs::remove_file(anterior);
        Ok(())
    }

    fn nombre(&self) -> String {
        self.ruta.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }

    fn carpeta_de_anteriores(&self) -> Result<PathBuf> {
        Ok(self.ruta.parent().context("la página no tiene carpeta")?.join(ANTERIORES))
    }

    /// Las versiones guardadas de esta página, de la más vieja a la más nueva.
    fn anteriores(&self) -> Vec<(u32, PathBuf)> {
        let Ok(carpeta) = self.carpeta_de_anteriores() else { return Vec::new() };
        let principio = format!("{}.", self.nombre());
        let numero = |r: &PathBuf| r.file_stem()?.to_str()?.strip_prefix(&principio)?.parse().ok();
        let mut v: Vec<(u32, PathBuf)> = paginas(&carpeta).into_iter().filter_map(|r| Some((numero(&r)?, r))).collect();
        v.sort();
        v
    }
}

fn paginas(carpeta: &Path) -> Vec<PathBuf> {
    let Ok(lista) = fs::read_dir(carpeta) else { return Vec::new() };
    let nuestra = |r: &PathBuf| r.extension().is_some_and(|e| e == "html") && r.file_name().is_some_and(|n| n.to_string_lossy().starts_with("flexDive"));
    lista.flatten().map(|e| e.path()).filter(nuestra).collect()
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
    fn el_titulo_dice_si_la_escena_se_prepara() {
        assert!(preparando("Mar ⋯ - Perfil 1: Microsoft Edge") && !preparando("Mar - Google Chrome"));
        assert!(include_str!("creaciones.js").contains("' ⋯'"));
    }

    #[test]
    fn cambia_lo_ultimo_y_se_puede_deshacer() {
        let c = std::env::temp_dir().join(format!("flexdive-cambios-{}", std::process::id()));
        assert!(Creacion::ultima_en(&c).unwrap_err().to_string().contains("usa crear"));
        let html = "<title>Mar</title>\n<p>azul</p>\n<p>olas</p>";
        guardar_en(&c, "Mar", html).unwrap();
        let mut m = Creacion::ultima_en(&c).unwrap();
        assert_eq!((m.html.as_str(), m.titulo().as_str()), (html, "Mar"), "sin lo de la casa");
        // Un trozo que no está, o que está dos veces: no se toca nada.
        for malo in ["rojo", "<p>", " "] {
            assert!(m.cambiar(&[Cambio { buscar: "azul", poner: "verde" }, Cambio { buscar: malo, poner: "x" }]).is_err());
        }
        assert!(m.deshacer().is_err());
        assert_eq!(Creacion::ultima_en(&c).unwrap().html, html);
        m.cambiar(&[Cambio { buscar: "azul", poner: "naranja" }]).unwrap();
        m.cambiar(&[Cambio { buscar: "olas", poner: "un barco" }]).unwrap();
        let ya = Creacion::ultima_en(&c).unwrap();
        assert!(ya.html.contains("naranja") && ya.html.contains("un barco"));
        assert!(fs::read_to_string(&ya.ruta).unwrap().contains("Content-Security-Policy"), "sigue encerrada");
        ya.deshacer().unwrap();
        let ya = Creacion::ultima_en(&c).unwrap();
        assert!(ya.html.contains("naranja") && ya.html.contains("olas"), "solo el último");
        ya.deshacer().unwrap();
        assert_eq!(Creacion::ultima_en(&c).unwrap().html, html);
        // No se guardan versiones sin fin.
        let mut m = Creacion::ultima_en(&c).unwrap();
        for i in 0..MAX_ANTERIORES + 5 {
            let (antes, despues) = (m.html.clone(), format!("<p>{i}</p>"));
            m.cambiar(&[Cambio { buscar: &antes, poner: &despues }]).unwrap();
        }
        assert_eq!(m.anteriores().len(), MAX_ANTERIORES);
        fs::remove_dir_all(&c).unwrap();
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
