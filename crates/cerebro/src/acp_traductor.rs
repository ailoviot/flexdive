//! Lo puro del adaptador ACP (Agent Client Protocol, JSON-RPC 2.0 por stdio, un mensaje por línea): leer y
//! escribir mensajes, traducir cada turno a la MISMA secuencia de eventos que da Claude Code, decidir permisos,
//! armar la orden con su captura y la configuración propia de OpenCode. Sin procesos ni hilos: todo con pruebas.

use std::collections::HashMap;
use std::path::Path;

use base64::Engine;
use nucleo::EventoCerebro;
use nucleo::modelos::{Modelo, beta_por_nombre};
use serde_json::{Value, json};

use crate::Pedido;
use crate::api::catalogo::{ms_de, numero, ordenar_por_id};

/// Cómo nombra Claude Code las herramientas de las manos (lo que espera el núcleo).
pub const PREFIJO: &str = "mcp__manos__";

/// El agente primario propio que se le crea a OpenCode.
pub const AGENTE_OPENCODE: &str = "flexdive";
/// El que trabaja aparte, sin herramientas (`Cerebro::aparte`).
pub const AGENTE_APARTE: &str = "aparte";

// ───────────── JSON-RPC ─────────────

#[derive(Debug, PartialEq)]
pub enum Entrante {
    /// Respuesta a una petición nuestra (con el mensaje si fue un error).
    Respuesta { id: u64, resultado: Result<Value, String> },
    /// Aviso del agente, sin respuesta (`session/update`).
    Aviso { metodo: String, params: Value },
    /// Petición del agente que espera respuesta (permisos, archivos, consola…).
    Peticion { id: Value, metodo: String, params: Value },
}

pub fn leer(linea: &str) -> Option<Entrante> {
    let v: Value = serde_json::from_str(linea.trim()).ok()?;
    let metodo = v.get("method").and_then(Value::as_str).map(str::to_string);
    let params = v.get("params").cloned().unwrap_or(Value::Null);
    match (v.get("id"), metodo) {
        (Some(id), Some(metodo)) if !id.is_null() => Some(Entrante::Peticion { id: id.clone(), metodo, params }),
        (_, Some(metodo)) => Some(Entrante::Aviso { metodo, params }),
        (Some(id), None) => {
            let id = id.as_u64()?;
            let resultado = match v.get("error") {
                Some(e) if !e.is_null() => Err(mensaje_de_error(e)),
                _ => Ok(v.get("result").cloned().unwrap_or(Value::Null)),
            };
            Some(Entrante::Respuesta { id, resultado })
        }
        _ => None,
    }
}

fn mensaje_de_error(e: &Value) -> String {
    let m = e.get("message").and_then(Value::as_str).unwrap_or("error del agente").trim();
    // «Internal error: Free usage limit reached…»: lo de antes de los dos puntos no le dice nada a la persona.
    m.strip_prefix("Internal error:").map(str::trim).unwrap_or(m).to_string()
}

fn linea(v: Value) -> String {
    let mut s = v.to_string();
    s.push('\n');
    s
}

pub fn peticion(id: u64, metodo: &str, params: Value) -> String {
    linea(json!({ "jsonrpc": "2.0", "id": id, "method": metodo, "params": params }))
}

pub fn aviso(metodo: &str, params: Value) -> String {
    linea(json!({ "jsonrpc": "2.0", "method": metodo, "params": params }))
}

pub fn respuesta(id: &Value, resultado: Value) -> String {
    linea(json!({ "jsonrpc": "2.0", "id": id, "result": resultado }))
}

pub fn respuesta_error(id: &Value, codigo: i64, mensaje: &str) -> String {
    linea(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": codigo, "message": mensaje } }))
}

/// Lo que se le dice al agente al presentarse: no le prestamos archivos ni consola.
pub fn params_initialize() -> Value {
    json!({
        "protocolVersion": 1,
        // «terminal-auth»: si el agente necesita su propio programa para que entres con tu cuenta, lo abrimos.
        // Entrar desde la «terminal» (`auth.terminal`; antes `_meta.terminal-auth`): el agente da un enlace y un código
        // se pega en flexDive (ver `Acp::entrar_con_codigo`).
        "clientCapabilities": { "fs": { "readTextFile": false, "writeTextFile": false }, "terminal": false, "auth": { "terminal": true }, "_meta": { "terminal-auth": true } },
        "clientInfo": { "name": "flexDive", "version": env!("CARGO_PKG_VERSION") },
    })
}

/// Las manos como servidor MCP por stdio, en el formato de `session/new`.
pub fn servidor_manos(manos: &Path, registro: &Path) -> Value {
    json!({
        "name": "manos",
        "command": manos.to_string_lossy(),
        "args": [],
        "env": [{ "name": "MANOS_REGISTRO", "value": registro.to_string_lossy() }],
    })
}

/// ¿El agente sabe recibir lo que dices a mitad de una orden (`_session/steering`)?
pub fn admite_steering(init: &Value) -> bool {
    init.pointer("/_meta/steering/supported").and_then(Value::as_bool).unwrap_or(false)
}

/// ¿El agente acepta imágenes en la orden? (Que el MODELO las vea es otra cosa: ver `modelos_sin_imagen`.)
pub fn admite_imagenes(init: &Value) -> bool {
    init.pointer("/agentCapabilities/promptCapabilities/image").and_then(Value::as_bool).unwrap_or(false)
}

/// Cómo retomar una conversación tras cerrar el proceso: `session/resume` (sin repetir la historia) o `session/load`.
pub fn como_retomar(init: &Value) -> Option<&'static str> {
    let c = init.get("agentCapabilities")?;
    if c.pointer("/sessionCapabilities/resume").is_some_and(|v| !v.is_null()) {
        Some("session/resume")
    } else if c.get("loadSession").and_then(Value::as_bool) == Some(true) {
        Some("session/load")
    } else {
        None
    }
}

/// La respuesta a `_session/steering`: `injected` si entró en la orden en curso.
pub fn inyectado(resultado: &Value) -> bool {
    resultado.get("outcome").and_then(Value::as_str) == Some("injected")
}

// ───────────── nombres de herramientas ─────────────

/// El nombre de la herramienta de una llamada: `name` (OpenCode), un `toolName` en `_meta` (otros adaptadores)
/// o el título; siempre en la forma canónica del núcleo.
pub fn nombre_de(llamada: &Value) -> String {
    let directo = llamada.get("name").and_then(Value::as_str).filter(|s| !s.trim().is_empty());
    let en_meta = || {
        let meta = llamada.get("_meta")?;
        meta.get("toolName")
            .and_then(Value::as_str)
            .or_else(|| meta.as_object()?.values().find_map(|v| v.get("toolName").and_then(Value::as_str)))
    };
    let titulo = || llamada.get("title").and_then(Value::as_str);
    directo.or_else(en_meta).or_else(titulo).map(canonico).unwrap_or_default()
}

/// `manos_abrir` (OpenCode), `manos.abrir`, `abrir (manos MCP Server)` (Gemini) → `mcp__manos__abrir`.
pub fn canonico(nombre: &str) -> String {
    let n = nombre.trim();
    if n.starts_with("mcp__") {
        return n.to_string();
    }
    for p in ["manos__", "manos_", "manos.", "manos/", "manos:"] {
        if let Some(resto) = n.strip_prefix(p).map(str::trim).filter(|r| !r.is_empty()) {
            return format!("{PREFIJO}{resto}");
        }
    }
    for s in [" (manos MCP Server)", " (manos)"] {
        if let Some(resto) = n.strip_suffix(s).map(str::trim).filter(|r| !r.is_empty()) {
            return format!("{PREFIJO}{resto}");
        }
    }
    n.to_string()
}

// ───────────── permisos ─────────────

