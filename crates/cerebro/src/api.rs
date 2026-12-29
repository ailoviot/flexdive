//! Adaptador: cualquier modelo con una API compatible con OpenAI (Chat Completions con streaming): OpenAI,
//! OpenRouter, Groq, Gemini, DeepSeek, Mistral, xAI, DeepInfra, Ollama, LM Studio, llama.cpp, la consola de
//! OpenCode, Anthropic…
//!
//! flexDive lleva aquí su propio ciclo de herramientas: la conversación vive en memoria, las manos se hablan por
//! MCP (`mcp_cliente`) y la respuesta llega en streaming. Para el núcleo es igual que Claude Code: los mismos
//! eventos, en el mismo orden, con los mismos nombres (`mcp__manos__…`).
//!
//! Lo que lo hace rápido sin depender del modelo:
//! - Pasos al vuelo: mientras el modelo escribe un plan (`hacer_pasos`), cada paso se hace en cuanto está completo,
//!   sin esperar al resto; al final se arma el mismo informe que darían las manos para el plan entero.
//! - Respuesta al terminar: si el plan sale entero y trae `al_terminar`, el turno se cierra ahí, sin otra vuelta
//!   al modelo (la sesión ya dijo esa respuesta).
//! - Conexión guardada (keep-alive) y calentada al prepararse: cada vuelta se ahorra el saludo TCP y TLS.
//! - Solo las capturas más recientes viajan en cada vuelta (menos que subir y que leer).
//! - Si el modelo no admite imágenes, se repite la vuelta sin ellas y se recuerda mientras viva el adaptador.

pub mod catalogo;
pub mod flujo;
pub mod mensajes;
pub mod pasos;
#[cfg(test)]
mod pruebas;

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use nucleo::EventoCerebro;
use serde_json::{Value, json};

pub use self::catalogo::catalogo_de_lista;
use self::flujo::{Acumulado, Llamada, Novedad, Sse, quitar_pensamiento};
use self::mensajes::{PREFIJO, nombre_corto};
use self::pasos::{Fin, SalidaPaso};
use crate::http::{self, Cliente, Corte, ErrorHttp};
use crate::mcp_cliente::{ClienteMcp, Imagen, ManosMcp, Respuesta};
use crate::{AlEvento, Cerebro, Pedido};

pub struct Ajustes {
    /// Dirección base de la API: «https://api.openai.com/v1», «https://openrouter.ai/api/v1»,
    /// «http://127.0.0.1:11434/v1» (Ollama), «http://127.0.0.1:1234/v1» (LM Studio)…
    pub url: String,
    /// La clave (sin clave para servidores locales).
    pub clave: Option<String>,
    pub modelo: String,
    /// `reasoning_effort` («low», «medium», «high»…); vacío o `None`: lo que decida el proveedor.
    pub esfuerzo: Option<String>,
    pub instrucciones: String,
    pub manos: PathBuf,
    /// Archivo donde las manos anotan cada acción.
    pub registro: PathBuf,
    /// Carpeta de trabajo de las manos.
    pub carpeta: PathBuf,
    /// Hacer cada paso de `hacer_pasos` en cuanto el modelo lo termina de escribir (por defecto, sí).
    pub pasos_al_vuelo: bool,
    /// Si un plan sale entero y trae `al_terminar`, cerrar el turno sin otra vuelta al modelo (por defecto, sí).
    pub cerrar_con_al_terminar: bool,
}

impl Default for Ajustes {
    fn default() -> Self {
        Ajustes {
            url: String::new(),
            clave: None,
            modelo: String::new(),
            esfuerzo: None,
            instrucciones: String::new(),
            manos: PathBuf::new(),
            registro: PathBuf::new(),
            carpeta: PathBuf::new(),
            pasos_al_vuelo: true,
            cerrar_con_al_terminar: true,
        }
    }
}

/// Vueltas al modelo por orden, como mucho (cada una = una respuesta suya).
const MAX_VUELTAS: u32 = 40;
/// Cuánto espera un freno a que el turno se cierre ordenadamente.
const ESPERA_FRENO: Duration = Duration::from_millis(3_000);
/// Cada cuánto se vuelve a calentar la conexión, como mucho.
const RECALENTAR: Duration = Duration::from_secs(20);

/// Los modelos que ofrece el servidor (`GET /models`), ordenados, para la lista de la interfaz.
pub fn modelos(url: &str, clave: Option<&str>) -> Result<Vec<String>> {
    Ok(nombres_de_modelos(&lista_de_modelos(url, clave)?))
}

/// Los modelos del servidor con lo que diga de cada uno (herramientas, imágenes, precio…), para ordenarlos con
/// `nucleo::modelos` y elegir el de por defecto.
pub fn catalogo(url: &str, clave: Option<&str>) -> Result<Vec<nucleo::modelos::Modelo>> {
    Ok(catalogo_de_lista(&lista_de_modelos(url, clave)?))
}

/// `GET /models` tal cual llega.
fn lista_de_modelos(url: &str, clave: Option<&str>) -> Result<Value> {
    let c = Cliente::nuevo(url)?;
    let cuerpo = c.get(&c.direccion().recurso("models"), &cabeceras(clave, c.direccion(), false), &Corte::default(), 15_000)?;
    serde_json::from_slice(&cuerpo).map_err(|e| anyhow!("la lista de modelos no es JSON: {e}"))
}

/// Los nombres de una lista de modelos (`{"data":[{"id":…}]}` de OpenAI, `{"models":[{"name":…}]}`, o una lista).
pub fn nombres_de_modelos(v: &Value) -> Vec<String> {
    let lista = v.get("data").or_else(|| v.get("models")).unwrap_or(v);
    let mut nombres: Vec<String> = lista
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            m.as_str()
                .or_else(|| m.get("id").and_then(Value::as_str))
                .or_else(|| m.get("name").and_then(Value::as_str))
                .or_else(|| m.get("model").and_then(Value::as_str))
                .map(|s| s.trim().to_string())
        })
        .filter(|s| !s.is_empty())
        .collect();
    nombres.sort_by_key(|n| n.to_lowercase());
    nombres.dedup();
    nombres
}

