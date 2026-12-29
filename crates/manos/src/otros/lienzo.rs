//! El lienzo donde no hay Paint: la ventana de dibujo de flexDive (`hoja`), que se abre sola.

use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use nucleo::dibujo::{ALTO, ANCHO, Trazo};
use plataforma::procesos::ejecutable;

use crate::hoja;
use crate::sistema;
use crate::tinta::Capa;

/// Del lienzo ideal a píxeles: 1600 × 720, que se ve bien también en una pantalla grande.
const ESCALA: f32 = 1.6;

pub struct Lienzo {
    capa: Capa,
    /// Ya había una abierta: se dibuja encima de lo que tenga.
    encima: bool,
    partes: usize,
}

impl Lienzo {
    /// No espera a que la ventana aparezca: se pinta mientras se abre.
    pub fn abrir() -> Result<Self> {
        seguir()?;
        let encima = hoja::abierta();
        let nueva = || Capa::nueva((ANCHO * ESCALA) as usize, (ALTO * ESCALA) as usize);
        let capa = if encima { hoja::leer().unwrap_or_else(nueva) } else { nueva() };
        if !encima {
            hoja::guardar(&capa)?;
            abrir_ventana()?;
        }
        Ok(Lienzo { capa, encima, partes: 0 })
    }

    /// Pinta una parte de la escena sobre lo que haya.
    pub fn poner(&mut self, trazos: &[Trazo]) -> Result<()> {
        seguir()?;
        self.capa.pintar(trazos, self.capa.ancho as f32 / ANCHO);
        self.partes += 1;
        hoja::guardar(&self.capa)
    }

    /// Comprueba que la persona lo está viendo.
    pub fn terminar(self) -> Result<()> {
        sistema::anotar("DIBUJO", &format!("{}×{} en {} partes", self.capa.ancho, self.capa.alto, self.partes));
        let limite = Instant::now() + Duration::from_secs(10);
        while !hoja::abierta() {
            seguir()?;
            if Instant::now() > limite {
                bail!("la ventana de dibujo no se abrió");
            }
            thread::sleep(Duration::from_millis(20));
        }
        // La nueva sale delante sola; la que ya estaba puede haber quedado detrás.
        if self.encima
            && let Some(v) = sistema::ventanas().into_iter().find(|v| sistema::es_la_hoja(v.id))
            && !v.activa
        {
            sistema::enfocar(v.id)?;
        }
        Ok(())
    }
}

fn seguir() -> Result<()> {
    if sistema::frenado() {
        bail!("me frenaste");
    }
    Ok(())
}

fn abrir_ventana() -> Result<()> {
    let aqui = std::env::current_exe().context("no sé dónde estoy instalado")?;
    let mut hija = Command::new(aqui.with_file_name(ejecutable("flexdive")))
        .arg(hoja::ARGUMENTO)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("no pude abrir la ventana de dibujo")?;
    // Al cerrarla, el sistema espera que alguien la despida.
    thread::spawn(move || hija.wait());
    Ok(())
}