/// Lo que se contesta a `session/request_permission`: una vez sí, solo para las herramientas de las manos;
/// todo lo demás (consola, archivos, web…) no.
pub fn decidir_permiso(params: &Value) -> Value {
    let llamada = params.get("toolCall").unwrap_or(&Value::Null);
    let de_manos = nombre_de(llamada).starts_with(PREFIJO);
    let opciones = params.get("options").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let preferidas: &[&str] = if de_manos { &["allow_once", "allow_always"] } else { &["reject_once", "reject_always"] };
    let elegida = preferidas.iter().find_map(|k| {
        opciones.iter().find(|o| o.get("kind").and_then(Value::as_str) == Some(k)).and_then(|o| o.get("optionId"))
    });
    match elegida {
        Some(id) => json!({ "outcome": { "outcome": "selected", "optionId": id } }),
        None => json!({ "outcome": { "outcome": "cancelled" } }),
    }
}

// ───────────── un turno → eventos del núcleo ─────────────

#[derive(Default)]
struct Llamada {
    nombre: String,
    entrada: Value,
    anunciada: bool,
    terminada: bool,
}

/// Junta los trozos de un turno y los cuenta como Claude Code: `Dice` con cada mensaje completo, `Usa` con la
/// entrada entera, `Resultado` con lo que devolvió la herramienta y `Termino` con el último mensaje como respuesta.
pub struct Turno {
    texto: String,
    mensaje: Option<String>,
    /// El último mensaje desde la última herramienta: la respuesta final (como `result` en Claude Code).
    respuesta: String,
    llamadas: HashMap<String, Llamada>,
    turnos: u32,
    tras_resultado: bool,
}

impl Default for Turno {
    fn default() -> Self {
        Turno::nuevo()
    }
}

impl Turno {
    pub fn nuevo() -> Turno {
        Turno {
            texto: String::new(),
            mensaje: None,
            respuesta: String::new(),
            llamadas: HashMap::new(),
            turnos: 1,
            tras_resultado: false,
        }
    }

    /// Un `session/update` (su campo `update`).
    pub fn actualizar(&mut self, u: &Value) -> Vec<EventoCerebro> {
        let mut eventos = Vec::new();
        match u.get("sessionUpdate").and_then(Value::as_str).unwrap_or("") {
            "agent_message_chunk" => {
                if let Some(id) = u.get("messageId").and_then(Value::as_str) {
                    if self.mensaje.as_deref().is_some_and(|m| m != id) {
                        self.soltar_texto(&mut eventos);
                    }
                    self.mensaje = Some(id.to_string());
                }
                let contenido = u.get("content").unwrap_or(&Value::Null);
                if contenido.get("type").and_then(Value::as_str) == Some("text") {
                    if let Some(t) = contenido.get("text").and_then(Value::as_str) {
                        self.otra_vuelta();
                        self.texto.push_str(t);
                    }
                }
            }
            "agent_thought_chunk" => self.otra_vuelta(),
            tipo @ ("tool_call" | "tool_call_update") => {
                let id = u.get("toolCallId").and_then(Value::as_str).unwrap_or("").to_string();
                if tipo == "tool_call" || !self.llamadas.contains_key(&id) {
                    // Una herramienta nueva: lo dicho antes ya es un mensaje completo y no es la respuesta final.
                    self.soltar_texto(&mut eventos);
                    self.respuesta.clear();
                    self.mensaje = None;
                    self.otra_vuelta();
                }
                let llamada = self.llamadas.entry(id).or_default();
                let nombre = nombre_de(u);
                if !nombre.is_empty() {
                    llamada.nombre = nombre;
                }
                if let Some(entrada) = u.get("rawInput").filter(|v| !v.is_null()) {
                    // OpenCode la anuncia vacía y la completa al empezar: se queda la más completa.
                    let vacia = entrada.as_object().is_some_and(|o| o.is_empty());
                    if !vacia || llamada.entrada.is_null() {
                        llamada.entrada = entrada.clone();
                    }
                }
                let estado = u.get("status").and_then(Value::as_str).unwrap_or("");
                // Estos agentes anuncian la herramienta y callan hasta tenerla escrita entera.
                if tipo == "tool_call" && estado == "pending" && ["__crear", "__cambiar_creacion"].iter().any(|n| llamada.nombre.ends_with(n)) {
                    eventos.push(EventoCerebro::EscribeLargo);
                }
                if !llamada.anunciada && matches!(estado, "in_progress" | "completed" | "failed") {
                    llamada.anunciada = true;
                    let entrada = if llamada.entrada.is_null() { json!({}) } else { llamada.entrada.clone() };
                    eventos.push(EventoCerebro::Usa { herramienta: llamada.nombre.clone(), entrada });
                }
                if !llamada.terminada && matches!(estado, "completed" | "failed") {
                    llamada.terminada = true;
                    self.tras_resultado = true;
                    eventos.push(EventoCerebro::Resultado { error: estado == "failed", texto: texto_de_resultado(u) });
                }
            }
            _ => {}
        }
        eventos
    }

    /// La respuesta a `session/prompt` (o su error): el último mensaje y `Termino`.
    pub fn terminar(mut self, resultado: Result<&Value, &str>, segundos: f64) -> Vec<EventoCerebro> {
        let mut eventos = Vec::new();
        self.soltar_texto(&mut eventos);
        let (respuesta, error) = match resultado {
            Ok(r) => {
                let motivo = r.get("stopReason").and_then(Value::as_str).unwrap_or("end_turn");
                // Cortó sin decir nada (no por un freno): que se sepa por qué, en vez de un fallo en blanco.
                let respuesta = if motivo != "end_turn" && motivo != "cancelled" && self.respuesta.trim().is_empty() {
                    motivo_de_corte(motivo)
                } else {
                    self.respuesta
                };
                (respuesta, motivo != "end_turn")
            }
            Err(m) => (m.to_string(), true),
        };
        eventos.push(EventoCerebro::Termino { respuesta, error, segundos, turnos: self.turnos });
        eventos
    }

    fn soltar_texto(&mut self, eventos: &mut Vec<EventoCerebro>) {
        let t = std::mem::take(&mut self.texto);
        if !t.trim().is_empty() {
            eventos.push(EventoCerebro::Dice(t.clone()));
            self.respuesta = t;
        }
    }

    /// El modelo vuelve a hablar tras recibir un resultado: es otra vuelta (como `num_turns` en Claude Code).
    fn otra_vuelta(&mut self) {
        if std::mem::take(&mut self.tras_resultado) {
            self.turnos += 1;
        }
    }
}

/// Por qué cortó la IA su turno (el `stopReason` de ACP), dicho para la persona.
fn motivo_de_corte(motivo: &str) -> String {
    match motivo {
        "max_tokens" => "la IA se quedó sin espacio para responder".to_string(),
        "max_turn_requests" => "la IA llegó a su límite de pasos sin terminar".to_string(),
        "refusal" => "la IA no quiso seguir con esa tarea".to_string(),
        otro => format!("la IA cortó la tarea sin terminar ({otro})"),
    }
}

fn texto_de_resultado(u: &Value) -> String {
    let partes: Vec<&str> = u
        .get("content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|b| {
            let c = if b.get("type").and_then(Value::as_str) == Some("content") { b.get("content")? } else { b };
            (c.get("type").and_then(Value::as_str) == Some("text")).then(|| c.get("text").and_then(Value::as_str)).flatten()
        })
        .collect();
    if !partes.is_empty() {
        return partes.join(" ");
    }
    let salida = u.get("rawOutput").unwrap_or(&Value::Null);
    salida
        .as_str()
        .or_else(|| salida.get("error").and_then(Value::as_str))
        .or_else(|| salida.get("output").and_then(Value::as_str))
        .unwrap_or("")
        .to_string()
}

// ───────────── la orden ─────────────