/// Encabezados del pedido: tipo, SSE y la clave (Azure la quiere en `api-key`; los demás, `Bearer`).
fn cabeceras(clave: Option<&str>, d: &http::Direccion, sse: bool) -> String {
    let mut c = String::from("Content-Type: application/json\r\n");
    if sse {
        c.push_str("Accept: text/event-stream\r\n");
    }
    let clave: String = clave.unwrap_or("").chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string();
    // La clave nunca viaja sin cifrar por internet: por http solo a este PC o a tu red.
    if !clave.is_empty() && (d.segura || d.es_de_casa()) {
        if d.servidor.to_ascii_lowercase().ends_with(".azure.com") {
            c.push_str(&format!("api-key: {clave}\r\n"));
        } else {
            c.push_str(&format!("Authorization: Bearer {clave}\r\n"));
        }
    }
    c
}

/// Un identificador nuevo (conversaciones y llamadas sin id). `largo` en dígitos hexadecimales.
fn nuevo_id(prefijo: &str) -> String {
    static CUENTA: AtomicU64 = AtomicU64::new(0);
    let n = CUENTA.fetch_add(1, Ordering::SeqCst);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0) as u64;
    format!("{prefijo}{:07x}", (t ^ (n << 40) ^ n) & 0x0fff_ffff)
}

/// La conversación en memoria (sin el mensaje de sistema, que se arma en cada pedido).
struct Conversacion {
    id: String,
    mensajes: Vec<Value>,
    /// La última orden se frenó: la siguiente lo dice al empezar.
    interrumpido: bool,
    /// Sube con cada orden y con cada olvido: un turno viejo que siga vivo ya no escribe aquí.
    generacion: u64,
}

impl Conversacion {
    fn nueva(generacion: u64) -> Conversacion {
        Conversacion { id: nuevo_id("api-"), mensajes: Vec::new(), interrumpido: false, generacion }
    }
}

#[derive(Default)]
struct EstadoTurno {
    ocupado: bool,
    /// Lo que dijiste mientras trabajaba, para la próxima vuelta.
    cola: Vec<String>,
}

/// Lo que comparten la app y el hilo de un turno.
#[derive(Default)]
struct Control {
    cortado: AtomicBool,
    http: Corte,
    estado: Mutex<EstadoTurno>,
}

impl Control {
    fn cortado(&self) -> bool {
        self.cortado.load(Ordering::SeqCst)
    }

    fn ocupado(&self) -> bool {
        self.estado.lock().map(|e| e.ocupado).unwrap_or(false)
    }

    /// Lo pendiente de la cola; si no hay nada y `cerrar`, queda libre en el mismo paso (sin carrera con `agregar`).
    fn tomar_cola(&self, cerrar: bool) -> Vec<String> {
        let Ok(mut e) = self.estado.lock() else { return vec![] };
        let cola = std::mem::take(&mut e.cola);
        if cola.is_empty() && cerrar {
            e.ocupado = false;
        }
        cola
    }

    fn liberar(&self) {
        if let Ok(mut e) = self.estado.lock() {
            e.ocupado = false;
            e.cola.clear();
        }
    }
}

struct Turno {
    hilo: JoinHandle<()>,
    control: Arc<Control>,
}

/// Lo que necesita el hilo de un turno.
#[derive(Clone)]
struct Contexto {
    ajustes: Arc<Ajustes>,
    http: Arc<Cliente>,
    manos: Option<Arc<dyn ManosMcp>>,
    herramientas: Arc<Vec<Value>>,
    sistema: Arc<String>,
    conversacion: Arc<Mutex<Conversacion>>,
    sin_imagenes: Arc<AtomicBool>,
}

type Fabrica = Box<dyn Fn(&Ajustes) -> Result<Arc<dyn ManosMcp>> + Send + Sync>;

/// Las manos listas, con sus herramientas convertidas y las instrucciones completas.
#[derive(Clone)]
struct Preparado {
    manos: Option<Arc<dyn ManosMcp>>,
    herramientas: Arc<Vec<Value>>,
    sistema: Arc<String>,
}

pub struct Api {
    ajustes: Arc<Ajustes>,
    fabrica: Fabrica,
    preparado: Mutex<Option<Preparado>>,
    http: Mutex<Option<Arc<Cliente>>>,
    calentado: Mutex<Option<Instant>>,
    conversacion: Arc<Mutex<Conversacion>>,
    /// El modelo no admite imágenes (se supo por un error suyo): se recuerda mientras viva el adaptador.
    sin_imagenes: Arc<AtomicBool>,
    turno: Mutex<Option<Turno>>,
}

impl Api {
    pub fn nueva(ajustes: Ajustes) -> Api {
        Api::con_manos(
            ajustes,
            Box::new(|a: &Ajustes| {
                let c = ClienteMcp::arrancar(&a.manos, &a.registro, Some(&a.carpeta))?;
                Ok(Arc::new(c) as Arc<dyn ManosMcp>)
            }),
        )
    }

    /// Con otras manos (pruebas).
    fn con_manos(ajustes: Ajustes, fabrica: Fabrica) -> Api {
        Api {
            ajustes: Arc::new(ajustes),
            fabrica,
            preparado: Mutex::new(None),
            http: Mutex::new(None),
            calentado: Mutex::new(None),
            conversacion: Arc::new(Mutex::new(Conversacion::nueva(0))),
            sin_imagenes: Arc::new(AtomicBool::new(false)),
            turno: Mutex::new(None),
        }
    }

    /// ¿El modelo resultó no admitir imágenes?
    pub fn sin_imagenes(&self) -> bool {
        self.sin_imagenes.load(Ordering::SeqCst)
    }

