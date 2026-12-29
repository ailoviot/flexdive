//! Cliente MCP por stdio para las manos (`manos.exe`): JSON-RPC 2.0, un mensaje por línea.
//!
//! Lo usan los cerebros que llevan su propio ciclo de herramientas (el adaptador por API): arranca las manos sin
//! ventana y atadas a flexDive, saluda (`initialize`), pide la lista de herramientas y las llama. Varias llamadas
//! pueden esperar a la vez; una llamada se puede abandonar (freno) sin esperar su respuesta.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};

use crate::http::Cortado;
use plataforma::procesos::{Consola, atar_a_flexdive};

/// Versión del protocolo MCP con la que se saluda (rmcp 3.16 la acepta con `initialize`).
pub const VERSION_PROTOCOLO: &str = "2025-06-18";

/// Una herramienta tal como la ofrecen las manos.
#[derive(Clone, Debug, PartialEq)]
pub struct Herramienta {
    pub nombre: String,
    pub descripcion: String,
    /// El esquema JSON de sus argumentos (`inputSchema`).
    pub esquema: Value,
}

/// Una imagen devuelta por una herramienta (base64, sin el prefijo `data:`).
#[derive(Clone, Debug, PartialEq)]
pub struct Imagen {
    pub tipo: String,
    pub datos: String,
}

/// Lo que devolvió una herramienta.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Respuesta {
    pub error: bool,
    pub textos: Vec<String>,
    pub imagenes: Vec<Imagen>,
}

impl Respuesta {
    pub fn de_texto(texto: impl Into<String>, error: bool) -> Respuesta {
        Respuesta { error, textos: vec![texto.into()], imagenes: vec![] }
    }

    /// Sus textos unidos con un espacio (igual que el traductor de Claude Code).
    pub fn texto(&self) -> String {
        self.textos.join(" ")
    }

    /// Lee el `result` de `tools/call`.
    pub fn de_resultado(r: &Value) -> Respuesta {
        let mut s = Respuesta { error: r.get("isError").and_then(Value::as_bool).unwrap_or(false), ..Default::default() };
        for c in r.get("content").and_then(Value::as_array).into_iter().flatten() {
            match c.get("type").and_then(Value::as_str) {
                Some("text") => s.textos.push(c.get("text").and_then(Value::as_str).unwrap_or("").to_string()),
                Some("image") => s.imagenes.push(Imagen {
                    tipo: c.get("mimeType").and_then(Value::as_str).unwrap_or("image/jpeg").to_string(),
                    datos: c.get("data").and_then(Value::as_str).unwrap_or("").to_string(),
                }),
                _ => {}
            }
        }
        s
    }
}

/// Lo que el cerebro necesita de las manos (así las pruebas pueden usar unas de mentira).
pub trait ManosMcp: Send + Sync {
    fn herramientas(&self) -> Result<Vec<Herramienta>>;
    /// Las instrucciones que dan las manos al saludar.
    fn instrucciones(&self) -> String;
    /// Llama a una herramienta; vuelve con `Cortado` en cuanto `cortado` se activa (sin esperar la respuesta).
    fn llamar(&self, nombre: &str, argumentos: Value, cortado: &AtomicBool) -> Result<Respuesta>;
    fn viva(&self) -> bool;
    /// Las apaga (si son un proceso).
    fn cerrar(&self) {}
}

type Pendientes = Arc<Mutex<HashMap<u64, Sender<Value>>>>;

/// Las manos arrancadas y conectadas.
pub struct ClienteMcp {
    hijo: Mutex<Child>,
    entrada: Arc<Mutex<ChildStdin>>,
    pendientes: Pendientes,
    siguiente: AtomicU64,
    viva: Arc<AtomicBool>,
    instrucciones: String,
    errores: Arc<Mutex<String>>,
    lista: Mutex<Option<Vec<Herramienta>>>,
}

fn escribir(entrada: &Mutex<ChildStdin>, mensaje: &Value) -> Result<()> {
    let mut linea = mensaje.to_string();
    linea.push('\n');
    let mut e = entrada.lock().map_err(|_| anyhow!("entrada de las manos bloqueada"))?;
    e.write_all(linea.as_bytes()).and_then(|_| e.flush()).context("las manos no reciben")
}