/// El texto que acompaña a la captura: el mismo que recibe Claude Code (ver `mensaje.rs`).
pub fn texto_del_marco(ancho: u32, alto: u32, ventana_activa: &str) -> String {
    format!(
        "Captura de la pantalla de este momento (no hace falta mirarla otra vez para empezar). Marco {ancho}×{alto} (x a la derecha, y hacia abajo), el mismo de ver_pantalla. Ventana activa: «{ventana_activa}»."
    )
}

/// Cuando el modelo no ve imágenes, la captura no va; el marco y la ventana activa, sí.
pub fn texto_del_marco_sin_imagen(ancho: u32, alto: u32, ventana_activa: &str) -> String {
    format!(
        "Pantalla de este momento: marco {ancho}×{alto} (x a la derecha, y hacia abajo), el mismo de ver_pantalla. Ventana activa: «{ventana_activa}». Este modelo no ve imágenes: para saber qué hay en pantalla usa leer_interfaz o ventanas."
    )
}

/// Los bloques de `session/prompt`. `instrucciones`: para un agente genérico, en la primera orden de cada sesión
/// (en OpenCode van como prompt de sistema de su agente propio). `con_imagen`: si el modelo ve imágenes.
pub fn bloques(pedido: &Pedido, instrucciones: Option<&str>, con_imagen: bool) -> Vec<Value> {
    let mut b = Vec::new();
    if let Some(i) = instrucciones.map(str::trim).filter(|i| !i.is_empty()) {
        b.push(json!({ "type": "text", "text": format!("Instrucciones de flexDive (valen para toda la conversación):\n{i}") }));
    }
    if let Some(c) = &pedido.captura {
        if con_imagen {
            b.push(json!({ "type": "text", "text": texto_del_marco(c.ancho, c.alto, &c.ventana_activa) }));
            b.push(json!({
                "type": "image",
                "mimeType": "image/jpeg",
                "data": base64::engine::general_purpose::STANDARD.encode(&c.jpeg),
            }));
        } else {
            b.push(json!({ "type": "text", "text": texto_del_marco_sin_imagen(c.ancho, c.alto, &c.ventana_activa) }));
        }
    }
    b.push(json!({ "type": "text", "text": pedido.texto }));
    b
}

/// ¿El error dice que el modelo no acepta imágenes? Entonces se repite la orden sin la captura.
pub fn es_error_de_imagen(mensaje: &str) -> bool {
    let m = mensaje.to_lowercase();
    ["image", "imagen", "vision", "multimodal", "modalit"].iter().any(|p| m.contains(p))
}

// ───────────── modelos y opciones de la sesión ─────────────

/// Una opción de `configOptions` por su id o su categoría («model», «thought_level», «mode»).
pub fn opcion<'a>(opciones: &'a Value, clave: &str) -> Option<&'a Value> {
    opciones.as_array()?.iter().find(|o| {
        o.get("id").and_then(Value::as_str) == Some(clave) || o.get("category").and_then(Value::as_str) == Some(clave)
    })
}

pub fn valores(opcion: &Value) -> Vec<String> {
    opcion
        .get("options")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| v.get("value").and_then(Value::as_str).map(str::to_string))
        .collect()
}

pub fn valor_actual(opcion: &Value) -> Option<String> {
    opcion.get("currentValue").and_then(Value::as_str).map(str::to_string)
}

/// Los modelos de una sesión: de `configOptions` o, en agentes que no las usan, de `models`.
pub fn modelos_de(sesion: &Value) -> Vec<String> {
    if let Some(op) = sesion.get("configOptions").and_then(|o| opcion(o, "model")) {
        return valores(op);
    }
    sesion
        .pointer("/models/availableModels")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|m| m.get("modelId").and_then(Value::as_str).map(str::to_string))
        .collect()
}

/// Los modelos de una sesión con su nombre para mostrar (id, nombre), de `configOptions` o de `models`.
pub fn modelos_con_nombre(sesion: &Value) -> Vec<(String, String)> {
    let par = |id: Option<&str>, nombre: Option<&str>| -> Option<(String, String)> {
        let id = id?.trim();
        (!id.is_empty()).then(|| (id.to_string(), nombre.map(str::trim).filter(|n| !n.is_empty()).unwrap_or(id).to_string()))
    };
    if let Some(op) = sesion.get("configOptions").and_then(|o| opcion(o, "model")) {
        return op
            .get("options")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|v| par(v.get("value").and_then(Value::as_str), v.get("name").and_then(Value::as_str)))
            .collect();
    }
    sesion
        .pointer("/models/availableModels")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|m| par(m.get("modelId").and_then(Value::as_str), m.get("name").and_then(Value::as_str)))
        .collect()
}

/// Una forma de entrar con tu cuenta que ofrece el agente (`authMethods` de `initialize`).
#[derive(Clone, Debug, PartialEq)]
pub struct MetodoDeEntrada {
    pub id: String,
    pub nombre: String,
    /// Si hay que abrir un programa para entrar («terminal-auth»): el programa (vacío = el mismo agente) y sus argumentos.
    pub terminal: Option<(String, Vec<String>)>,
}

/// Las formas de entrar que ofrece el agente.
pub fn metodos_de_entrada(init: &Value) -> Vec<MetodoDeEntrada> {
    let textos = |v: Option<&Value>| -> Vec<String> {
        v.and_then(Value::as_array).into_iter().flatten().filter_map(|a| a.as_str().map(str::to_string)).collect()
    };
    init.get("authMethods")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let id = m.get("id").and_then(Value::as_str)?.to_string();
            let nombre = m.get("name").and_then(Value::as_str).unwrap_or(&id).to_string();
            let terminal = if let Some(t) = m.pointer("/_meta/terminal-auth") {
                Some((t.get("command").and_then(Value::as_str).unwrap_or("").to_string(), textos(t.get("args"))))
            } else if m.get("type").and_then(Value::as_str) == Some("terminal") {
                Some((String::new(), textos(m.get("args"))))
            } else {
                None
            };
            Some(MetodoDeEntrada { id, nombre, terminal })
        })
        .collect()
}

/// Con qué método se entra: el pedido si el agente lo ofrece; si no, el de tu cuenta (no el de una clave de API).
pub fn elegir_metodo<'a>(metodos: &'a [MetodoDeEntrada], pedido: Option<&str>) -> Option<&'a MetodoDeEntrada> {
    if let Some(m) = pedido.and_then(|p| metodos.iter().find(|m| m.id == p)) {
        return Some(m);
    }
    let de_clave = |m: &MetodoDeEntrada| {
        let t = format!("{} {}", m.id, m.nombre).to_lowercase();
        ["api-key", "api key", "apikey", "api_key", "vertex", "bedrock", "token"].iter().any(|p| t.contains(p))
    };
    metodos.iter().find(|m| !de_clave(m)).or_else(|| metodos.first())
}

/// El primer enlace web de un texto (el que da un agente para entrar con tu cuenta).
pub fn primer_enlace(texto: &str) -> Option<String> {
    let i = texto.find("https://")?;
    let enlace: String = texto[i..].chars().take_while(|c| !c.is_whitespace() && !"\"'<>".contains(*c)).collect();
    (enlace.len() > "https://".len()).then_some(enlace)
}

/// ¿Lo copiado parece el código para entrar, o la dirección de la página a la que llegaste? Así, al copiarlo en la
/// página de la empresa, flexDive lo usa sin que lo pegues. Una sola pieza sin espacios: ni frases ni el enlace de
/// entrada (ese lleva `response_type=code`, no `code=`).
pub fn parece_codigo(texto: &str) -> bool {
    let t = texto.trim();
    let largo = t.chars().count();
    if !(20..=2048).contains(&largo) || t.chars().any(char::is_whitespace) {
        return false;
    }
    if t.starts_with("https://") || t.starts_with("http://") {
        return t.contains("?code=") || t.contains("&code=");
    }
    largo <= 512 && t.chars().all(|c| c.is_ascii_alphanumeric() || "-_/.~#".contains(c))
}