    /// Las manos vivas (arrancándolas si hace falta) con su lista de herramientas.
    fn manos(&self) -> Preparado {
        let Ok(mut p) = self.preparado.lock() else {
            return Preparado { manos: None, herramientas: Arc::default(), sistema: Arc::new(self.ajustes.instrucciones.clone()) };
        };
        if let Some(listo) = p.as_ref().filter(|x| x.manos.as_ref().is_some_and(|m| m.viva())) {
            return listo.clone();
        }
        if let Some(viejo) = p.take().and_then(|x| x.manos) {
            viejo.cerrar();
        }
        let arrancadas = (self.fabrica)(&self.ajustes).and_then(|m| m.herramientas().map(|h| (m, h)));
        let listo = match arrancadas {
            Ok((m, lista)) => {
                let mut sistema = self.ajustes.instrucciones.clone();
                let de_las_manos = m.instrucciones();
                if !de_las_manos.trim().is_empty() {
                    sistema.push_str(&format!("\n\n# Instrucciones de las manos ({PREFIJO}*)\n{}", de_las_manos.trim()));
                }
                Preparado { manos: Some(m), herramientas: Arc::new(mensajes::herramientas_api(&lista)), sistema: Arc::new(sistema) }
            }
            Err(_) => Preparado { manos: None, herramientas: Arc::default(), sistema: Arc::new(self.ajustes.instrucciones.clone()) },
        };
        if listo.manos.is_some() {
            *p = Some(listo.clone());
        }
        listo
    }

    fn cliente(&self) -> Result<Arc<Cliente>> {
        let mut h = self.http.lock().map_err(|_| anyhow!("cerebro ocupado"))?;
        if let Some(c) = h.as_ref() {
            return Ok(c.clone());
        }
        let c = Arc::new(Cliente::nuevo(&self.ajustes.url)?);
        *h = Some(c.clone());
        Ok(c)
    }

    /// Abre la conexión con el servidor de antemano (un HEAD que no gasta nada), en segundo plano: así la primera
    /// vuelta de la orden encuentra el saludo TCP y TLS ya hecho.
    fn calentar(&self) {
        let Ok(c) = self.cliente() else { return };
        if let Ok(mut t) = self.calentado.lock() {
            if t.is_some_and(|t| t.elapsed() < RECALENTAR) {
                return;
            }
            *t = Some(Instant::now());
        }
        let cab = cabeceras(self.ajustes.clave.as_deref(), c.direccion(), false);
        thread::spawn(move || {
            let ruta = c.direccion().recurso("models");
            let _ = c.cabeza(&ruta, &cab, &Corte::default(), 5_000);
        });
    }

    fn ocupado(&self) -> bool {
        self.turno.lock().ok().and_then(|t| t.as_ref().map(|t| t.control.ocupado())).unwrap_or(false)
    }
}

impl Cerebro for Api {
    fn preparar(&self) {
        let _ = self.manos();
        if !self.ocupado() {
            self.calentar();
        }
    }

    fn pedir(&self, pedido: Pedido, al_evento: AlEvento) -> Result<()> {
        // Si aún trabaja en otra cosa, se frena primero (y su turno se cierra ordenadamente).
        self.detener();
        let http = self.cliente()?;
        let p = self.manos();
        let control = Arc::new(Control::default());
        if let Ok(mut e) = control.estado.lock() {
            e.ocupado = true;
        }
        let generacion = {
            let mut c = self.conversacion.lock().map_err(|_| anyhow!("conversación bloqueada"))?;
            c.generacion += 1;
            c.generacion
        };
        let ctx = Contexto {
            ajustes: self.ajustes.clone(),
            http,
            manos: p.manos,
            herramientas: p.herramientas,
            sistema: p.sistema,
            conversacion: self.conversacion.clone(),
            sin_imagenes: self.sin_imagenes.clone(),
        };
        let c2 = control.clone();
        let oyente: Arc<AlEvento> = Arc::new(al_evento);
        let hilo = thread::Builder::new()
            .name("cerebro-api".into())
            .spawn(move || correr_turno(ctx, c2, pedido, oyente, generacion))
            .map_err(|e| anyhow!("no pude arrancar el turno: {e}"))?;
        if let Ok(mut t) = self.turno.lock() {
            *t = Some(Turno { hilo, control });
        }
        Ok(())
    }

    fn agregar(&self, texto: String) -> Result<()> {
        let t = self.turno.lock().map_err(|_| anyhow!("cerebro ocupado"))?;
        let turno = t.as_ref().ok_or_else(|| anyhow!("el cerebro no está trabajando"))?;
        let mut e = turno.control.estado.lock().map_err(|_| anyhow!("cerebro ocupado"))?;
        // Si ya cerró su turno, esto sería una orden suelta sin quien la escuche: que vaya como orden nueva.
        if !e.ocupado || turno.control.cortado() {
            anyhow::bail!("el cerebro ya terminó");
        }
        e.cola.push(texto);
        Ok(())
    }

    fn detener(&self) {
        let turno = self.turno.lock().ok().and_then(|mut t| t.take());
        let Some(t) = turno else { return };
        if !t.hilo.is_finished() {
            t.control.cortado.store(true, Ordering::SeqCst);
            t.control.http.cortar();
            let limite = Instant::now() + ESPERA_FRENO;
            while !t.hilo.is_finished() && Instant::now() < limite {
                thread::sleep(Duration::from_millis(5));
            }
        }
        if t.hilo.is_finished() {
            let _ = t.hilo.join();
        } else if let Ok(mut c) = self.conversacion.lock() {
            // No cerró a tiempo: lo que haga después ya no entra en la conversación.
            c.generacion += 1;
            c.interrumpido = true;
        }
    }

    fn olvidar(&self) {
        if self.ocupado() {
            return;
        }
        if let Ok(mut c) = self.conversacion.lock() {
            let g = c.generacion + 1;
            *c = Conversacion::nueva(g);
        }
    }

    fn descansar(&self) {
        if self.ocupado() {
            return;
        }
        self.detener();
        self.olvidar();
        if let Some(p) = self.preparado.lock().ok().and_then(|mut p| p.take()) {
            if let Some(m) = p.manos {
                m.cerrar();
            }
        }
        if let Ok(mut h) = self.http.lock() {
            *h = None;
        }
        if let Ok(mut t) = self.calentado.lock() {
            *t = None;
        }
    }
}

impl Drop for Api {
    fn drop(&mut self) {
        self.detener();
        if let Some(p) = self.preparado.lock().ok().and_then(|mut p| p.take()) {
            if let Some(m) = p.manos {
                m.cerrar();
            }
        }
    }
}

