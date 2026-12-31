//! La pestaña IA de los ajustes: quién piensa (tu suscripción de Claude, OpenCode o un servicio con tu clave),
//! el modelo y cuánto tarda en responder (botón «Medir», medido de verdad).
//! - La lista trae todos los modelos del servicio con sus datos (si ve la pantalla, su costo, si razona) y
//!   «Automático» arriba: usa el recomendado, el mejor equilibrio entre rapidez, razonamiento y costo
//!   (`nucleo::modelos`). De los gratis mide solo a los mejores, una vez, para elegir con tiempos reales.
//! - Cualquier modelo se elige con un toque (o se busca y se escribe otro); «Automático» vuelve a elegir solo.
//! - La clave va a tu usuario de Windows, una variable por servicio, nunca a la configuración: cambiar de servicio
//!   no borra la del otro.
//! - Todo se aplica al momento (si el cerebro está trabajando, en cuanto termine).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use cerebro::{Cerebro, Pedido};
use nucleo::EventoCerebro;
use nucleo::ajustes::{self, CEREBROS, SERVICIOS};
use nucleo::modelos::{self, Modelo};
use slint::{ComponentHandle, SharedString, TimerMode};

use plataforma::portapapeles;
use super::{Controlador, armar_cerebro, con_control, enviar};
use crate::{ModeloIA, Preferencias};

/// Lo que dice el panel bajo «Medir» (ver `estado-ia` en `preferencias.slint`).
mod estado {
    pub const NADA: i32 = 0;
    pub const PROBANDO: i32 = 1;
    pub const FUNCIONA: i32 = 2;
    pub const CLAVE_MALA: i32 = 3;
    pub const SIN_CONEXION: i32 = 4;
    pub const OTRO_FALLO: i32 = 5;
    pub const GUARDADA: i32 = 6;
    pub const SIN_CLAVE_COPIADA: i32 = 7;
    pub const OCUPADO: i32 = 8;
}

/// Cómo va la lista de modelos (ver `lista-ia` en `preferencias.slint`).
mod lista {
    pub const LISTA: i32 = 0;
    pub const TRAYENDO: i32 = 1;
    pub const FALLO: i32 = 2;
    pub const MIDIENDO: i32 = 3;
}

/// Dónde empiezan la segunda y la tercera fila de servicios del panel (caben sin cortarse en cualquier idioma).
const FILAS_DE_SERVICIOS: [usize; 2] = [4, 8];
/// Cuántos de los mejores se miden solos. Solo los gratis que corren fuera de este PC: medir cuesta dos
/// respuestas cortas (y un modelo local grande ocuparía la memoria un buen rato).
const A_MEDIR: usize = 3;

/// La lista con sus datos del cerebro elegido: para qué origen es (`ajustes::origen`) y los modelos.
static CATALOGO: Mutex<(String, Vec<Modelo>)> = Mutex::new((String::new(), Vec::new()));
/// Orígenes cuya lista se está trayendo (no se pide dos veces a la vez).
static TRAYENDO: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Orígenes cuyos mejores ya se midieron solos en esta sesión (no se repite).
static MEDIDOS_SOLOS: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Modelos que no respondieron al medirlos solos (origen y modelo): no se recomiendan hasta reiniciar.
static FALLARON: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
/// Se están midiendo los mejores.
static MIDIENDO: AtomicBool = AtomicBool::new(false);
/// La medición en curso (cada toque en «Medir» o cambio de modelo la renueva): lo que llegue de una anterior no cuenta.
static MEDICION: AtomicU64 = AtomicU64::new(0);

/// La lista de modelos de un origen (la trae quien la tenga: OpenCode, un servicio o un agente de suscripción).
pub(super) fn poner_catalogo(origen: String, lista: Vec<Modelo>) {
    if let Ok(mut m) = CATALOGO.lock() {
        *m = (origen, lista);
    }
}

/// La clave guardada para la dirección de un servicio (la de tu usuario o, si no, la del proceso).
pub(super) fn clave_api(url: &str) -> Option<String> {
    let variable = ajustes::variable_de_clave(url)?;
    plataforma::secretos::leer(&variable)
}

/// Los modelos de OpenCode («proveedor/modelo»): los gratis y los de las cuentas en que hayas entrado.
fn modelos_opencode(exe: &Path) -> Result<Vec<String>, String> {
    use plataforma::procesos::Consola;
    let salida = std::process::Command::new(exe)
        .arg("models")
        .sin_ventana()
        .output()
        .map_err(|e| e.to_string())?;
    let lista: Vec<String> = String::from_utf8_lossy(&salida.stdout)
        .lines()
        .map(str::trim)
        .filter(|l| l.contains('/') && !l.contains(' '))
        .map(str::to_string)
        .collect();
    if lista.is_empty() { Err("OpenCode no devolvió modelos".into()) } else { Ok(lista) }
}