impl ClienteMcp {
    /// Arranca las manos (sin ventana, atadas a flexDive) y las saluda. `carpeta`: su carpeta de trabajo.
    pub fn arrancar(manos: &Path, registro: &Path, carpeta: Option<&Path>) -> Result<ClienteMcp> {
        if !manos.exists() {
            bail!("no encuentro las manos en {}", manos.display());
        }
        let mut c = Command::new(manos);
        c.env("MANOS_REGISTRO", registro)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .sin_ventana();
        if let Some(d) = carpeta.filter(|d| std::fs::create_dir_all(d).is_ok()) {
            c.current_dir(d);
        }
        let mut hijo = c.spawn().context("no pude arrancar las manos")?;
        atar_a_flexdive(&hijo);
        let entrada = Arc::new(Mutex::new(hijo.stdin.take().context("las manos sin entrada")?));
        let salida = hijo.stdout.take().context("las manos sin salida")?;
        let mut err = hijo.stderr.take().context("las manos sin salida de errores")?;
        let pendientes: Pendientes = Arc::default();
        let viva = Arc::new(AtomicBool::new(true));
        let errores = Arc::new(Mutex::new(String::new()));

        let e2 = errores.clone();
        thread::spawn(move || {
            let mut trozo = [0u8; 4096];
            while let Ok(n) = err.read(&mut trozo) {
                if n == 0 {
                    break;
                }
                if let Ok(mut t) = e2.lock() {
                    t.push_str(&String::from_utf8_lossy(&trozo[..n]));
                    // Solo lo último: basta para explicar un cierre.
                    if t.len() > 8_192 {
                        let corte = t.len() - 4_096;
                        let corte = (corte..t.len()).find(|i| t.is_char_boundary(*i)).unwrap_or(t.len());
                        t.drain(..corte);
                    }
                }
            }
        });

        let (p2, v2, ent2) = (pendientes.clone(), viva.clone(), entrada.clone());
        thread::spawn(move || {
            for linea in BufReader::new(salida).lines() {
                let Ok(linea) = linea else { break };
                let Ok(v) = serde_json::from_str::<Value>(linea.trim()) else { continue };
                let metodo = v.get("method").and_then(Value::as_str);
                match (metodo, v.get("id")) {
                    // Una respuesta a lo que pedimos.
                    (None, Some(id)) => {
                        if let Some(id) = id.as_u64() {
                            let quien = p2.lock().ok().and_then(|mut p| p.remove(&id));
                            if let Some(tx) = quien {
                                let _ = tx.send(v);
                            }
                        }
                    }
                    // Las manos nos piden algo: solo se contesta el «ping».
                    (Some(m), Some(id)) => {
                        let r = if m == "ping" {
                            json!({ "jsonrpc": "2.0", "id": id, "result": {} })
                        } else {
                            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": "no disponible" } })
                        };
                        let _ = escribir(&ent2, &r);
                    }
                    // Avisos (registro, progreso): no hacen falta.
                    _ => {}
                }
            }
            v2.store(false, Ordering::SeqCst);
            // Quien esperaba una respuesta se entera de que ya no llegará.
            if let Ok(mut p) = p2.lock() {
                p.clear();
            }
        });

        let mut cliente = ClienteMcp {
            hijo: Mutex::new(hijo),
            entrada,
            pendientes,
            siguiente: AtomicU64::new(1),
            viva,
            instrucciones: String::new(),
            errores,
            lista: Mutex::new(None),
        };
        let nunca = AtomicBool::new(false);
        let saludo = cliente.pedir(
            "initialize",
            json!({
                "protocolVersion": VERSION_PROTOCOLO,
                "capabilities": {},
                "clientInfo": { "name": "flexdive", "version": env!("CARGO_PKG_VERSION") },
            }),
            &nunca,
            Some(Duration::from_secs(15)),
        );
        let saludo = match saludo {
            Ok(s) => s,
            Err(e) => {
                cliente.cerrar();
                return Err(e.context("las manos no respondieron al saludo"));
            }
        };
        let r = saludo.get("result").cloned().unwrap_or(Value::Null);
        if r.is_null() {
            cliente.cerrar();
            bail!("las manos rechazaron el saludo: {}", saludo.get("error").cloned().unwrap_or_default());
        }
        cliente.instrucciones = r.get("instructions").and_then(Value::as_str).unwrap_or("").to_string();
        escribir(&cliente.entrada, &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))?;
        Ok(cliente)
    }

    /// Manda un pedido y espera su respuesta (el mensaje JSON-RPC entero).
    fn pedir(&self, metodo: &str, params: Value, cortado: &AtomicBool, limite: Option<Duration>) -> Result<Value> {
        let id = self.siguiente.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = mpsc::channel();
        self.pendientes.lock().map_err(|_| anyhow!("manos bloqueadas"))?.insert(id, tx);
        let quitar = || {
            if let Ok(mut p) = self.pendientes.lock() {
                p.remove(&id);
            }
        };
        if let Err(e) = escribir(&self.entrada, &json!({ "jsonrpc": "2.0", "id": id, "method": metodo, "params": params })) {
            quitar();
            return Err(e.context(self.motivo_de_cierre()));
        }
        let inicio = Instant::now();
        loop {
            match rx.recv_timeout(Duration::from_millis(20)) {
                Ok(v) => return Ok(v),
                Err(RecvTimeoutError::Disconnected) => bail!("{}", self.motivo_de_cierre()),
                Err(RecvTimeoutError::Timeout) => {
                    if !self.viva.load(Ordering::SeqCst) {
                        quitar();
                        bail!("{}", self.motivo_de_cierre());
                    }
                }
            }
            if cortado.load(Ordering::SeqCst) {
                quitar();
                // Se le avisa a las manos; lo que estén haciendo en Windows no se puede deshacer.
                let aviso = json!({
                    "jsonrpc": "2.0",
                    "method": "notifications/cancelled",
                    "params": { "requestId": id, "reason": "la persona frenó" },
                });
                let _ = escribir(&self.entrada, &aviso);
                return Err(Cortado.into());
            }
            if limite.is_some_and(|l| inicio.elapsed() > l) {
                quitar();
                bail!("las manos no respondieron a «{metodo}» a tiempo");
            }
        }
    }

    fn motivo_de_cierre(&self) -> String {
        let errores = self.errores.lock().map(|t| t.trim().to_string()).unwrap_or_default();
        match errores.lines().last().filter(|l| !l.trim().is_empty()) {
            Some(l) => format!("las manos se cerraron: {}", l.trim()),
            None => "las manos se cerraron".to_string(),
        }
    }

    pub fn cerrar(&self) {
        self.viva.store(false, Ordering::SeqCst);
        if let Ok(mut h) = self.hijo.lock() {
            let _ = h.kill();
            let _ = h.wait();
        }
    }
}