// ───────────── el turno ─────────────

/// Una orden de principio a fin: vueltas al modelo hasta que conteste sin pedir herramientas.
fn correr_turno(ctx: Contexto, control: Arc<Control>, pedido: Pedido, oyente: Arc<AlEvento>, generacion: u64) {
    let inicio = Instant::now();
    let avisar = |e: EventoCerebro| (oyente)(e);
    let sesion = {
        let Ok(mut c) = ctx.conversacion.lock() else { return };
        if c.generacion != generacion {
            return;
        }
        mensajes::quitar_razonamiento(&mut c.mensajes);
        let imagenes = !ctx.sin_imagenes.load(Ordering::SeqCst);
        let partes = mensajes::partes_de_orden(&pedido.texto, pedido.captura.as_ref(), imagenes, c.interrumpido);
        c.interrumpido = false;
        mensajes::agregar_usuario(&mut c.mensajes, partes);
        mensajes::podar_imagenes(&mut c.mensajes, mensajes::MAX_IMAGENES);
        c.id.clone()
    };
    avisar(EventoCerebro::Listo { sesion, modelo: ctx.ajustes.modelo.clone(), manos: ctx.manos.is_some() });
    let terminar = |respuesta: String, error: bool, vueltas: u32| {
        control.liberar();
        avisar(EventoCerebro::Termino { respuesta, error, segundos: inicio.elapsed().as_secs_f64(), turnos: vueltas });
    };
    let mut vueltas = 0u32;
    loop {
        if vueltas >= MAX_VUELTAS {
            terminar(format!("Paré tras {MAX_VUELTAS} vueltas sin terminar."), true, vueltas);
            return;
        }
        vueltas += 1;
        let cuerpo = {
            let Ok(c) = ctx.conversacion.lock() else { return };
            if c.generacion != generacion {
                return;
            }
            let cuerpo = mensajes::cuerpo(
                &ctx.ajustes.modelo,
                &ctx.sistema,
                &c.mensajes,
                &ctx.herramientas,
                ctx.ajustes.esfuerzo.as_deref(),
            );
            serde_json::to_vec(&cuerpo).unwrap_or_default()
        };
        let v = una_vuelta(&ctx, &cuerpo, &control, &oyente);

        // El modelo no admite imágenes: la misma vuelta otra vez, sin ellas (y en adelante, nunca con ellas).
        if let Some(e) = &v.error {
            let de_imagenes = e.downcast_ref::<ErrorHttp>().is_some_and(|h| mensajes::error_de_imagenes(h.codigo, &h.cuerpo));
            if de_imagenes && !control.cortado() && !v.algo_hecho && !ctx.sin_imagenes.load(Ordering::SeqCst) {
                let Ok(mut c) = ctx.conversacion.lock() else { return };
                if mensajes::contar_imagenes(&c.mensajes) > 0 {
                    ctx.sin_imagenes.store(true, Ordering::SeqCst);
                    mensajes::quitar_imagenes(&mut c.mensajes);
                    vueltas -= 1;
                    continue;
                }
            }
        }

        let cortado = control.cortado();
        {
            let Ok(mut c) = ctx.conversacion.lock() else { return };
            if c.generacion != generacion {
                return;
            }
            confirmar(&mut c.mensajes, &v, ctx.sin_imagenes.load(Ordering::SeqCst));
            if cortado {
                c.interrumpido = true;
            }
        }
        if cortado {
            // Como Claude Code al interrumpirlo: cierra su turno (la app ya no lo escucha).
            terminar(String::new(), true, vueltas);
            return;
        }
        if let Some(e) = &v.error {
            terminar(texto_de_error(e), true, vueltas);
            return;
        }
        if v.llamadas.is_empty() {
            let mas = control.tomar_cola(true);
            if mas.is_empty() {
                avisar(EventoCerebro::Termino {
                    respuesta: v.texto.trim().to_string(),
                    error: false,
                    segundos: inicio.elapsed().as_secs_f64(),
                    turnos: vueltas,
                });
                return;
            }
            agregar_textos(&ctx, generacion, mas);
            continue;
        }
        if ctx.ajustes.cerrar_con_al_terminar {
            if let Some(dicho) = respuesta_anticipada(&v) {
                // Ya se dijo al acabar el plan: la conversación queda con esa respuesta y no hace falta otra vuelta.
                if let Ok(mut c) = ctx.conversacion.lock() {
                    if c.generacion == generacion {
                        c.mensajes.push(mensajes::mensaje_asistente(&dicho, &[], ""));
                    }
                }
                let mas = control.tomar_cola(true);
                if mas.is_empty() {
                    avisar(EventoCerebro::Termino {
                        respuesta: String::new(),
                        error: false,
                        segundos: inicio.elapsed().as_secs_f64(),
                        turnos: vueltas,
                    });
                    return;
                }
                agregar_textos(&ctx, generacion, mas);
                continue;
            }
        }
        let mas = control.tomar_cola(false);
        if !mas.is_empty() {
            agregar_textos(&ctx, generacion, mas);
        }
    }
}

fn agregar_textos(ctx: &Contexto, generacion: u64, textos: Vec<String>) {
    if let Ok(mut c) = ctx.conversacion.lock() {
        if c.generacion == generacion {
            let partes = textos.iter().map(|t| mensajes::parte_texto(t)).collect();
            mensajes::agregar_usuario(&mut c.mensajes, partes);
            mensajes::podar_imagenes(&mut c.mensajes, mensajes::MAX_IMAGENES);
        }
    }
}

fn texto_de_error(e: &anyhow::Error) -> String {
    if let Some(h) = e.downcast_ref::<ErrorHttp>() {
        let m = http::mensaje_de_error(&h.cuerpo);
        return match h.codigo {
            401 | 403 => format!("la clave no vale para este servicio ({}): {m}", h.codigo),
            404 => format!("no encontré el modelo o la dirección (404): {m}"),
            429 => format!("el servicio pide esperar (429): {m}"),
            c => format!("la API respondió {c}: {m}"),
        };
    }
    format!("{e:#}")
}