/// La lista de OpenCode con sus datos (su catálogo) más los de tus cuentas que no estén en él (sin datos).
fn catalogo_opencode(exe: &Path, carpeta: &Path) -> Result<Vec<Modelo>, String> {
    let mut lista = cerebro::acp::catalogo_opencode_modelos(exe, carpeta).unwrap_or_default();
    if let Ok(ids) = modelos_opencode(exe) {
        for id in ids {
            if !lista.iter().any(|m| m.id == id) {
                lista.push(Modelo { nombre: id.clone(), id, ..Default::default() });
            }
        }
    }
    if lista.is_empty() { Err("OpenCode no devolvió modelos".into()) } else { Ok(lista) }
}

/// Cómo se escriben los decimales en cada idioma («1,3 s» o «1.3 s»).
fn coma_decimal(idioma: nucleo::Idioma) -> &'static str {
    use nucleo::Idioma::*;
    match idioma {
        En | Ja | Zh | Hi | Ko => ".",
        _ => ",",
    }
}

/// Por qué no respondió, como lo explica el panel.
fn tipo_de_fallo(motivo: &str) -> i32 {
    let m = motivo.to_lowercase();
    let clave = ["401", "403", "unauthorized", "invalid api key", "invalid_api_key", "incorrect api key", "authentication", "clave"];
    let conexion = ["12029", "12007", "12002", "conect", "connection", "timed out", "timeout", "resolve", "no responde", "sin conexión"];
    if clave.iter().any(|c| m.contains(c)) {
        estado::CLAVE_MALA
    } else if conexion.iter().any(|c| m.contains(c)) {
        estado::SIN_CONEXION
    } else {
        estado::OTRO_FALLO
    }
}

/// El costo de un modelo como lo muestra la lista: 0 no se sabe · 1 gratis · 2 barato · 3 medio · 4 caro ·
/// 5 va en tu suscripción. Por millón de palabras-token de salida: hasta 2 US$ barato, hasta 10 medio.
fn nivel_de_costo(m: &Modelo, tipo: &str, local: bool) -> i32 {
    if tipo == CEREBROS[0] || tipo.is_empty() {
        return 5;
    }
    if local {
        return 1;
    }
    match m.costo_salida {
        Some(s) if s <= 0.0 && m.costo_entrada.unwrap_or(0.0) <= 0.0 => 1,
        Some(s) if s <= 2.0 => 2,
        Some(s) if s <= 10.0 => 3,
        Some(_) => 4,
        None => 0,
    }
}

/// Los tiempos medidos para ese cerebro (los que no respondieron al medirlos cuentan como infinitos).
fn tiempos_de(c: &nucleo::config::Cerebro) -> HashMap<String, f64> {
    let origen = ajustes::origen(c);
    let mut t: HashMap<String, f64> = c.tiempos.get(&origen).map(|t| t.iter().map(|(k, v)| (k.clone(), *v)).collect()).unwrap_or_default();
    if let Ok(f) = FALLARON.lock() {
        for (_, m) in f.iter().filter(|(o, _)| *o == origen) {
            t.insert(m.clone(), f64::INFINITY);
        }
    }
    t
}

/// Le pide una respuesta mínima y mide cuánto tarda; `Err` con el motivo si no respondió.
fn medir(cerebro: &dyn Cerebro) -> Result<f64, String> {
    let (tx, rx) = mpsc::channel::<EventoCerebro>();
    let inicio = Instant::now();
    cerebro
        .pedir(
            Pedido { texto: "Responde solo con la palabra: listo".into(), captura: None },
            Box::new(move |e| {
                let _ = tx.send(e);
            }),
        )
        .map_err(|e| e.to_string())?;
    let limite = Instant::now() + Duration::from_secs(60);
    loop {
        let queda = limite.saturating_duration_since(Instant::now());
        match rx.recv_timeout(queda) {
            Ok(EventoCerebro::Termino { error: false, .. }) => return Ok(inicio.elapsed().as_secs_f64()),
            Ok(EventoCerebro::Termino { respuesta, .. }) | Ok(EventoCerebro::Fallo(respuesta)) => {
                let r = respuesta.trim();
                return Err(if r.is_empty() { "terminó sin responder (¿se cortó o cambió el modelo?)".into() } else { r.to_string() });
            }
            Ok(_) => {}
            Err(_) => {
                cerebro.detener();
                return Err("no responde en 60 s".into());
            }
        }
    }
}

