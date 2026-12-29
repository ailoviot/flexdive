//! Cumple los gestos de pantalla de `nucleo::gestos` en la ventana de delante, sin la IA.
//! `Ok(false)` = no se pudo o es dudoso: la orden sigue al cerebro, que sí mira la pantalla.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use manos::dominio::Tecla;
use manos::sistema::{self, Boton, Coincidencia};
use manos::{dominio, medios};
use nucleo::gestos::{self, Gesto};

/// «Más» y «otra vez» repiten el último desplazamiento solo durante este rato.
const REPITE: Duration = Duration::from_secs(15);
/// Controles que se leen como mucho de una ventana (una página de YouTube tiene unos cientos).
const MAX_CONTROLES: usize = 1_500;
/// El marco en el que se leen los controles: tan grande que las posiciones salen casi al píxel.
const LADO: u32 = 4_096;

/// Un navegador publica los controles de la página un momento después de que alguien los pide por primera vez (antes solo
/// da los suyos): se vuelve a mirar hasta este rato antes de decir que no está.
const APARECE: Duration = Duration::from_millis(1_200);
const ENTRE_LECTURAS: Duration = Duration::from_millis(150);

static ULTIMO: Mutex<Option<(Instant, i32)>> = Mutex::new(None);

pub fn hacer(gesto: &Gesto) -> anyhow::Result<bool> {
    let hecho = match gesto {
        Gesto::Desplazar { pasos, vago } => {
            // Con algo sonando, «baja un poco» puede ser el volumen: que lo decida el cerebro.
            if *vago && super::algo_suena() {
                return Ok(false);
            }
            desplazar(*pasos)?
        }
        Gesto::Repetir => {
            let ultimo = ULTIMO.lock().ok().and_then(|u| *u).filter(|(cuando, _)| cuando.elapsed() <= REPITE);
            match ultimo {
                Some((_, pasos)) => desplazar(pasos)?,
                None => false,
            }
        }
        Gesto::Saltar { segundos } => medios::saltar(*segundos)?,
        Gesto::Pulsar { nombre } => pulsar(|etiquetas| gestos::elegir(etiquetas, nombre))?,
        Gesto::SaltarAnuncio => pulsar(|etiquetas| etiquetas.iter().position(|e| gestos::es_boton_de_anuncio(e)))?,
        Gesto::AlFinal => en_navegador(&[Tecla::Ctrl, Tecla::Fin])?,
        Gesto::AlPrincipio => en_navegador(&[Tecla::Ctrl, Tecla::Inicio])?,
        Gesto::PestanaSiguiente => en_navegador(&[Tecla::Ctrl, Tecla::Tab])?,
        Gesto::PestanaAnterior => en_navegador(&[Tecla::Ctrl, Tecla::Mayus, Tecla::Tab])?,
        Gesto::PestanaNueva => en_navegador(&[Tecla::Ctrl, Tecla::Caracter('t')])?,
        Gesto::CerrarPestana => en_navegador(&[Tecla::Ctrl, Tecla::Caracter('w')])?,
        Gesto::Atras => en_navegador(&[Tecla::Alt, Tecla::Izquierda])?,
        Gesto::Recargar => en_navegador(&[Tecla::F(5)])?,
        Gesto::Acercar => en_navegador(&[Tecla::Ctrl, Tecla::Caracter('+')])?,
        Gesto::Alejar => en_navegador(&[Tecla::Ctrl, Tecla::Caracter('-')])?,
    };
    sistema::anotar("GESTO", &format!("{} {}", nombre_de(gesto), if hecho { "✓" } else { "→ lo mira la IA" }));
    Ok(hecho)
}

/// Para el registro: sin lo que se nombró, que puede ser privado.
fn nombre_de(g: &Gesto) -> String {
    match g {
        Gesto::Pulsar { .. } => "Pulsar".into(),
        otro => format!("{otro:?}"),
    }
}

/// Lo que se tiene delante; si es la propia cápsula, la ventana que está justo debajo.
fn destino() -> Option<Coincidencia> {
    sistema::ventana_de_delante().or_else(|| {
        let debajo = sistema::ventanas().into_iter().find(|v| !v.minimizada)?;
        sistema::enfocar(debajo.id).ok()?;
        sistema::ventana_de_delante()
    })
}

fn desplazar(pasos: i32) -> anyhow::Result<bool> {
    let Some(d) = destino() else { return Ok(false) };
    // Donde ya está el ratón, si está sobre la ventana (así baja la columna que se mira); si no, en su centro.
    let Some((x, y)) = sistema::punto_en(d.ventana.id) else { return Ok(false) };
    sistema::desplazar(x, y, pasos)?;
    if let Ok(mut u) = ULTIMO.lock() {
        *u = Some((Instant::now(), pasos));
    }
    Ok(true)
}

/// Un atajo que solo significa eso en un navegador. En otro programa sería otra cosa: que lo mire el cerebro.
fn en_navegador(teclas: &[Tecla]) -> anyhow::Result<bool> {
    // `pestana` dice que la ventana de delante es un navegador.
    if !destino().is_some_and(|d| d.pestana) {
        return Ok(false);
    }
    sistema::pulsar(teclas, 1)?;
    Ok(true)
}

/// Clic en el control que `cual` elige entre los que se pueden pulsar en la ventana de delante.
fn pulsar(cual: impl Fn(&[&str]) -> Option<usize>) -> anyhow::Result<bool> {
    let Some(antes) = destino() else { return Ok(false) };
    let marco = sistema::marco_principal(LADO)?;
    let limite = Instant::now() + APARECE;
    let elegido = loop {
        let mut pulsables = sistema::sondear_interfaz(&marco, None, MAX_CONTROLES)?.elementos;
        pulsables.retain(|e| dominio::es_pulsable(&e.tipo) && !e.nombre.is_empty());
        let nombres: Vec<&str> = pulsables.iter().map(|e| e.nombre.as_str()).collect();
        if let Some(i) = cual(&nombres) {
            break pulsables.swap_remove(i);
        }
        if Instant::now() >= limite {
            return Ok(false);
        }
        std::thread::sleep(ENTRE_LECTURAS);
    };
    // Lo dicho no era delicado, pero el botón puede serlo («Ana» → «Eliminar a Ana»).
    if gestos::es_delicado(&elegido.nombre) {
        return Ok(false);
    }
    // Mientras se leía pudo ponerse otra ventana delante: ahí no se hace clic.
    if !sistema::ventana_de_delante().is_some_and(|d| d.ventana.id == antes.ventana.id) {
        return Ok(false);
    }
    let (x, y) = marco.a_pantalla(elegido.centro.0, elegido.centro.1);
    sistema::clic(x, y, Boton::Izquierdo, false)?;
    Ok(true)
}