/// La respuesta ya dicha al acabar la acción, si el turno puede cerrarse ahí: el último pedido cerró la orden (un
/// `hacer_pasos` entero, un `abrir` que abrió Windows, una acción de un paso sin avisos; ver
/// `nucleo::sesion::cierra_la_orden`), sin errores ni capturas en la vuelta, sin `ver_al_final` y con `al_terminar`.
fn respuesta_anticipada(v: &Vuelta) -> Option<String> {
    let (i, ultima) = v.llamadas.iter().enumerate().last()?;
    if v.salidas.len() != v.llamadas.len() {
        return None;
    }
    if v.salidas.values().any(|s| s.respuesta.error || !s.respuesta.imagenes.is_empty()) {
        return None;
    }
    let s = v.salidas.get(&i)?;
    if !nucleo::sesion::cierra_la_orden(&ultima.nombre, false, &s.respuesta.texto())
        || s.entrada.get("ver_al_final").and_then(Value::as_bool) == Some(true)
    {
        return None;
    }
    let dicho = s.entrada.get("al_terminar").and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty())?;
    (!nucleo::sesion::es_ruido(dicho)).then(|| dicho.to_string())
}

/// Guarda la vuelta en la conversación: el mensaje del asistente con las llamadas que se hicieron (o empezaron) y
/// sus resultados; las capturas, en un mensaje aparte. Lo que no llegó a hacerse no se guarda.
fn confirmar(conversacion: &mut Vec<Value>, v: &Vuelta, sin_imagenes: bool) {
    let mut llamadas = Vec::new();
    let mut resultados = Vec::new();
    let mut imagenes: Vec<(String, Imagen)> = Vec::new();
    for (i, ll) in v.llamadas.iter().enumerate() {
        let mut ll = ll.clone();
        if ll.id.trim().is_empty() {
            ll.id = nuevo_id("cd");
        }
        if let Some(s) = v.salidas.get(&i) {
            let mut texto = s.respuesta.textos.join("\n");
            if sin_imagenes && !s.respuesta.imagenes.is_empty() {
                texto.push_str("\n[captura omitida: este modelo no recibe imágenes; usa leer_interfaz]");
            }
            if !sin_imagenes {
                imagenes.extend(s.respuesta.imagenes.iter().map(|img| (nombre_corto(&ll.nombre).to_string(), img.clone())));
            }
            resultados.push(mensajes::mensaje_herramienta(&ll.id, &texto));
            llamadas.push(ll);
        } else if let Some(p) = v.planes.get(&i).filter(|p| !p.pasos.is_empty()) {
            ll.argumentos = json!({ "pasos": p.pasos }).to_string();
            resultados.push(mensajes::mensaje_herramienta(&ll.id, &p.informe_interrumpido()));
            llamadas.push(ll);
        }
    }
    if llamadas.is_empty() && v.texto.trim().is_empty() && (v.error.is_some() || v.cortada) {
        return;
    }
    conversacion.push(mensajes::mensaje_asistente(&v.texto, &llamadas, &v.razonamiento));
    conversacion.extend(resultados);
    if !imagenes.is_empty() {
        mensajes::agregar_usuario(conversacion, mensajes::partes_de_imagenes(&imagenes));
    }
}

// ───────────── una vuelta al modelo ─────────────

/// Lo que devolvió una llamada ya cerrada.
struct Salida {
    entrada: Value,
    respuesta: Respuesta,
}

struct Vuelta {
    /// El texto, sin lo que piensa en voz alta.
    texto: String,
    razonamiento: String,
    llamadas: Vec<Llamada>,
    salidas: HashMap<usize, Salida>,
    /// Planes que quedaron a medias (freno o corte).
    planes: HashMap<usize, Plan>,
    /// Alguna herramienta o paso se llegó a hacer.
    algo_hecho: bool,
    cortada: bool,
    error: Option<anyhow::Error>,
}

/// Lo que se le manda al hilo que ejecuta, en orden.
enum Trabajo {
    Llamada { indice: usize, llamada: Llamada },
    /// Un paso de un plan, ya completo, mientras el modelo sigue escribiendo el resto.
    Paso { indice: usize, paso: Value },
    /// El plan ya está escrito entero: se cierra (informe, `ver_al_final`).
    FinPlan { indice: usize, llamada: Llamada },
}

fn es_plan(nombre: &str) -> bool {
    nombre_corto(nombre) == "hacer_pasos"
}

/// Manda al ejecutor cada llamada en cuanto está completa y, de un plan, cada paso en cuanto está completo.
struct Despacho {
    tx: Option<Sender<Trabajo>>,
    avisos: Arc<Avisos>,
    al_vuelo: bool,
    /// Las llamadas con índice menor ya se mandaron enteras.
    despachadas: usize,
    pasos_enviados: HashMap<usize, usize>,
}

impl Despacho {
    fn enviar(&self, t: Trabajo) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(t);
        }
    }

    /// `terminado`: el modelo acabó de escribir (todas las llamadas están completas).
    fn avanzar(&mut self, acc: &Acumulado, terminado: bool) {
        let n = acc.llamadas.len();
        let completas = if terminado { n } else { n.saturating_sub(1) };
        while self.despachadas < completas {
            self.cerrar(acc, self.despachadas);
            self.despachadas += 1;
        }
        if !terminado && self.al_vuelo && self.despachadas < n && es_plan(&acc.llamadas[self.despachadas].nombre) {
            let i = self.despachadas;
            let listos = pasos::pasos_completos(&acc.llamadas[i].argumentos);
            self.enviar_pasos(i, listos);
        }
    }

    fn enviar_pasos(&mut self, indice: usize, lista: Vec<Value>) {
        let ya = *self.pasos_enviados.get(&indice).unwrap_or(&0);
        let n = lista.len();
        if n <= ya {
            return;
        }
        for paso in lista.into_iter().skip(ya) {
            self.enviar(Trabajo::Paso { indice, paso });
        }
        self.pasos_enviados.insert(indice, n);
    }

    fn cerrar(&mut self, acc: &Acumulado, indice: usize) {
        let ll = acc.llamadas[indice].clone();
        if self.al_vuelo && es_plan(&ll.nombre) {
            // Los argumentos completos mandan; si no se pueden leer, lo que se sacó a medias.
            let lista = serde_json::from_str::<Value>(&ll.argumentos)
                .ok()
                .and_then(|v| v.get("pasos").and_then(Value::as_array).cloned())
                .unwrap_or_else(|| pasos::pasos_completos(&ll.argumentos));
            self.enviar_pasos(indice, lista);
            // El plan ya está escrito: se anuncia ahora, aunque las manos sigan con un paso.
            let (entrada, valida) = leer_argumentos(&ll.argumentos);
            if valida {
                self.avisos.anunciar(indice, entrada, true);
            }
            self.enviar(Trabajo::FinPlan { indice, llamada: ll });
        } else {
            self.enviar(Trabajo::Llamada { indice, llamada: ll });
        }
    }
}