impl Controlador {
    pub(super) fn conectar_ia(&self) {
        let p = self.ajustes_ui.global::<Preferencias>();
        p.on_elegir_cerebro(|i| con_control(move |c| c.elegir_cerebro(i)));
        p.on_elegir_servicio(|i| con_control(move |c| c.elegir_servicio(i)));
        p.on_guardar_clave_ia(|t| {
            let t = t.to_string();
            con_control(move |c| c.guardar_clave_ia(t))
        });
        p.on_pegar_clave_ia(|| con_control(|c| c.pegar_clave_ia()));
        p.on_quitar_clave_ia(|| con_control(|c| c.quitar_clave_ia()));
        p.on_pagina_ia(|| con_control(|c| c.pagina_ia()));
        // La dirección escrita se aplica al dejar de escribir un momento, como los otros textos.
        p.on_cambiar_url_ia(|_| con_control(|c| c.escribiendo_ia()));
        // Buscar filtra la lista al momento; Intro elige lo buscado.
        p.on_buscar_modelo_ia(|_| con_control(|c| c.poner_lista()));
        p.on_cambiar_modelo_ia(|t| {
            let t = t.to_string();
            con_control(move |c| c.aceptar_busqueda_ia(t))
        });
        p.on_elegir_modelo_ia(|m| {
            let m = m.to_string();
            con_control(move |c| c.elegir_modelo_ia(m))
        });
        p.on_elegir_automatico_ia(|| con_control(|c| c.elegir_automatico_ia()));
        p.on_abrir_modelos_ia(|| con_control(|c| c.abrir_modelos_ia()));
        p.on_probar_ia(|| con_control(|c| c.probar_ia()));
        p.on_olvidar_recetas(|| con_control(|c| c.olvidar_recetas()));
    }

