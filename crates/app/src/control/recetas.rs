//! Las recetas aprendidas: lo que ya salió bien una vez con la IA se repite sin ella (también con otros valores:
//! «busca perros en Wikipedia» reutiliza «busca gatos en Wikipedia»). Las reglas están en `nucleo::recetas`; aquí
//! solo se guardan (`datos/recetas.json`) y se hacen con las manos, en este mismo proceso.
//! Así la velocidad no depende del modelo: la segunda vez no hay ninguna vuelta a la IA.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use manos::dominio::{AJUSTES_PLAN, PasoCrudo, validar_plan};
use manos::herramientas::LADO_CAPTURA;
use manos::plan::{self, Fin};
use nucleo::recetas::Recetario;
use nucleo::{AccionLocal, Entrada};
use serde_json::Value;

use super::{Controlador, enviar, hacer_local};

/// Hay una receta haciéndose (para que «para» también la frene).
static HACIENDO: AtomicBool = AtomicBool::new(false);

/// Dónde quedan: junto a la configuración.
pub(super) fn archivo(config: &Path) -> PathBuf {
    config.with_file_name("recetas.json")
}

/// Las recetas guardadas (si el archivo falta o está roto, se empieza de cero).
pub(super) fn cargar(config: &Path) -> Recetario {
    let mut r = std::fs::read_to_string(archivo(config)).ok().and_then(|t| Recetario::de_json(&t).ok()).unwrap_or_default();
    r.quitar_sueltas();
    r
}

/// El plan guardado, como lo mandaría la IA.
fn pasos_crudos(plan: &Value) -> Vec<PasoCrudo> {
    let texto = |p: &Value, k: &str| p.get(k).and_then(Value::as_str).map(str::to_string);
    let entero = |p: &Value, k: &str| p.get(k).and_then(Value::as_i64).map(|n| n as i32);
    plan.get("pasos")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|p| PasoCrudo {
            accion: texto(p, "accion").unwrap_or_default(),
            valor: texto(p, "valor"),
            x: entero(p, "x"),
            y: entero(p, "y"),
            enter: p.get("enter").and_then(Value::as_bool),
            segundos: p.get("segundos").and_then(Value::as_f64),
            // Sin puntos ni teclas sostenidas: una receta nunca arrastra (dependería de la pantalla).
            ..Default::default()
        })
        .collect()
}

/// Tras abrir algo: espera a que lo nuevo esté delante y quieto (lo justo, no segundos fijos). Si lo que se
/// abrió ya estaba delante (su nombre en el título), no hay nada que esperar.
fn esperar_lo_abierto(antes: Option<(isize, String)>, nombre: &str) {
    let nombre = nombre.trim().to_lowercase();
    let limite = Instant::now() + Duration::from_millis(3_000);
    while Instant::now() < limite {
        let ahora = manos::sistema::delante();
        let titulo = ahora.as_ref().map(|(_, t)| t.to_lowercase()).unwrap_or_default();
        let cambio = ahora.is_some() && ahora != antes && !titulo.contains("flexdive");
        let ya_esta = !nombre.is_empty() && titulo.contains(&nombre);
        if cambio || ya_esta {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    let _ = manos::sistema::esperar_quieta(700);
}

/// Hace la receta: el adelanto (abrir el programa, como sin receta) y luego el plan.
/// `None` si la persona frenó (no se avisa nada); `Err("")` si no pudo ni empezar (la orden va a la IA tal cual);
/// `Err(informe)` si falló un paso (la IA sigue desde ahí).
fn hacer(adelanto: Option<AccionLocal>, plan: &Value) -> Option<Result<(), String>> {
    let crudos = pasos_crudos(plan);
    let pasos = match validar_plan(&crudos, &AJUSTES_PLAN) {
        Ok(p) => p,
        Err(e) => return Some(Err(format!("la receta guardada no es válida: {e}"))),
    };
    if let Some(a) = adelanto {
        let antes = manos::sistema::delante();
        let nombre = match &a {
            AccionLocal::Abrir { nombre, .. } | AccionLocal::AbrirPrograma { nombre } => nombre.clone(),
            _ => String::new(),
        };
        match hacer_local(&a) {
            Ok(true) => esperar_lo_abierto(antes, &nombre),
            _ => return Some(Err(String::new())),
        }
    }
    if manos::sistema::frenado() {
        return None;
    }
    let marco = match manos::sistema::marco_principal(LADO_CAPTURA) {
        Ok(m) => m,
        Err(_) => return Some(Err(String::new())),
    };
    let r = plan::hacer(&pasos, marco, false, LADO_CAPTURA);
    match r.fin {
        Fin::Hecho => Some(Ok(())),
        Fin::Fallo(_) => Some(Err(r.texto)),
        Fin::Frenado(_) => None,
    }
}

impl Controlador {
    /// Cuántas tareas repite ya sin IA.
    pub(super) fn cuantas_recetas(&self) -> usize {
        self.sesion.recetas().len()
    }

    /// «Olvidarlas»: borra todas las recetas.
    pub(super) fn borrar_recetas(&mut self) {
        self.sesion.olvidar_recetas();
        self.guardar_recetas();
        manos::sistema::anotar("RECETA", "olvidadas todas");
    }

    pub(super) fn guardar_recetas(&self) {
        let ruta = archivo(&self.rutas.config);
        if let Err(e) = std::fs::write(&ruta, self.sesion.recetas().a_json()) {
            manos::sistema::anotar("RECETA", &format!("no pude guardarlas: {e}"));
        }
    }

    /// Una sesión nueva (cambió el idioma, la voz o el cerebro) con las mismas recetas.
    pub(super) fn renovar_sesion(&mut self) {
        let recetas = self.sesion.recetas().clone();
        self.sesion = super::nueva_sesion(&self.config);
        self.sesion.poner_recetas(recetas);
    }

    /// Hace una receta en su hilo y le cuenta a la sesión cómo salió.
    pub(super) fn hacer_receta(&mut self, id: u64, adelanto: Option<AccionLocal>, plan: Value, patron: String) {
        manos::sistema::anotar("RECETA", &format!("«{patron}»: sin IA"));
        manos::sistema::rearmar();
        HACIENDO.store(true, Ordering::SeqCst);
        thread::spawn(move || {
            let inicio = Instant::now();
            let r = hacer(adelanto, &plan);
            HACIENDO.store(false, Ordering::SeqCst);
            let ms = inicio.elapsed().as_millis();
            match &r {
                Some(Ok(())) => manos::sistema::anotar("RECETA", &format!("hecha en {ms} ms")),
                Some(Err(e)) if e.is_empty() => manos::sistema::anotar("RECETA", "no pudo empezar: va a la IA"),
                Some(Err(_)) => manos::sistema::anotar("RECETA", &format!("falló tras {ms} ms: la IA sigue desde ahí")),
                None => manos::sistema::anotar("RECETA", "frenada"),
            }
            if let Some(resultado) = r {
                enviar(move |c| {
                    let ahora_ms = c.ahora();
                    c.aplicar(Entrada::Receta { id, resultado, ahora_ms })
                });
            }
        });
    }

    /// «Para» (o el botón Detener) mientras se hace una receta: sus pasos se frenan como con Esc dos veces.
    pub(super) fn frenar_receta(&self) {
        if HACIENDO.load(Ordering::SeqCst) {
            manos::sistema::frenar();
        }
    }
}