/// ¿El código para entrar no sirvió? (es de otro intento, ya venció o se copió mal: OAuth responde `invalid_grant`).
pub fn codigo_rechazado(motivo: &str) -> bool {
    let m = motivo.to_lowercase();
    ["invalid_grant", "invalid code", "invalid authorization code", "expired"].iter().any(|p| m.contains(p))
}

/// ¿El fallo es porque falta entrar con tu cuenta? (ACP responde «Authentication required», código -32000).
pub fn falta_sesion(motivo: &str) -> bool {
    let m = motivo.to_lowercase();
    ["auth", "login", "log in", "logged in", "sign in", "signed in", "unauthorized", "credential", "inicia sesión"]
        .iter()
        .any(|p| m.contains(p))
}

/// El valor del modelo pedido entre los disponibles («deepseek-v4.1-flash-free» vale por
/// «opencode/deepseek-v4.1-flash-free») y su variante («#low»), si la trae.
pub fn elegir_modelo(disponibles: &[String], pedido: &str) -> Option<(String, Option<String>)> {
    let (base, variante) = match pedido.trim().split_once('#') {
        Some((b, v)) => (b.trim(), Some(v.trim().to_string()).filter(|v| !v.is_empty())),
        None => (pedido.trim(), None),
    };
    if base.is_empty() {
        return None;
    }
    let b = base.to_lowercase();
    let exacto = disponibles.iter().find(|d| d.to_lowercase() == b);
    let por_final = || {
        let fin = format!("/{b}");
        let c: Vec<_> = disponibles.iter().filter(|d| d.to_lowercase().ends_with(&fin)).collect();
        (c.len() == 1).then(|| c[0])
    };
    let contiene = || {
        let c: Vec<_> = disponibles.iter().filter(|d| d.to_lowercase().contains(&b)).collect();
        (c.len() == 1).then(|| c[0])
    };
    exacto.or_else(por_final).or_else(contiene).map(|m| (m.clone(), variante))
}

/// El nivel de razonamiento: el pedido si existe; si no, el más bajo que no lo apaga del todo (la velocidad importa).
/// «none» solo si se pide: con hy4-flash no fue más rápido que su nivel por defecto (sonda del 21-12) y sin
/// razonar se equivoca más manejando programas.
pub fn elegir_esfuerzo(disponibles: &[String], pedido: Option<&str>) -> Option<String> {
    if let Some(p) = pedido.map(str::trim).filter(|p| !p.is_empty()) {
        if let Some(d) = disponibles.iter().find(|d| d.eq_ignore_ascii_case(p)) {
            return Some(d.clone());
        }
    }
    ["low", "minimal"].iter().find_map(|k| disponibles.iter().find(|d| d.eq_ignore_ascii_case(k)).cloned())
}

/// De `opencode api model.list`: los modelos que NO aceptan imágenes («proveedor/modelo»).
pub fn modelos_sin_imagen(lista: &Value) -> Vec<String> {
    let datos = lista.get("data").unwrap_or(lista);
    datos
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let proveedor = m.get("providerID").and_then(Value::as_str)?;
            let id = m.get("id").or_else(|| m.get("modelID")).and_then(Value::as_str)?;
            let entradas = m.pointer("/capabilities/input")?.as_array()?;
            let ve = entradas.iter().any(|e| e.as_str() == Some("image"));
            (!ve).then(|| format!("{proveedor}/{id}"))
        })
        .collect()
}

/// De `opencode api model.list` (`{"data":[…]}` o una lista): todos sus modelos con lo que dice de cada uno, para
/// ordenarlos con `nucleo::modelos`. El id es «proveedor/modelo»; los apagados (`enabled: false`) no se ofrecen.
pub fn modelos_de_catalogo(v: &Value) -> Vec<Modelo> {
    let datos = v.get("data").unwrap_or(v);
    let mut lista: Vec<Modelo> = datos.as_array().into_iter().flatten().filter_map(modelo_de_catalogo).collect();
    ordenar_por_id(&mut lista);
    lista
}

fn modelo_de_catalogo(m: &Value) -> Option<Modelo> {
    if m.get("enabled").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    let proveedor = m.get("providerID").and_then(Value::as_str)?.trim();
    let modelo = m.get("id").or_else(|| m.get("modelID")).and_then(Value::as_str)?.trim();
    if proveedor.is_empty() || modelo.is_empty() {
        return None;
    }
    let id = format!("{proveedor}/{modelo}");
    let capacidades = m.get("capabilities");
    // Variantes = niveles de esfuerzo («low», «high»…); «none» o «default» solas no cuentan.
    let variantes: Option<Vec<String>> = match m.get("variants") {
        Some(Value::Array(a)) => Some(a.iter().filter_map(|x| x.as_str().or_else(|| x.get("id").and_then(Value::as_str))).map(str::to_lowercase).collect()),
        Some(Value::Object(o)) => Some(o.keys().map(|k| k.to_lowercase()).collect()),
        _ => None,
    };
    let con_esfuerzo = variantes.as_ref().map(|v| v.iter().any(|x| !matches!(x.as_str(), "none" | "default" | "off" | "")));
    let razona = match con_esfuerzo {
        Some(true) => Some(true),
        otro => capacidades.and_then(|c| c.get("reasoning")).and_then(Value::as_bool).or(otro),
    };
    let costo = match m.get("cost") {
        Some(Value::Array(a)) => a.first(),
        otro => otro,
    };
    let precio = |k: &str| costo.and_then(|c| c.get(k)).and_then(numero).filter(|x| *x >= 0.0);
    let estado = m.get("status").and_then(Value::as_str).unwrap_or("").to_lowercase();
    Some(Modelo {
        nombre: m.get("name").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty()).unwrap_or(&id).to_string(),
        herramientas: capacidades.and_then(|c| c.get("tools")).and_then(Value::as_bool),
        imagenes: capacidades.and_then(|c| c.get("input")).and_then(Value::as_array).map(|e| e.iter().any(|x| x.as_str() == Some("image"))),
        razona,
        costo_entrada: precio("input"),
        costo_salida: precio("output"),
        contexto: m.pointer("/limit/context").and_then(Value::as_u64),
        lanzado_ms: m.pointer("/time/released").and_then(ms_de),
        beta: matches!(estado.as_str(), "beta" | "alpha" | "preview" | "experimental" | "deprecated") || beta_por_nombre(&id),
        id,
    })
}

// ───────────── OpenCode afinado ─────────────

/// Permisos del agente: nada de OpenCode salvo `read` (no sale de su carpeta: `external_directory` queda negado),
/// y todas las herramientas de las manos sin preguntar.
///
/// Por qué `read`: los modelos gratis de OpenCode Zen rechazan la petición («Free usage limit reached») si no
/// lleva ninguna herramienta propia de OpenCode (medido el 21-12 con la sonda: sin ninguna, falla siempre; con
/// `read`, responde). `question` o `skill` solas no bastan.
fn permisos_opencode() -> Value {
    json!([
        { "action": "*", "resource": "*", "effect": "deny" },
        { "action": "read", "resource": "*", "effect": "allow" },
        { "action": "manos_*", "resource": "*", "effect": "allow" },
    ])
}