/// Una vuelta: pide al modelo en streaming y ejecuta en paralelo lo que va pidiendo.
fn una_vuelta(ctx: &Contexto, cuerpo: &[u8], control: &Arc<Control>, oyente: &Arc<AlEvento>) -> Vuelta {
    let (tx, rx) = mpsc::channel::<Trabajo>();
    let parar = Arc::new(AtomicBool::new(false));
    let avisos = Arc::new(Avisos { oyente: oyente.clone(), estado: Mutex::default() });
    let ejecutor = {
        let (manos, control, avisos, parar) = (ctx.manos.clone(), control.clone(), avisos.clone(), parar.clone());
        thread::spawn(move || Ejecutor::nuevo(manos, control, avisos, parar).correr(rx))
    };
    let mut despacho =
        Despacho { tx: Some(tx), avisos, al_vuelo: ctx.ajustes.pasos_al_vuelo, despachadas: 0, pasos_enviados: HashMap::new() };
    let mut acc = Acumulado::default();
    let mut sse = Sse::default();
    let mut dicho = false;
    let mut error_del_flujo: Option<anyhow::Error> = None;
    let direccion = ctx.http.direccion();
    let ruta = direccion.recurso("chat/completions");
    let cab = cabeceras(ctx.ajustes.clave.as_deref(), direccion, true);

    let procesar = |v: Value, acc: &mut Acumulado, despacho: &mut Despacho, dicho: &mut bool| -> Result<()> {
        let habia = acc.texto.len();
        let novedades = acc.sumar(&v)?;
        (oyente)(match acc.texto.get(habia..).filter(|t| !t.is_empty()) {
            Some(trozo) => EventoCerebro::Escribe(trozo.to_string()),
            None => EventoCerebro::Piensa,
        });
        // El texto que va antes de las llamadas ya está completo: se cuenta (como Claude Code, bloque a bloque).
        if !*dicho && novedades.iter().any(|n| matches!(n, Novedad::Llamada(_))) {
            *dicho = true;
            let t = quitar_pensamiento(&acc.texto);
            if !t.trim().is_empty() {
                (oyente)(EventoCerebro::Dice(t.trim().to_string()));
            }
        }
        if !acc.llamadas.is_empty() {
            // Con el motivo de fin ya están todas completas, aunque el flujo aún no se haya cerrado.
            despacho.avanzar(acc, acc.fin.is_some());
        }
        Ok(())
    };

    let r = ctx.http.post_lineas(&ruta, &cab, cuerpo, &control.http, |linea| {
        let Some(v) = sse.linea(linea) else { return !sse.terminado };
        match procesar(v, &mut acc, &mut despacho, &mut dicho) {
            Ok(()) => !sse.terminado,
            Err(e) => {
                error_del_flujo = Some(e);
                false
            }
        }
    });
    let mut error = match r {
        Err(e) => Some(e),
        Ok(()) => error_del_flujo,
    };
    if error.is_none() {
        if let Some(v) = sse.terminar() {
            if let Err(e) = procesar(v, &mut acc, &mut despacho, &mut dicho) {
                error = Some(e);
            }
        }
    }
    if error.is_none() && !control.cortado() {
        despacho.avanzar(&acc, true);
    } else {
        // Lo que estaba a medias no se termina.
        parar.store(true, Ordering::SeqCst);
    }
    despacho.tx = None;
    let (salidas, planes, algo_hecho) = ejecutor.join().unwrap_or_default();
    let cortada = control.cortado();
    let texto = quitar_pensamiento(&acc.texto);
    if error.is_none() && !cortada && !dicho && !texto.trim().is_empty() {
        (oyente)(EventoCerebro::Dice(texto.trim().to_string()));
    }
    Vuelta {
        texto,
        razonamiento: acc.razonamiento,
        llamadas: acc.llamadas,
        salidas,
        planes,
        algo_hecho,
        cortada,
        error,
    }
}

// ───────────── el ejecutor ─────────────

/// Los avisos de herramientas, en orden: el `Usa` de un plan puede salir desde el hilo que lee al modelo (en cuanto
/// el plan está escrito entero, aunque las manos estén con un paso), pero nunca antes del `Resultado` de las
/// llamadas anteriores.
struct Avisos {
    oyente: Arc<AlEvento>,
    /// Llamadas que ya dieron su resultado (son seguidas: se hacen en orden) y planes ya anunciados.
    estado: Mutex<(usize, HashSet<usize>)>,
}

impl Avisos {
    fn avisar(&self, e: EventoCerebro) {
        (self.oyente)(e);
    }

    /// Anuncia un plan una sola vez; `si_toca`: solo si las llamadas anteriores ya dieron su resultado.
    fn anunciar(&self, indice: usize, entrada: Value, si_toca: bool) {
        let Ok(mut e) = self.estado.lock() else { return };
        if e.1.contains(&indice) || (si_toca && e.0 != indice) {
            return;
        }
        e.1.insert(indice);
        self.avisar(EventoCerebro::Usa { herramienta: format!("{PREFIJO}hacer_pasos"), entrada });
    }

    fn resultado(&self, indice: usize, r: &Respuesta) {
        let Ok(mut e) = self.estado.lock() else { return };
        self.avisar(EventoCerebro::Resultado { error: r.error, texto: r.texto() });
        e.0 = e.0.max(indice + 1);
    }
}