impl ManosMcp for ClienteMcp {
    fn herramientas(&self) -> Result<Vec<Herramienta>> {
        if let Some(l) = self.lista.lock().ok().and_then(|l| l.clone()) {
            return Ok(l);
        }
        let nunca = AtomicBool::new(false);
        let mut lista = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..20 {
            let params = match &cursor {
                Some(c) => json!({ "cursor": c }),
                None => json!({}),
            };
            let v = self.pedir("tools/list", params, &nunca, Some(Duration::from_secs(15)))?;
            if let Some(e) = v.get("error") {
                bail!("las manos no dieron sus herramientas: {e}");
            }
            let r = v.get("result").cloned().unwrap_or_default();
            for t in r.get("tools").and_then(Value::as_array).into_iter().flatten() {
                lista.push(Herramienta {
                    nombre: t.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
                    descripcion: t.get("description").and_then(Value::as_str).unwrap_or("").to_string(),
                    esquema: t.get("inputSchema").cloned().unwrap_or_else(|| json!({ "type": "object" })),
                });
            }
            cursor = r.get("nextCursor").and_then(Value::as_str).filter(|c| !c.is_empty()).map(str::to_string);
            if cursor.is_none() {
                break;
            }
        }
        lista.retain(|h| !h.nombre.is_empty());
        if let Ok(mut l) = self.lista.lock() {
            *l = Some(lista.clone());
        }
        Ok(lista)
    }

    fn instrucciones(&self) -> String {
        self.instrucciones.clone()
    }

    fn llamar(&self, nombre: &str, argumentos: Value, cortado: &AtomicBool) -> Result<Respuesta> {
        let v = self.pedir("tools/call", json!({ "name": nombre, "arguments": argumentos }), cortado, None)?;
        if let Some(e) = v.get("error") {
            // Un error del protocolo (argumentos que no encajan, herramienta desconocida): el modelo lo ve y corrige.
            let m = e.get("message").and_then(Value::as_str).unwrap_or("error desconocido");
            return Ok(Respuesta::de_texto(format!("No se pudo: {m}"), true));
        }
        Ok(Respuesta::de_resultado(v.get("result").unwrap_or(&Value::Null)))
    }

    fn viva(&self) -> bool {
        self.viva.load(Ordering::SeqCst) && self.hijo.lock().map(|mut h| h.try_wait().ok().flatten().is_none()).unwrap_or(false)
    }

    fn cerrar(&self) {
        ClienteMcp::cerrar(self);
    }
}

impl Drop for ClienteMcp {
    fn drop(&mut self) {
        self.cerrar();
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lee_texto_imagen_y_error() {
        let r = json!({
            "content": [
                { "type": "text", "text": "Marco 1366×768" },
                { "type": "image", "data": "/9j/", "mimeType": "image/jpeg" },
                { "type": "text", "text": "Ventana activa" },
            ],
            "isError": false,
        });
        let s = Respuesta::de_resultado(&r);
        assert!(!s.error);
        assert_eq!(s.texto(), "Marco 1366×768 Ventana activa");
        assert_eq!(s.imagenes, vec![Imagen { tipo: "image/jpeg".into(), datos: "/9j/".into() }]);
        let e = Respuesta::de_resultado(&json!({ "content": [{ "type": "text", "text": "No se pudo" }], "isError": true }));
        assert!(e.error);
        assert_eq!(e.texto(), "No se pudo");
    }
}