/// La configuración de OpenCode SOLO para el proceso de flexDive (va en su carpeta y se aplica con
/// `OPENCODE_CONFIG_DIR`; nunca se toca la tuya).
pub fn config_opencode(instrucciones: &str, aparte: Option<&str>, manos: &Path, registro: &Path) -> Value {
    let mut config = json!({
        "$schema": "https://opencode.ai/config.json",
        "default_agent": AGENTE_OPENCODE,
        "share": "disabled",
        "update": "disable",
        "snapshots": false,
        "formatter": false,
        "lsp": false,
        "agents": {
            AGENTE_OPENCODE: {
                "mode": "primary",
                "description": "flexDive: maneja el PC con las manos",
                // Sustituye el prompt de programador de OpenCode.
                "system": instrucciones,
                "permissions": permisos_opencode(),
            },
            "build": { "disabled": true },
            "plan": { "disabled": true },
            "general": { "disabled": true },
            "explore": { "disabled": true },
            "title": { "disabled": true },
        },
        "permissions": permisos_opencode(),
        "mcp": { "servers": { "manos": {
            "type": "local",
            "command": [manos.to_string_lossy()],
            "environment": { "MANOS_REGISTRO": registro.to_string_lossy() },
            // Sin «Code Mode»: el modelo ve todas las herramientas directamente, sin buscarlas detrás de `execute`.
            "codemode": false,
        }}},
    });
    if let Some(sistema) = aparte {
        config["agents"][AGENTE_APARTE] = json!({
            "mode": "primary",
            "description": "Trabaja aparte, sin herramientas",
            "system": sistema,
            "permissions": [{ "action": "*", "resource": "*", "effect": "deny" }],
        });
    }
    config
}

/// Lo que cuenta un aviso que no trae nada más: el trozo de respuesta que acaba de escribir, o que sigue pensando.
pub fn senal(u: &Value) -> EventoCerebro {
    let escribe = u.get("sessionUpdate").and_then(Value::as_str) == Some("agent_message_chunk");
    match u.pointer("/content/text").and_then(Value::as_str) {
        Some(t) if escribe => EventoCerebro::Escribe(t.to_string()),
        _ => EventoCerebro::Piensa,
    }
}

/// Configuración mínima para preguntar el catálogo de modelos (sin manos ni agentes: no arranca nada de más).
pub fn config_opencode_catalogo() -> Value {
    json!({ "$schema": "https://opencode.ai/config.json", "share": "disabled", "update": "disable", "snapshots": false, "formatter": false, "lsp": false })
}