/// Cómo acabó el último paso hecho de un plan, si no salió bien.
#[derive(Clone, Debug)]
enum Tropiezo {
    Fallo { n: usize, motivo: String, cola: String, imagenes: Vec<Imagen> },
    Frenado { n: usize },
    /// El primer paso no pasó la validación: no se hizo nada y el plan entero va a las manos (que dicen todos los errores).
    InvalidoAlEmpezar,
    Invalido { n: usize, error: String },
}

/// Un plan que se va haciendo paso a paso.
#[derive(Default)]
struct Plan {
    /// Los pasos recibidos, en orden (los hechos y los que no se hicieron tras un tropiezo).
    pasos: Vec<Value>,
    lineas: Vec<String>,
    hechos: usize,
    inicio: Option<Instant>,
    ultimo: Option<Instant>,
    tropiezo: Option<Tropiezo>,
}

impl Plan {
    fn ms(&self) -> u64 {
        match (self.inicio, self.ultimo) {
            (Some(a), Some(b)) => b.duration_since(a).as_millis() as u64,
            _ => 0,
        }
    }

    /// El informe de un plan que se cortó a medias.
    fn informe_interrumpido(&self) -> String {
        let mut t = format!(
            "Interrumpido: se hicieron {} de {} pasos y la orden se cortó antes de terminar.",
            self.hechos,
            self.pasos.len()
        );
        for l in &self.lineas {
            t.push('\n');
            t.push_str(l);
        }
        t
    }
}

type Hecho = (HashMap<usize, Salida>, HashMap<usize, Plan>, bool);

struct Ejecutor {
    manos: Option<Arc<dyn ManosMcp>>,
    control: Arc<Control>,
    avisos: Arc<Avisos>,
    parar: Arc<AtomicBool>,
    salidas: HashMap<usize, Salida>,
    planes: HashMap<usize, Plan>,
    algo_hecho: bool,
}

/// La llamada se cortó (freno) sin respuesta.
struct Frenada;

impl Ejecutor {
    fn nuevo(manos: Option<Arc<dyn ManosMcp>>, control: Arc<Control>, avisos: Arc<Avisos>, parar: Arc<AtomicBool>) -> Ejecutor {
        Ejecutor { manos, control, avisos, parar, salidas: HashMap::new(), planes: HashMap::new(), algo_hecho: false }
    }

    fn avisar(&self, e: EventoCerebro) {
        self.avisos.avisar(e);
    }

    fn detenido(&self) -> bool {
        self.control.cortado() || self.parar.load(Ordering::SeqCst)
    }

    fn correr(mut self, rx: Receiver<Trabajo>) -> Hecho {
        let mut cola: VecDeque<Trabajo> = VecDeque::new();
        let mut abierto = true;
        let mut empezadas: HashSet<usize> = HashSet::new();
        loop {
            if cola.is_empty() {
                if !abierto {
                    break;
                }
                match rx.recv() {
                    Ok(t) => cola.push_back(t),
                    Err(_) => {
                        abierto = false;
                        continue;
                    }
                }
            }
            while let Ok(t) = rx.try_recv() {
                cola.push_back(t);
            }
            if self.detenido() {
                break;
            }
            let Some(t) = cola.pop_front() else { continue };
            match t {
                Trabajo::Llamada { indice, llamada } => {
                    empezadas.insert(indice);
                    if self.llamada(indice, &llamada).is_err() {
                        break;
                    }
                }
                Trabajo::Paso { indice, paso } => {
                    if self.paso(indice, paso, &mut cola, &rx).is_err() {
                        break;
                    }
                }
                Trabajo::FinPlan { indice, llamada } => {
                    if self.cerrar_plan(indice, &llamada).is_err() {
                        break;
                    }
                }
            }
        }
        // Las llamadas que empezaron y no terminaron quedan como interrumpidas (la conversación sigue valiendo).
        for i in empezadas {
            self.salidas.entry(i).or_insert_with(|| Salida {
                entrada: Value::Null,
                respuesta: Respuesta::de_texto("Interrumpido: la orden se cortó antes de que terminara.", true),
            });
        }
        (self.salidas, self.planes, self.algo_hecho)
    }

    /// Llama a las manos; `Err(Frenada)` si la cortaron.
    fn llamar(&self, nombre: &str, entrada: Value) -> Result<Respuesta, Frenada> {
        let Some(m) = &self.manos else {
            return Ok(Respuesta::de_texto("No se pudo: las manos no están conectadas.", true));
        };
        match m.llamar(nombre, entrada, &self.control.cortado) {
            Ok(r) => Ok(r),
            Err(e) if http::es_corte(&e) => Err(Frenada),
            Err(e) => Ok(Respuesta::de_texto(format!("No se pudo: {e:#}"), true)),
        }
    }

    fn llamada(&mut self, indice: usize, ll: &Llamada) -> Result<(), Frenada> {
        let corto = nombre_corto(&ll.nombre).to_string();
        let (entrada, valida) = leer_argumentos(&ll.argumentos);
        self.avisar(EventoCerebro::Usa { herramienta: format!("{PREFIJO}{corto}"), entrada: entrada.clone() });
        let r = if valida {
            self.algo_hecho = true;
            self.llamar(&corto, entrada.clone())?
        } else {
            Respuesta::de_texto(format!("No se pudo: los argumentos de {corto} no son un objeto JSON válido."), true)
        };
        self.avisos.resultado(indice, &r);
        self.salidas.insert(indice, Salida { entrada, respuesta: r });
        Ok(())
    }

    /// Si el plan ya está escrito entero (su `FinPlan` espera en la cola), se anuncia (`Usa`) sin esperar a que
    /// acaben sus pasos.
    fn anunciar(&mut self, indice: usize, cola: &VecDeque<Trabajo>) {
        let entrada = cola.iter().find_map(|t| match t {
            Trabajo::FinPlan { indice: i, llamada } if *i == indice => Some(leer_argumentos(&llamada.argumentos)),
            _ => None,
        });
        if let Some((entrada, true)) = entrada {
            self.avisos.anunciar(indice, entrada, false);
        }
    }