    pub(super) fn prefs(&self) -> Preferencias<'_> {
        self.ajustes_ui.global::<Preferencias>()
    }

    /// El nombre del modelo en uso, para mostrarlo: el de su catálogo si ya llegó; si no, su id sin el proveedor.
    pub(super) fn nombre_del_modelo(&self) -> String {
        let id = ajustes::modelo_vigente(&self.config.cerebro);
        if id.trim().is_empty() {
            // Un agente de suscripción que aún no dijo su modelo: su nombre («Gemini»).
            return nucleo::agentes::buscar(&self.config.cerebro.tipo).map(|a| a.nombre.to_string()).unwrap_or_default();
        }
        if let Some(m) = self.catalogo().into_iter().find(|m| m.id == id) {
            return m.nombre;
        }
        id.rsplit('/').next().unwrap_or(&id).to_string()
    }

    /// Llena la pestaña con lo guardado y pide la lista de modelos si hace falta.
    pub(super) fn llenar_ia(&self) {
        let p = self.prefs();
        let c = &self.config.cerebro;
        p.set_cerebro(ajustes::indice_de_cerebro(&c.tipo) as i32);
        let nombres: Vec<SharedString> = SERVICIOS.iter().map(|s| s.nombre.into()).collect();
        let [a, b] = FILAS_DE_SERVICIOS;
        let fila = |v: &[SharedString]| -> slint::ModelRc<SharedString> { std::rc::Rc::new(slint::VecModel::from(v.to_vec())).into() };
        p.set_servicios_1(fila(&nombres[..a]));
        p.set_servicios_2(fila(&nombres[a..b]));
        p.set_servicios_3(fila(&nombres[b..]));
        p.set_servicio(ajustes::indice_de_servicio(&c.api_url) as i32);
        p.set_url_ia(c.api_url.as_str().into());
        p.set_servicio_local(ajustes::es_local(&c.api_url));
        p.set_tiene_clave_ia(clave_api(&c.api_url).is_some());
        p.set_clave_ia("".into());
        p.set_estado_ia(estado::NADA);
        p.set_recetas(self.cuantas_recetas() as i32);
        p.set_buscar_ia("".into());
        p.set_eligiendo_modelo_ia(false);
        if !MIDIENDO.load(Ordering::SeqCst) {
            p.set_lista_ia(lista::LISTA);
        }
        self.poner_lista();
        self.cargar_modelos();
        // Claude no pide lista (es fija): su recomendado se calcula ya.
        enviar(|c| c.actualizar_recomendado());
        self.llenar_suscripcion();
        self.llenar_opencode();
    }

    /// Al arrancar, en «Automático»: trae la lista y recalcula el recomendado (y mide a los mejores nuevos).
    pub(super) fn revisar_modelos_al_arrancar(&self) {
        if ajustes::es_automatico(&self.config.cerebro) {
            self.cargar_modelos();
        }
    }

    /// Los modelos del cerebro elegido con sus datos (vacío mientras no llega su lista).
    fn catalogo(&self) -> Vec<Modelo> {
        let c = &self.config.cerebro;
        let tipo = c.tipo.trim();
        if tipo == CEREBROS[0] || tipo.is_empty() {
            return modelos::claude();
        }
        let origen = ajustes::origen(c);
        CATALOGO.lock().map(|m| if m.0 == origen { m.1.clone() } else { Vec::new() }).unwrap_or_default()
    }

    /// La lista de la pestaña: «Automático» (lo pone el panel), el elegido a mano primero y luego del mejor al peor
    /// para manejar el PC; filtrada por lo buscado.
    pub(super) fn poner_lista(&self) {
        let p = self.prefs();
        let c = &self.config.cerebro;
        let tipo = c.tipo.trim();
        let origen = ajustes::origen(c);
        let local = tipo == "api" && ajustes::es_local(&c.api_url);
        let catalogo = self.catalogo();
        let tiempos = tiempos_de(c);
        let valorados = modelos::ordenar(&catalogo, &tiempos);
        let recomendado = modelos::recomendado(&catalogo, &tiempos);
        let automatico = ajustes::es_automatico(c);
        let en_uso = ajustes::modelo_vigente(c);
        let medidos = c.tiempos.get(&origen);
        let coma = coma_decimal(self.sesion.idioma());
        let escrito = p.get_buscar_ia().trim().to_string();
        let buscado = escrito.to_lowercase();
        let nombre_de = |id: &str| -> String {
            catalogo.iter().find(|m| m.id == id).map(|m| m.nombre.trim()).filter(|n| !n.is_empty()).unwrap_or(id).to_string()
        };
        let fila = |v: &modelos::Valorado| -> ModeloIA {
            let m = &v.modelo;
            let tiempo = medidos.and_then(|t| t.get(&m.id)).filter(|s| s.is_finite()).map(|s| format!("{s:.1} s").replace('.', coma)).unwrap_or_default();
            ModeloIA {
                id: m.id.as_str().into(),
                nombre: nombre_de(&m.id).into(),
                imagenes: match m.imagenes {
                    Some(true) => 1,
                    Some(false) => 2,
                    None => 0,
                },
                costo: nivel_de_costo(m, tipo, local),
                razona: m.razona == Some(true),
                beta: m.beta,
                tiempo: tiempo.into(),
                recomendado: recomendado.as_deref() == Some(m.id.as_str()),
                apto: v.apto,
                en_uso: !automatico && m.id == en_uso,
            }
        };
        // La tarjeta de la pestaña: el modelo en uso con sus datos (si no está en la lista, escrito a mano, solo su nombre).
        let en_uso_fila = valorados.iter().find(|v| v.modelo.id == en_uso).map(&fila).unwrap_or_else(|| ModeloIA {
            id: en_uso.as_str().into(),
            nombre: en_uso.as_str().into(),
            apto: true,
            en_uso: !automatico,
            ..Default::default()
        });
        let (mut sirven, otros): (Vec<ModeloIA>, Vec<ModeloIA>) = valorados
            .iter()
            .filter(|v| buscado.is_empty() || v.modelo.id.to_lowercase().contains(&buscado) || v.modelo.nombre.to_lowercase().contains(&buscado))
            .map(&fila)
            .partition(|f| f.apto || f.en_uso);
        if buscado.is_empty() && !automatico && !en_uso.is_empty() {
            // El elegido a mano va primero (y si no es de la lista, escrito por ti, también).
            match sirven.iter().position(|f| f.en_uso) {
                Some(i) => {
                    let f = sirven.remove(i);
                    sirven.insert(0, f);
                }
                None => sirven.insert(0, en_uso_fila.clone()),
            }
        }
        // Lo buscado que no es ningún modelo de la lista se puede usar tal cual.
        let existe = catalogo.iter().any(|m| m.id.to_lowercase() == buscado || m.nombre.to_lowercase() == buscado);
        p.set_usar_ia(if buscado.is_empty() || existe { SharedString::new() } else { escrito.as_str().into() });
        // El mejor ahora: el calculado o, mientras no hay lista, el guardado (o el que usa «Automático»).
        let mejor = recomendado.or_else(|| c.recomendados.get(&origen).cloned()).or_else(|| automatico.then(|| en_uso.clone())).filter(|m| !m.is_empty());
        p.set_recomendado_ia(mejor.map(|m| nombre_de(&m)).unwrap_or_default().into());
        p.set_automatico_ia(automatico);
        p.set_modelo_ia(en_uso.as_str().into());
        p.set_modelo_en_uso_ia(en_uso_fila);
        p.set_total_ia(catalogo.len() as i32);
        p.set_catalogo_ia(std::rc::Rc::new(slint::VecModel::from(sirven)).into());
        p.set_otros_ia(std::rc::Rc::new(slint::VecModel::from(otros)).into());
    }

    /// Abre el selector de modelos, sin búsqueda (y trae la lista si aún no está).
    fn abrir_modelos_ia(&mut self) {
        let p = self.prefs();
        p.set_buscar_ia("".into());
        p.set_eligiendo_modelo_ia(true);
        self.poner_lista();
        self.cargar_modelos();
    }

    /// Recalcula el recomendado con la lista y los tiempos; en «Automático», si cambia, el cerebro pasa a usarlo.
    fn actualizar_recomendado(&mut self) {
        // En un agente de suscripción, «Automático» es el modelo que él usa por defecto (lo dice al revisarlo).
        if nucleo::agentes::es_acp(&self.config.cerebro.tipo) {
            self.poner_lista();
            return;
        }
        let catalogo = self.catalogo();
        let origen = ajustes::origen(&self.config.cerebro);
        if let Some(r) = modelos::recomendado(&catalogo, &tiempos_de(&self.config.cerebro)) {
            if self.config.cerebro.recomendados.get(&origen) != Some(&r) {
                let antes = ajustes::modelo_vigente(&self.config.cerebro);
                self.config.cerebro.recomendados.insert(origen, r.clone());
                if ajustes::es_automatico(&self.config.cerebro) && antes != r {
                    self.aplicar_cerebro(&format!("modelo: Automático, ahora «{r}» (antes «{antes}»)"));
                } else {
                    manos::sistema::anotar("AJUSTES", &format!("recomendado: «{r}»"));
                    self.guardar_config();
                }
            }
        }
        self.poner_lista();
    }

    /// Pide la lista de modelos del cerebro elegido, con sus datos (en su hilo: OpenCode o un servicio tardan).
    fn cargar_modelos(&self) {
        let c = self.config.cerebro.clone();
        let de = ajustes::origen(&c);
        let tipo = c.tipo.trim().to_string();
        if tipo != "opencode" && tipo != "api" {
            return;
        }
        if CATALOGO.lock().map(|m| m.0 == de && !m.1.is_empty()).unwrap_or(false) {
            self.medir_mejores();
            return;
        }
        let url = ajustes::url_limpia(&c.api_url);
        if tipo == "api" && url.is_empty() {
            return;
        }
        let exe = crate::agentes::opencode(&self.rutas.agentes);
        if tipo == "opencode" && exe.is_none() {
            // Falta su programa: la pestaña ofrece instalarlo y, al terminar, vuelve a pedir la lista.
            return;
        }
        match TRAYENDO.lock() {
            Ok(mut t) if !t.contains(&de) => t.push(de.clone()),
            _ => return,
        }
        self.prefs().set_lista_ia(lista::TRAYENDO);
        let carpeta = self.rutas.cerebro.join("opencode");
        thread::spawn(move || {
            let traida = if let Some(exe) = exe.filter(|_| tipo == "opencode") {
                catalogo_opencode(&exe, &carpeta)
            } else {
                cerebro::api::catalogo(&url, clave_api(&url).as_deref()).map_err(|e| e.to_string())
            };
            if let Ok(mut t) = TRAYENDO.lock() {
                t.retain(|o| *o != de);
            }
            enviar(move |ctl| {
                let vigente = ajustes::origen(&ctl.config.cerebro) == de;
                match traida {
                    Ok(l) => {
                        manos::sistema::anotar("AJUSTES", &format!("{} modelos de {de}", l.len()));
                        if let Ok(mut m) = CATALOGO.lock() {
                            *m = (de, l);
                        }
                        if vigente {
                            ctl.prefs().set_lista_ia(lista::LISTA);
                            ctl.actualizar_recomendado();
                            ctl.medir_mejores();
                        }
                    }
                    Err(e) => {
                        manos::sistema::anotar("AJUSTES", &format!("no pude traer los modelos de {de}: {e}"));
                        if vigente {
                            ctl.prefs().set_lista_ia(lista::FALLO);
                            ctl.poner_lista();
                        }
                    }
                }
            });
        });
    }

    /// En «Automático», mide una vez a los mejores gratis que aún no tienen tiempo (cada uno en su propio cerebro,
    /// aparte del que trabaja) y vuelve a elegir con lo medido.
    fn medir_mejores(&self) {
        let c = &self.config.cerebro;
        let tipo = c.tipo.trim();
        if !ajustes::es_automatico(c) || (tipo != "opencode" && tipo != "api") || ajustes::es_local(&c.api_url) && tipo == "api" {
            return;
        }
        let origen = ajustes::origen(c);
        match MEDIDOS_SOLOS.lock() {
            Ok(mut m) if !m.contains(&origen) => m.push(origen.clone()),
            _ => return,
        }
        let catalogo = self.catalogo();
        let ya = tiempos_de(c);
        let candidatos: Vec<String> = modelos::a_medir(&catalogo, A_MEDIR)
            .into_iter()
            .filter(|id| !ya.contains_key(id))
            .filter(|id| catalogo.iter().find(|m| m.id == *id).is_some_and(|m| nivel_de_costo(m, tipo, false) == 1))
            .collect();
        if candidatos.is_empty() || MIDIENDO.swap(true, Ordering::SeqCst) {
            return;
        }
        manos::sistema::anotar("AJUSTES", &format!("midiendo los mejores de {origen}: {}", candidatos.join(", ")));
        let total = candidatos.len();
        let p = self.prefs();
        p.set_lista_ia(lista::MIDIENDO);
        p.set_detalle_lista_ia(format!("1/{total}").into());
        let config = self.config.clone();
        let mut rutas = self.rutas.clone();
        // Su propia carpeta: no se cruza con la conversación del cerebro que trabaja.
        rutas.cerebro = rutas.cerebro.join("medir");
        thread::spawn(move || {
            for (i, id) in candidatos.into_iter().enumerate() {
                let (o, n) = (origen.clone(), format!("{}/{total}", i + 1));
                enviar(move |ctl| {
                    if ajustes::origen(&ctl.config.cerebro) == o {
                        ctl.prefs().set_detalle_lista_ia(n.into());
                    }
                });
                let mut cfg = config.clone();
                *ajustes::modelo_elegido_mut(&mut cfg.cerebro) = id.clone();
                // La primera respuesta lo despierta; cuenta la segunda.
                let r = armar_cerebro(&cfg, &rutas).and_then(|cerebro| medir(&*cerebro).and_then(|_| medir(&*cerebro)));
                let o = origen.clone();
                enviar(move |ctl| ctl.anotar_tiempo(&o, &id, r, false));
            }
            MIDIENDO.store(false, Ordering::SeqCst);
            enviar(|ctl| {
                if ctl.prefs().get_lista_ia() == lista::MIDIENDO {
                    ctl.prefs().set_lista_ia(lista::LISTA);
                }
                ctl.actualizar_recomendado();
            });
        });
    }

    /// Guarda lo que tardó un modelo (o, si no respondió al medirlo solo, que no se recomiende).
    fn anotar_tiempo(&mut self, origen: &str, id: &str, r: Result<f64, String>, a_mano: bool) {
        match r {
            Ok(s) => {
                manos::sistema::anotar("AJUSTES", &format!("{id} ({origen}) responde en {s:.2} s"));
                self.config.cerebro.tiempos.entry(origen.to_string()).or_default().insert(id.to_string(), (s * 100.0).round() / 100.0);
                if let Ok(mut f) = FALLARON.lock() {
                    f.retain(|(o, m)| !(o == origen && m == id));
                }
                self.guardar_config();
            }
            Err(e) => {
                manos::sistema::anotar("AJUSTES", &format!("{id} ({origen}) no respondió: {e}"));
                // Lo de «Medir» lo explica el panel; medido solo, no se recomienda mientras no responda.
                if !a_mano {
                    if let Ok(mut f) = FALLARON.lock() {
                        f.push((origen.to_string(), id.to_string()));
                    }
                }
            }
        }
        if ajustes::origen(&self.config.cerebro) == origen {
            self.poner_lista();
        }
    }

    /// Guarda la configuración y deja el cerebro con lo nuevo (ya, o al terminar lo que esté haciendo).
    pub(super) fn aplicar_cerebro(&mut self, que: &str) {
        manos::sistema::anotar("AJUSTES", que);
        self.guardar_config();
        self.cambiar_cerebro();
        self.prefs().set_estado_ia(estado::NADA);
        // Si se estaba midiendo el modelo de antes, su resultado ya no es de este.
        MEDICION.fetch_add(1, Ordering::SeqCst);
    }

    fn elegir_cerebro(&mut self, i: i32) {
        // «Tu suscripción» vuelve a la última elegida (Claude, ChatGPT, Gemini…).
        let tipo = if i <= 0 { ajustes::suscripcion(&self.config.cerebro) } else if let Some(t) = CEREBROS.get(i as usize) { *t } else { return };
        if self.config.cerebro.tipo.trim() == tipo {
            return;
        }
        self.config.cerebro.tipo = tipo.to_string();
        self.aplicar_cerebro(&format!("quién piensa: {tipo}"));
        self.llenar_ia();
    }

    fn elegir_servicio(&mut self, i: i32) {
        let Some(s) = SERVICIOS.get(i.max(0) as usize) else { return };
        let otro = s.url.is_empty();
        // «URL»: se queda la dirección escrita si no era de la lista; si no, el campo queda vacío para escribirla.
        let url = if otro {
            if ajustes::indice_de_servicio(&self.config.cerebro.api_url) == SERVICIOS.len() - 1 { self.config.cerebro.api_url.clone() } else { String::new() }
        } else {
            s.url.to_string()
        };
        self.prefs().set_servicio(i);
        if url == self.config.cerebro.api_url {
            return;
        }
        self.config.cerebro.api_url = url;
        // Otro servicio, otros modelos: vuelve a «Automático».
        self.config.cerebro.api_modelo.clear();
        self.aplicar_cerebro(&format!("servicio: {}", s.nombre));
        self.llenar_ia();
    }

    fn escribiendo_ia(&mut self) {
        self.textos.start(TimerMode::SingleShot, Duration::from_millis(800), || con_control(|c| c.aplicar_textos()));
    }

    /// La dirección escrita en «URL» (lo llama `aplicar_textos`): ¿cambió el cerebro?
    pub(super) fn aplicar_textos_ia(&mut self) -> bool {
        let url = ajustes::url_limpia(&self.prefs().get_url_ia());
        let c = &mut self.config.cerebro;
        if c.tipo.trim() != "api" || ajustes::indice_de_servicio(&c.api_url) != SERVICIOS.len() - 1 || url == c.api_url {
            return false;
        }
        c.api_url = url;
        c.api_modelo.clear();
        let p = self.prefs();
        p.set_tiene_clave_ia(clave_api(&self.config.cerebro.api_url).is_some());
        p.set_servicio_local(ajustes::es_local(&self.config.cerebro.api_url));
        manos::sistema::anotar("AJUSTES", &format!("servicio: «{}»", self.config.cerebro.api_url));
        self.poner_lista();
        self.cargar_modelos();
        true
    }

    /// Un modelo de la lista (o escrito): queda elegido a mano.
    fn elegir_modelo_ia(&mut self, id: String) {
        let id = id.trim().to_string();
        if id.is_empty() {
            return;
        }
        self.prefs().set_buscar_ia("".into());
        self.prefs().set_eligiendo_modelo_ia(false);
        if ajustes::modelo_elegido(&self.config.cerebro) != id {
            let antes = ajustes::modelo_vigente(&self.config.cerebro);
            *ajustes::modelo_elegido_mut(&mut self.config.cerebro) = id.clone();
            if antes == id {
                // Era el que usaba «Automático»: el cerebro sigue igual.
                manos::sistema::anotar("AJUSTES", &format!("modelo: «{id}» (elegido a mano)"));
                self.guardar_config();
            } else {
                self.aplicar_cerebro(&format!("modelo: «{id}»"));
            }
        }
        self.poner_lista();
    }

    /// «Automático»: vuelve a elegir solo (el recomendado) y, si hace falta, mide a los mejores.
    fn elegir_automatico_ia(&mut self) {
        self.prefs().set_buscar_ia("".into());
        self.prefs().set_eligiendo_modelo_ia(false);
        if !ajustes::es_automatico(&self.config.cerebro) {
            let antes = ajustes::modelo_vigente(&self.config.cerebro);
            ajustes::modelo_elegido_mut(&mut self.config.cerebro).clear();
            let ahora = ajustes::modelo_vigente(&self.config.cerebro);
            if ahora == antes {
                manos::sistema::anotar("AJUSTES", &format!("modelo: Automático («{ahora}»)"));
                self.guardar_config();
            } else {
                self.aplicar_cerebro(&format!("modelo: Automático («{ahora}»)"));
            }
        }
        self.actualizar_recomendado();
        self.medir_mejores();
    }

    /// Intro en la búsqueda: el modelo con ese nombre, el único que coincide o, si no, lo escrito tal cual.
    fn aceptar_busqueda_ia(&mut self, texto: String) {
        let t = texto.trim();
        if t.is_empty() {
            return;
        }
        let b = t.to_lowercase();
        let catalogo = self.catalogo();
        let exacto = catalogo.iter().find(|m| m.id.to_lowercase() == b || m.nombre.to_lowercase() == b).map(|m| m.id.clone());
        let unico = || {
            let v: Vec<&Modelo> = catalogo.iter().filter(|m| m.id.to_lowercase().contains(&b) || m.nombre.to_lowercase().contains(&b)).collect();
            (v.len() == 1).then(|| v[0].id.clone())
        };
        let elegido = exacto.or_else(unico).unwrap_or_else(|| t.to_string());
        self.elegir_modelo_ia(elegido);
    }

    fn guardar_clave_ia(&mut self, texto: String) {
        let clave = texto.trim();
        let url = self.config.cerebro.api_url.clone();
        let Some(variable) = ajustes::variable_de_clave(&url).filter(|_| !clave.is_empty()) else { return };
        let p = self.prefs();
        if let Err(e) = plataforma::secretos::guardar(&variable, clave) {
            manos::sistema::anotar("AJUSTES", &format!("no pude guardar la clave del cerebro: {e}"));
            p.set_estado_ia(estado::OTRO_FALLO);
            p.set_detalle_ia(e.to_string().into());
            return;
        }
        manos::sistema::anotar("AJUSTES", &format!("clave del cerebro guardada en tu usuario ({variable})"));
        p.set_clave_ia("".into());
        p.set_tiene_clave_ia(true);
        p.set_estado_ia(estado::GUARDADA);
        // Con otra clave pueden verse otros modelos: se pide la lista otra vez.
        if let Ok(mut m) = CATALOGO.lock() {
            m.0.clear();
        }
        self.cambiar_cerebro();
        self.cargar_modelos();
        // Se prueba al momento: así se sabe si funciona.
        self.probar_ia();
    }

    /// «Pegar»: toma la clave copiada (sin atajos de teclado).
    fn pegar_clave_ia(&mut self) {
        let copiada = portapapeles::texto().map(|t| t.trim().to_string()).filter(|t| !t.is_empty() && !t.contains(char::is_whitespace));
        match copiada {
            Some(clave) => self.guardar_clave_ia(clave),
            None => self.prefs().set_estado_ia(estado::SIN_CLAVE_COPIADA),
        }
    }

    fn quitar_clave_ia(&mut self) {
        let Some(variable) = ajustes::variable_de_clave(&self.config.cerebro.api_url) else { return };
        let _ = plataforma::secretos::borrar(&variable);
        manos::sistema::anotar("AJUSTES", &format!("clave del cerebro quitada ({variable})"));
        self.prefs().set_tiene_clave_ia(false);
        self.prefs().set_estado_ia(estado::NADA);
        self.cambiar_cerebro();
    }

    fn pagina_ia(&mut self) {
        let i = ajustes::indice_de_servicio(&self.config.cerebro.api_url);
        if let Some(s) = SERVICIOS.get(i).filter(|s| !s.pagina.is_empty()) {
            manos::sistema::abrir_pagina(s.pagina);
        }
    }

    /// «Medir»: dos respuestas mínimas (la primera despierta al cerebro) y se muestra lo que tardó la segunda; el
    /// tiempo queda en la lista y cuenta para el recomendado.
    fn probar_ia(&mut self) {
        self.aplicar_textos();
        let p = self.prefs();
        if self.sesion.ocupada() {
            p.set_estado_ia(estado::OCUPADO);
            return;
        }
        // Un segundo toque mientras mide no lanza otra medición (las dos se pisarían en el mismo cerebro).
        if p.get_estado_ia() == estado::PROBANDO {
            return;
        }
        let cerebro = match &self.cerebro {
            Ok(c) => c.clone(),
            Err(e) => {
                p.set_estado_ia(tipo_de_fallo(e));
                p.set_detalle_ia(e.as_str().into());
                return;
            }
        };
        p.set_estado_ia(estado::PROBANDO);
        let modelo = ajustes::modelo_vigente(&self.config.cerebro);
        let origen = ajustes::origen(&self.config.cerebro);
        let n = MEDICION.fetch_add(1, Ordering::SeqCst) + 1;
        thread::spawn(move || {
            let r = medir(&*cerebro).and_then(|_| medir(&*cerebro));
            // Que la prueba no quede en la conversación.
            cerebro.olvidar();
            enviar(move |c| {
                if MEDICION.load(Ordering::SeqCst) != n {
                    manos::sistema::anotar("AJUSTES", &format!("prueba del cerebro ({modelo}) descartada: cambiaste de modelo"));
                    return;
                }
                c.anotar_tiempo(&origen, &modelo, r.clone(), true);
                match r {
                    Ok(s) => {
                        c.actualizar_recomendado();
                        let p = c.prefs();
                        p.set_estado_ia(estado::FUNCIONA);
                        p.set_detalle_ia(format!("{s:.1}").replace('.', coma_decimal(c.sesion.idioma())).into());
                    }
                    Err(e) => {
                        let corto: String = e.chars().take(160).collect();
                        let p = c.prefs();
                        p.set_estado_ia(tipo_de_fallo(&e));
                        p.set_detalle_ia(corto.into());
                    }
                }
            });
        });
    }

    fn olvidar_recetas(&mut self) {
        self.borrar_recetas();
        self.prefs().set_recetas(0);
    }
}