/// Variables que aíslan a OpenCode de tu configuración: la suya en `carpeta_config`, sin la de proyecto ni la de
/// Claude Code (CLAUDE.md y habilidades), sin buscar actualizaciones y sin vigilar archivos (vigila tu carpeta de
/// usuario; aquí no hace falta: la configuración se escribe antes de arrancar).
pub fn entorno_opencode(carpeta_config: &Path) -> Vec<(String, String)> {
    vec![
        ("OPENCODE_CONFIG_DIR".into(), carpeta_config.to_string_lossy().into_owned()),
        ("OPENCODE_DISABLE_PROJECT_CONFIG".into(), "1".into()),
        ("OPENCODE_DISABLE_CLAUDE_CODE".into(), "1".into()),
        ("OPENCODE_DISABLE_AUTOUPDATE".into(), "1".into()),
        ("OPENCODE_DISABLE_FILEWATCHER".into(), "1".into()),
    ]
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::{Captura, mensaje, traductor};

    #[test]
    fn el_enlace_para_entrar() {
        let t = "Open this link in a browser to log in with Google:\n\n  https://accounts.google.com/o/oauth2/auth?a=1&b=2\n\nThen paste";
        assert_eq!(primer_enlace(t).as_deref(), Some("https://accounts.google.com/o/oauth2/auth?a=1&b=2"));
        assert_eq!(primer_enlace("sin enlace"), None);
        assert_eq!(primer_enlace("https:// nada"), None);
        let ant = r#"[{"id":"oauth-personal","name":"Continue with Google"},{"id":"gemini-api-key","name":"Gemini API key"},{"id":"terminal-login","name":"Log in from the terminal","type":"terminal","args":["--login"]}]"#;
        let init = serde_json::json!({ "authMethods": serde_json::from_str::<Value>(ant).unwrap() });
        let m = metodos_de_entrada(&init);
        assert_eq!(m[2].terminal, Some((String::new(), vec!["--login".to_string()])));
        assert_eq!(elegir_metodo(&m, None).map(|m| m.id.as_str()), Some("oauth-personal"));
        assert!(falta_sesion("Authentication required"));
    }

    #[test]
    fn lo_que_escribe_llega_a_trozos() {
        let u = |tipo: &str| json!({ "sessionUpdate": tipo, "content": { "type": "text", "text": "rect" } });
        assert_eq!(senal(&u("agent_message_chunk")), EventoCerebro::Escribe("rect".into()));
        assert_eq!(senal(&u("agent_thought_chunk")), EventoCerebro::Piensa);
        let c = config_opencode("maneja", Some("dibuja"), Path::new("m.exe"), Path::new("r"));
        assert_eq!((&c["agents"][AGENTE_APARTE]["system"], &c["agents"][AGENTE_APARTE]["permissions"][0]["effect"]), (&json!("dibuja"), &json!("deny")));
        assert!(config_opencode("x", None, Path::new("m.exe"), Path::new("r"))["agents"].get(AGENTE_APARTE).is_none());
    }

    #[test]
    fn el_codigo_copiado() {
        assert!(parece_codigo("4/0AVGzR1A-codigo_de_ejemplo_123456"));
        assert!(parece_codigo("  4/0AVGzR1A-codigo_de_ejemplo_123456\n"));
        assert!(parece_codigo("https://antigravity.google/oauth-callback?code=4/0AX-ejemplo&state=1"));
        assert!(!parece_codigo("https://accounts.google.com/o/oauth2/auth?response_type=code&code_challenge=x&state=1"));
        assert!(!parece_codigo("hola, esto es una frase copiada"));
        assert!(!parece_codigo("corto"));
        assert!(codigo_rechazado("no se pudo entrar: couldn't log in: token exchange failed: oauth2: \"invalid_grant\" \"Bad Request\""));
        assert!(!codigo_rechazado("el agente se cerró"));
        assert!(!parece_codigo("D:\\flexDive\\programa\\flexdive.exe"));
    }

    fn actualizar_todo(t: &mut Turno, lineas: &[&str]) -> Vec<EventoCerebro> {
        lineas
            .iter()
            .flat_map(|l| match leer(l) {
                Some(Entrante::Aviso { params, .. }) => t.actualizar(&params["update"]),
                _ => vec![],
            })
            .collect()
    }

    /// Un turno real de OpenCode 2.3.2 (sonda del 21-12): piensa, usa `esperar` y responde «listo».
    const TURNO_OPENCODE: &[&str] = &[
        r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s","update":{"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"Debo esperar"}}}}"#,
        r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s","update":{"sessionUpdate":"tool_call","toolCallId":"call-1","name":"manos_esperar","title":"manos_esperar","kind":"other","status":"pending","locations":[],"rawInput":{}}}}"#,
        r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s","update":{"sessionUpdate":"tool_call_update","toolCallId":"call-1","status":"in_progress","kind":"other","title":"manos_esperar","locations":[],"rawInput":{"segundos":0.1}}}}"#,
        r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s","update":{"sessionUpdate":"tool_call_update","toolCallId":"call-1","status":"completed","locations":[],"content":[{"type":"content","content":{"type":"text","text":"Esperé 0.1 s."}}],"rawOutput":{"metadata":{"truncated":false}}}}}"#,
        r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s","update":{"sessionUpdate":"agent_message_chunk","messageId":"msg_2","content":{"type":"text","text":"listo"}}}}"#,
        r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s","update":{"sessionUpdate":"usage_update","used":5797,"size":200000}}}"#,
    ];

    #[test]
    fn mensajes_jsonrpc() {
        assert_eq!(
            leer(r#"{"jsonrpc":"2.0","id":3,"result":{"stopReason":"end_turn"}}"#),
            Some(Entrante::Respuesta { id: 3, resultado: Ok(json!({"stopReason": "end_turn"})) })
        );
        let error = r#"{"jsonrpc":"2.0","id":4,"error":{"code":-32603,"message":"Internal error: Free usage limit reached. Connect a provider","data":{}}}"#;
        assert_eq!(
            leer(error),
            Some(Entrante::Respuesta { id: 4, resultado: Err("Free usage limit reached. Connect a provider".into()) })
        );
        assert!(matches!(leer(TURNO_OPENCODE[0]), Some(Entrante::Aviso { metodo, .. }) if metodo == "session/update"));
        let pide = r#"{"jsonrpc":"2.0","id":"p1","method":"fs/read_text_file","params":{"path":"C:/x"}}"#;
        assert!(matches!(leer(pide), Some(Entrante::Peticion { id, metodo, .. }) if id == json!("p1") && metodo == "fs/read_text_file"));
        assert_eq!(leer("no es json"), None);
        let p: Value = serde_json::from_str(peticion(7, "session/prompt", json!({"a": 1})).trim()).unwrap();
        assert_eq!((p["id"].as_u64(), p["method"].as_str()), (Some(7), Some("session/prompt")));
        assert!(peticion(1, "x", json!({})).ends_with('\n'));
        let e: Value = serde_json::from_str(respuesta_error(&json!(9), -32601, "no permitido").trim()).unwrap();
        assert_eq!(e["error"]["message"], "no permitido");
        assert!(aviso("session/cancel", json!({"sessionId": "s"})).contains("\"method\":\"session/cancel\""));
    }

    #[test]
    fn crear_avisa_que_va_para_largo() {
        let u = |n: &str| json!({"sessionUpdate":"tool_call","toolCallId":"a","name":n,"status":"pending","rawInput":{}});
        for n in ["manos_crear", "manos_cambiar_creacion"] {
            assert_eq!(Turno::nuevo().actualizar(&u(n)), vec![EventoCerebro::EscribeLargo]);
        }
        assert_eq!(Turno::nuevo().actualizar(&u("manos_esperar")), vec![]);
    }

    #[test]
    fn turno_con_herramienta_como_claude_code() {
        let mut t = Turno::nuevo();
        let mut eventos = actualizar_todo(&mut t, TURNO_OPENCODE);
        eventos.extend(t.terminar(Ok(&json!({"stopReason": "end_turn"})), 1.2));
        assert_eq!(
            eventos,
            vec![
                EventoCerebro::Usa { herramienta: "mcp__manos__esperar".into(), entrada: json!({"segundos": 0.1}) },
                EventoCerebro::Resultado { error: false, texto: "Esperé 0.1 s.".into() },
                EventoCerebro::Dice("listo".into()),
                EventoCerebro::Termino { respuesta: "listo".into(), error: false, segundos: 1.2, turnos: 2 },
            ]
        );
        // Lo mismo que el núcleo recibe hoy de Claude Code para ese turno (menos `Listo`, que manda el adaptador).
        let claude = [
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"mcp__manos__esperar","input":{"segundos":0.1}}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":[{"type":"text","text":"Esperé 0.1 s."}]}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"listo"}]}}"#,
            r#"{"type":"result","subtype":"success","is_error":false,"result":"listo","duration_ms":1200,"num_turns":2}"#,
        ];
        let de_claude: Vec<_> = claude.iter().flat_map(|l| traductor::traducir(l)).collect();
        assert_eq!(eventos, de_claude);
    }

    #[test]
    fn texto_en_trozos_y_antes_de_la_herramienta() {
        let u = |v: Value| v;
        let mut t = Turno::nuevo();
        let mut e = Vec::new();
        e.extend(t.actualizar(&u(json!({"sessionUpdate":"agent_message_chunk","messageId":"m1","content":{"type":"text","text":"Voy a abrir "}}))));
        e.extend(t.actualizar(&u(json!({"sessionUpdate":"agent_message_chunk","messageId":"m1","content":{"type":"text","text":"YouTube."}}))));
        assert!(e.is_empty(), "el mensaje aún no está completo");
        e.extend(t.actualizar(&u(json!({"sessionUpdate":"tool_call","toolCallId":"a","name":"manos_hacer_pasos","status":"pending","rawInput":{}}))));
        e.extend(t.actualizar(&u(json!({"sessionUpdate":"tool_call_update","toolCallId":"a","status":"in_progress",
            "rawInput":{"pasos":[{"accion":"abrir","valor":"youtube.com"}],"al_terminar":"Listo."}}))));
        e.extend(t.actualizar(&u(json!({"sessionUpdate":"tool_call_update","toolCallId":"a","status":"completed",
            "content":[{"type":"content","content":{"type":"text","text":"Hecho: 1 pasos en 0,4 s."}}]}))));
        e.extend(t.terminar(Ok(&json!({"stopReason":"end_turn"})), 2.0));
        assert_eq!(e[0], EventoCerebro::Dice("Voy a abrir YouTube.".into()));
        assert!(matches!(&e[1], EventoCerebro::Usa { herramienta, entrada }
            if herramienta == "mcp__manos__hacer_pasos" && entrada["al_terminar"] == "Listo."));
        assert_eq!(e[2], EventoCerebro::Resultado { error: false, texto: "Hecho: 1 pasos en 0,4 s.".into() });
        // Terminó sin decir nada tras la herramienta: como Claude Code, la respuesta va vacía (ya se dijo al_terminar).
        assert_eq!(e[3], EventoCerebro::Termino { respuesta: String::new(), error: false, segundos: 2.0, turnos: 1 });
    }

    #[test]
    fn mensajes_distintos_y_fallos() {
        let mut t = Turno::nuevo();
        let mut e = t.actualizar(&json!({"sessionUpdate":"agent_message_chunk","messageId":"m1","content":{"type":"text","text":"Uno."}}));
        e.extend(t.actualizar(&json!({"sessionUpdate":"agent_message_chunk","messageId":"m2","content":{"type":"text","text":"Dos."}})));
        assert_eq!(e, vec![EventoCerebro::Dice("Uno.".into())]);
        // Una herramienta que falla (sin `in_progress`): se anuncia y se cuenta el error.
        let f = t.actualizar(&json!({"sessionUpdate":"tool_call_update","toolCallId":"r","status":"failed","title":"read",
            "rawInput":{"path":"C:/x"},"rawOutput":{"error":"Permission denied: external_directory"}}));
        assert_eq!(
            f,
            vec![
                EventoCerebro::Dice("Dos.".into()),
                EventoCerebro::Usa { herramienta: "read".into(), entrada: json!({"path": "C:/x"}) },
                EventoCerebro::Resultado { error: true, texto: "Permission denied: external_directory".into() },
            ]
        );
        let fin = t.terminar(Err("Free usage limit reached."), 0.3);
        assert_eq!(fin, vec![EventoCerebro::Termino { respuesta: "Free usage limit reached.".into(), error: true, segundos: 0.3, turnos: 1 }]);
        let frenado = Turno::nuevo().terminar(Ok(&json!({"stopReason": "cancelled"})), 0.1);
        assert!(matches!(&frenado[0], EventoCerebro::Termino { error: true, respuesta, .. } if respuesta.is_empty()));
        // Cortó sin decir nada: el motivo, no un fallo en blanco (21-12, Paint colgado).
        let cortado = Turno::nuevo().terminar(Ok(&json!({"stopReason": "max_turn_requests"})), 90.0);
        assert!(matches!(&cortado[0], EventoCerebro::Termino { error: true, respuesta, .. } if respuesta.contains("límite de pasos")));
    }

    #[test]
    fn nombres_canonicos() {
        assert_eq!(canonico("manos_ver_pantalla"), "mcp__manos__ver_pantalla");
        assert_eq!(canonico("manos__abrir"), "mcp__manos__abrir");
        assert_eq!(canonico("manos.abrir"), "mcp__manos__abrir");
        assert_eq!(canonico("abrir (manos MCP Server)"), "mcp__manos__abrir");
        assert_eq!(canonico("mcp__manos__clic"), "mcp__manos__clic");
        assert_eq!(canonico("read"), "read");
        assert_eq!(nombre_de(&json!({"title":"Abrir YouTube","_meta":{"claudeCode":{"toolName":"mcp__manos__abrir"}}})), "mcp__manos__abrir");
        assert_eq!(nombre_de(&json!({"title":"manos_teclas"})), "mcp__manos__teclas");
    }

    #[test]
    fn permisos_solo_para_las_manos() {
        let opciones = json!([
            {"optionId":"si","name":"Allow","kind":"allow_once"},
            {"optionId":"siempre","name":"Always","kind":"allow_always"},
            {"optionId":"no","name":"Reject","kind":"reject_once"}
        ]);
        let manos = json!({"toolCall":{"toolCallId":"1","title":"manos_clic"},"options":opciones});
        assert_eq!(decidir_permiso(&manos), json!({"outcome":{"outcome":"selected","optionId":"si"}}));
        let consola = json!({"toolCall":{"toolCallId":"2","title":"shell","kind":"execute"},"options":opciones});
        assert_eq!(decidir_permiso(&consola), json!({"outcome":{"outcome":"selected","optionId":"no"}}));
        let sin_rechazo = json!({"toolCall":{"title":"webfetch"},"options":[{"optionId":"si","kind":"allow_once"}]});
        assert_eq!(decidir_permiso(&sin_rechazo), json!({"outcome":{"outcome":"cancelled"}}));
    }

    fn captura() -> Captura {
        Captura { jpeg: vec![0xFF, 0xD8, 0xFF], ancho: 1366, alto: 768, ventana_activa: "Chrome".into() }
    }

    #[test]
    fn orden_con_captura_igual_que_claude_code() {
        let pedido = Pedido { texto: "pon música".into(), captura: Some(captura()) };
        let b = bloques(&pedido, None, true);
        assert_eq!(b.len(), 3);
        assert_eq!(b[1], json!({"type":"image","mimeType":"image/jpeg","data":"/9j/"}));
        assert_eq!(b[2]["text"], "pon música");
        // El texto del marco, idéntico al que recibe Claude Code.
        let linea: Value = serde_json::from_str(mensaje::linea(&pedido, "u").trim()).unwrap();
        assert_eq!(b[0]["text"], linea["message"]["content"][0]["text"]);
    }

    #[test]
    fn modelo_sin_imagenes_e_instrucciones_de_agente_generico() {
        let pedido = Pedido { texto: "abre Paint".into(), captura: Some(captura()) };
        let b = bloques(&pedido, None, false);
        assert_eq!(b.len(), 2, "sin imagen");
        assert!(b.iter().all(|x| x["type"] == "text"));
        assert!(b[0]["text"].as_str().unwrap().contains("Marco 1366×768") || b[0]["text"].as_str().unwrap().contains("marco 1366×768"));
        assert!(b[0]["text"].as_str().unwrap().contains("«Chrome»"));
        let g = bloques(&Pedido { texto: "hola".into(), captura: None }, Some("Eres flexDive."), true);
        assert_eq!(g.len(), 2);
        assert!(g[0]["text"].as_str().unwrap().ends_with("Eres flexDive."));
        assert_eq!(g[1]["text"], "hola");
        assert!(es_error_de_imagen("This model does not support image input"));
        assert!(es_error_de_imagen("Invalid content type: image_url is only supported by vision models"));
        assert!(!es_error_de_imagen("Free usage limit reached."));
    }

    #[test]
    fn modelos_y_esfuerzo() {
        let sesion = json!({"configOptions":[
            {"id":"model","category":"model","currentValue":"opencode/big-pickle","options":[
                {"value":"opencode/big-pickle"},{"value":"opencode/deepseek-v4.1-flash-free"},{"value":"opencode/hy4-flash-free"}]},
            {"id":"mode","category":"mode","currentValue":"flexdive","options":[{"value":"flexdive"}]}]});
        let m = modelos_de(&sesion);
        assert_eq!(m.len(), 3);
        assert_eq!(valor_actual(opcion(&sesion["configOptions"], "mode").unwrap()).as_deref(), Some("flexdive"));
        assert_eq!(elegir_modelo(&m, "opencode/deepseek-v4.1-flash-free"), Some(("opencode/deepseek-v4.1-flash-free".into(), None)));
        assert_eq!(elegir_modelo(&m, "deepseek-v4.1-flash-free#low"), Some(("opencode/deepseek-v4.1-flash-free".into(), Some("low".into()))));
        assert_eq!(elegir_modelo(&m, "hy4"), Some(("opencode/hy4-flash-free".into(), None)));
        assert_eq!(elegir_modelo(&m, "free"), None, "ambiguo");
        let otros = json!({"models":{"currentModelId":"a","availableModels":[{"modelId":"a","name":"A"},{"modelId":"b","name":"B"}]}});
        assert_eq!(modelos_de(&otros), vec!["a".to_string(), "b".to_string()]);
        let e = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(elegir_esfuerzo(&e(&["low", "high", "max", "default"]), None).as_deref(), Some("low"));
        assert_eq!(elegir_esfuerzo(&e(&["none", "minimal", "low", "high"]), None).as_deref(), Some("low"));
        assert_eq!(elegir_esfuerzo(&e(&["none", "minimal", "high"]), None).as_deref(), Some("minimal"));
        assert_eq!(elegir_esfuerzo(&e(&["none", "high", "default"]), None), None, "apagarlo solo si se pide");
        assert_eq!(elegir_esfuerzo(&e(&["none", "high"]), Some("none")).as_deref(), Some("none"));
        assert_eq!(elegir_esfuerzo(&e(&["low", "high"]), Some("high")).as_deref(), Some("high"));
        assert_eq!(elegir_esfuerzo(&e(&["default", "high"]), None), None);
    }

    #[test]
    fn catalogo_de_imagenes_de_opencode() {
        let lista = json!({"location":{},"data":[
            {"id":"big-pickle","providerID":"opencode","capabilities":{"tools":true,"input":["text"]}},
            {"id":"deepseek-v4.1-flash-free","providerID":"opencode","capabilities":{"input":["text","image"]}},
            {"id":"sin-datos","providerID":"opencode","capabilities":{}}]});
        assert_eq!(modelos_sin_imagen(&lista), vec!["opencode/big-pickle".to_string()]);
    }

    /// El catálogo real de OpenCode (21-12), recortado a los campos que se leen.
    const CATALOGO_OPENCODE: &str = r#"{"location":{"directory":"D:\\pruebas\\opencode"},"data":[
{"id":"big-pickle","providerID":"opencode","type":"chat","name":"Big Pickle","capabilities":{"tools":true,"input":["text"],"output":["text"]},"variants":[],"time":{"released":1760659200000},"cost":[{"input":0,"output":0}],"status":"active","enabled":true,"limit":{"context":200000,"input":160000,"output":32000}},
{"id":"deepseek-v4.1-flash-free","providerID":"opencode","type":"chat","name":"DeepSeek V4.1 Flash 1214 Free","capabilities":{"tools":true,"input":["text","image"],"output":["text"]},"variants":[{"id":"low","settings":{"reasoningEffort":"low"}},{"id":"high"},{"id":"max"}],"time":{"released":1797206400000},"cost":[{"input":0,"output":0}],"status":"active","enabled":true,"limit":{"context":200000,"output":32000}},
{"id":"muse-ember-1.1-free","providerID":"opencode","type":"chat","name":"Muse Ember 1.1 Free","capabilities":{"tools":true,"input":["text","image","video","pdf"]},"variants":[{"id":"minimal"},{"id":"low"},{"id":"medium"},{"id":"high"}],"time":{"released":1796688000000},"cost":[{"input":0,"output":0}],"status":"active","enabled":true,"limit":{"context":1048576}},
{"id":"subq-savant-1.4-free","providerID":"opencode","type":"chat","name":"SubQ Savant 1.4 Free","capabilities":{"tools":true,"input":["text","image","pdf"]},"variants":["low","high","max"],"time":{"released":1796342400000},"cost":[{"input":0,"output":0}],"status":"beta","enabled":true,"limit":{"context":4194304}},
{"id":"flint-v1.1-free","providerID":"opencode","type":"chat","name":"Flint 1.1 Free","capabilities":{"tools":true,"input":["text"]},"variants":[],"time":{"released":1796169600000},"cost":[{"input":0,"output":0}],"status":"active","enabled":true,"limit":{"context":262144}},
{"id":"hy4-flash-free","providerID":"opencode","type":"chat","name":"Hy4 flash Free","capabilities":{"tools":true,"input":["text","image"]},"variants":[{"id":"none"},{"id":"high"}],"time":{"released":1794787200000},"cost":[{"input":0,"output":0}],"status":"active","enabled":true,"limit":{"context":1048576}},
{"id":"iceman-free","providerID":"opencode","type":"chat","name":"Iceman Free","capabilities":{"tools":true,"input":["text"]},"variants":[],"time":{"released":1793923200000},"cost":[{"input":0,"output":0}],"status":"active","enabled":true,"limit":{"context":262144}},
{"id":"nemotron-3.5-super-vl-free","providerID":"opencode","type":"chat","name":"Nemotron 3.5 Super VL Free","capabilities":{"tools":true,"input":["text","image"]},"variants":[{"id":"none"},{"id":"minimal"},{"id":"low"},{"id":"medium"}],"time":{"released":1792022400000},"cost":[{"input":0,"output":0}],"status":"active","enabled":true,"limit":{"context":1048576}},
{"id":"mimo-v2.6-flash-free","providerID":"opencode","type":"chat","name":"MiMo-V2.6-Flash Free","capabilities":{"tools":true,"input":["text","image","audio","video"]},"variants":[],"time":{"released":1790035200000},"cost":[{"input":0,"output":0}],"status":"active","enabled":true,"limit":{"context":200000}},
{"id":"nemotron-3.5-lightning-free","providerID":"opencode","type":"chat","name":"Nemotron 3.5 Lightning Free","capabilities":{"tools":true,"input":["text"]},"variants":[],"time":{"released":1786406400000},"cost":[{"input":0,"output":0}],"status":"active","enabled":true,"limit":{"context":262144}},
{"id":"apagado","providerID":"opencode","name":"Apagado","enabled":false}]}"#;

    #[test]
    fn catalogo_completo_de_opencode() {
        use std::collections::HashMap;

        use nucleo::modelos::recomendado;

        let v: Value = serde_json::from_str(CATALOGO_OPENCODE).unwrap();
        let l = modelos_de_catalogo(&v);
        assert_eq!(l.len(), 10, "el apagado no se ofrece");
        let buscar = |id: &str| l.iter().find(|m| m.id == id).unwrap();
        let d = buscar("opencode/deepseek-v4.1-flash-free");
        assert_eq!(d.nombre, "DeepSeek V4.1 Flash 1214 Free");
        assert_eq!((d.herramientas, d.imagenes, d.razona), (Some(true), Some(true), Some(true)));
        assert_eq!((d.costo_entrada, d.costo_salida, d.contexto, d.lanzado_ms), (Some(0.0), Some(0.0), Some(200_000), Some(1_797_206_400_000)));
        assert!(!d.beta);
        let b = buscar("opencode/big-pickle");
        assert_eq!((b.imagenes, b.razona), (Some(false), Some(false)));
        assert!(buscar("opencode/subq-savant-1.4-free").beta, "estado beta");
        assert_eq!(buscar("opencode/subq-savant-1.4-free").razona, Some(true), "variantes en texto");
        assert_eq!(buscar("opencode/hy4-flash-free").razona, Some(true), "«none» y «high»");
        // Caso a: con medidas y sin ellas, DeepSeek Flash.
        let medidos = HashMap::from([("opencode/deepseek-v4.1-flash-free".to_string(), 0.83), ("opencode/big-pickle".to_string(), 2.62)]);
        assert_eq!(recomendado(&l, &medidos).as_deref(), Some("opencode/deepseek-v4.1-flash-free"));
        assert_eq!(recomendado(&l, &HashMap::new()).as_deref(), Some("opencode/deepseek-v4.1-flash-free"));
        // También sin el sobre `data`, y con variantes como objeto.
        let suelto = json!([{"id":"x","providerID":"p","variants":{"low":{},"high":{}},"cost":{"input":1.5,"output":"6"}}]);
        let x = &modelos_de_catalogo(&suelto)[0];
        assert_eq!((x.id.as_str(), x.nombre.as_str(), x.razona, x.costo_salida, x.imagenes), ("p/x", "p/x", Some(true), Some(6.0), None));
        assert!(modelos_de_catalogo(&json!({"data":[{"id":"sin-proveedor"}]})).is_empty());
    }

    #[test]
    fn capacidades_del_agente() {
        let init = json!({"protocolVersion":1,"agentCapabilities":{"loadSession":true,"promptCapabilities":{"image":true},
            "sessionCapabilities":{"resume":{},"close":{}}},"_meta":{"steering":{"supported":true}}});
        assert!(admite_steering(&init) && admite_imagenes(&init));
        assert_eq!(como_retomar(&init), Some("session/resume"));
        let pobre = json!({"agentCapabilities":{"loadSession":true}});
        assert!(!admite_steering(&pobre) && !admite_imagenes(&pobre));
        assert_eq!(como_retomar(&pobre), Some("session/load"));
        assert!(inyectado(&json!({"outcome":"injected"})));
        assert!(!inyectado(&json!({"outcome":"promptRequired","reason":"noRunningTurn"})));
    }

    #[test]
    fn opencode_afinado() {
        let c = config_opencode("Eres flexDive.", None, Path::new(r"C:\m\manos.exe"), Path::new(r"C:\r.txt"));
        assert_eq!(c["default_agent"], AGENTE_OPENCODE);
        let agente = &c["agents"][AGENTE_OPENCODE];
        assert_eq!(agente["mode"], "primary");
        assert_eq!(agente["system"], "Eres flexDive.", "sus instrucciones sustituyen el prompt de programador");
        for a in ["build", "plan", "general", "explore"] {
            assert_eq!(c["agents"][a]["disabled"], true);
        }
        let manos = &c["mcp"]["servers"]["manos"];
        assert_eq!(manos["codemode"], false, "todas las herramientas a la vista");
        assert_eq!(manos["command"][0], r"C:\m\manos.exe");
        assert_eq!(manos["environment"]["MANOS_REGISTRO"], r"C:\r.txt");
        for p in [&c["permissions"], &agente["permissions"]] {
            let p = p.as_array().unwrap();
            assert_eq!(p[0], json!({"action":"*","resource":"*","effect":"deny"}), "primero, nada");
            assert!(p.contains(&json!({"action":"read","resource":"*","effect":"allow"})), "OpenCode Zen gratis lo exige");
            assert_eq!(p.last().unwrap(), &json!({"action":"manos_*","resource":"*","effect":"allow"}));
        }
        let env = entorno_opencode(Path::new(r"C:\cd\opencode"));
        assert!(env.contains(&("OPENCODE_CONFIG_DIR".into(), r"C:\cd\opencode".into())));
        assert!(env.iter().any(|(k, _)| k == "OPENCODE_DISABLE_CLAUDE_CODE"));
        assert!(env.iter().any(|(k, _)| k == "OPENCODE_DISABLE_PROJECT_CONFIG"));
        let s = servidor_manos(Path::new(r"C:\m\manos.exe"), Path::new(r"C:\r.txt"));
        assert_eq!(s["env"][0], json!({"name":"MANOS_REGISTRO","value":r"C:\r.txt"}));
        assert!(config_opencode_catalogo().get("mcp").is_none());
    }
}