    fn paso(&mut self, indice: usize, paso: Value, cola: &mut VecDeque<Trabajo>, rx: &Receiver<Trabajo>) -> Result<(), Frenada> {
        let plan = self.planes.entry(indice).or_default();
        plan.pasos.push(paso.clone());
        let n = plan.pasos.len();
        if plan.tropiezo.is_some() {
            // Tras un paso que no salió, los siguientes no se hacen (como en el plan entero).
            return Ok(());
        }
        self.anunciar(indice, cola);
        let inicio = Instant::now();
        self.planes.entry(indice).or_default().inicio.get_or_insert(inicio);
        self.algo_hecho = true;
        let r = self.llamar("hacer_pasos", json!({ "pasos": [paso] }))?;
        let plan = self.planes.entry(indice).or_default();
        plan.ultimo = Some(Instant::now());
        match pasos::leer_paso(&r.texto(), r.error) {
            SalidaPaso::Hecho { linea } => {
                plan.hechos += 1;
                plan.lineas.push(pasos::renumerar(&linea, n));
            }
            SalidaPaso::Fallo { motivo, linea, cola: c } => {
                plan.lineas.push(pasos::renumerar(&linea, n));
                plan.tropiezo = Some(Tropiezo::Fallo { n, motivo, cola: c, imagenes: r.imagenes });
            }
            SalidaPaso::Frenado { linea } => {
                plan.lineas.push(pasos::renumerar(&linea, n));
                plan.tropiezo = Some(Tropiezo::Frenado { n });
            }
            SalidaPaso::Invalido { .. } if n == 1 => plan.tropiezo = Some(Tropiezo::InvalidoAlEmpezar),
            SalidaPaso::Invalido { error } => plan.tropiezo = Some(Tropiezo::Invalido { n, error }),
            SalidaPaso::Otro { texto } => {
                let motivo = texto.strip_prefix("No se pudo: ").unwrap_or(&texto).trim().trim_end_matches('.').to_string();
                plan.tropiezo = Some(Tropiezo::Fallo { n, motivo, cola: String::new(), imagenes: r.imagenes });
            }
        }
        while let Ok(t) = rx.try_recv() {
            cola.push_back(t);
        }
        self.anunciar(indice, cola);
        Ok(())
    }

    fn cerrar_plan(&mut self, indice: usize, ll: &Llamada) -> Result<(), Frenada> {
        let plan = self.planes.remove(&indice).unwrap_or_default();
        let (entrada, valida) = leer_argumentos(&ll.argumentos);
        let entrada = if valida { entrada } else { json!({ "pasos": plan.pasos }) };
        self.avisos.anunciar(indice, entrada.clone(), false);
        let total = entrada.get("pasos").and_then(Value::as_array).map_or(plan.pasos.len(), Vec::len).max(plan.pasos.len());
        let nada_hecho = plan.hechos == 0 && plan.tropiezo.is_none();
        let r = if nada_hecho || matches!(plan.tropiezo, Some(Tropiezo::InvalidoAlEmpezar)) {
            // No se hizo ningún paso: el plan entero a las manos, que lo validan y lo hacen (o dicen todos sus errores).
            self.algo_hecho = true;
            match self.llamar("hacer_pasos", entrada.clone()) {
                Ok(r) => r,
                Err(Frenada) => {
                    self.planes.insert(indice, plan);
                    return Err(Frenada);
                }
            }
        } else {
            let ms = plan.ms();
            match plan.tropiezo.clone() {
                None => {
                    let mut r = Respuesta::default();
                    let mut cola = String::new();
                    if entrada.get("ver_al_final").and_then(Value::as_bool) == Some(true) {
                        match self.llamar("ver_pantalla", json!({})) {
                            Ok(v) => {
                                cola = pasos::cola_de_captura(&v.texto(), v.error);
                                r.imagenes = v.imagenes;
                            }
                            Err(Frenada) => {
                                self.planes.insert(indice, plan);
                                return Err(Frenada);
                            }
                        }
                    }
                    r.textos = vec![pasos::informe(&Fin::Hecho, total, ms, &plan.lineas, &cola)];
                    r
                }
                Some(Tropiezo::Fallo { n, motivo, cola, imagenes }) => Respuesta {
                    error: false,
                    textos: vec![pasos::informe(&Fin::Fallo { n, motivo }, total, ms, &plan.lineas, &cola)],
                    imagenes,
                },
                Some(Tropiezo::Frenado { n }) => Respuesta {
                    error: true,
                    textos: vec![pasos::informe(&Fin::Frenado { n }, total, ms, &plan.lineas, "")],
                    imagenes: vec![],
                },
                Some(Tropiezo::Invalido { n, error }) => {
                    // Los pasos de antes ya se hicieron: se cuenta como un fallo en ese paso, con la captura de ahora.
                    let v = match self.llamar("ver_pantalla", json!({})) {
                        Ok(v) => v,
                        Err(Frenada) => {
                            self.planes.insert(indice, plan);
                            return Err(Frenada);
                        }
                    };
                    let cola = pasos::cola_de_captura(&v.texto(), v.error);
                    Respuesta {
                        error: false,
                        textos: vec![pasos::informe(&Fin::Fallo { n, motivo: error }, total, ms, &plan.lineas, &cola)],
                        imagenes: v.imagenes,
                    }
                }
                Some(Tropiezo::InvalidoAlEmpezar) => unreachable!("se resolvió arriba"),
            }
        };
        self.avisos.resultado(indice, &r);
        self.salidas.insert(indice, Salida { entrada, respuesta: r });
        Ok(())
    }
}

/// Los argumentos como objeto JSON; vacíos valen como `{}`. El booleano dice si se pudieron leer.
fn leer_argumentos(argumentos: &str) -> (Value, bool) {
    if argumentos.trim().is_empty() {
        return (json!({}), true);
    }
    match serde_json::from_str::<Value>(argumentos) {
        Ok(v) if v.is_object() => (v, true),
        // Hay modelos que mandan el objeto metido en un texto.
        Ok(Value::String(s)) => match serde_json::from_str::<Value>(&s) {
            Ok(v) if v.is_object() => (v, true),
            _ => (Value::String(argumentos.to_string()), false),
        },
        _ => (Value::String(argumentos.to_string()), false),
    }
}
