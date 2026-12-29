//! Adaptador ACP (Agent Client Protocol): cualquier agente que hable ACP por stdio (OpenCode con sus modelos,
//! Gemini CLI, Codex o Claude Code por sus adaptadores…) como cerebro, con las manos conectadas por MCP.
//!
//! Igual que `claude_code`: el proceso queda vivo con la sesión abierta y el modelo elegido, así cada orden
//! empieza al instante; frenar pide `session/cancel` y conserva la conversación; lo que dices mientras trabaja
//! entra por «steering» si el agente lo sabe recibir; los eventos son los mismos que da Claude Code.
//!
//! Con OpenCode, además, se afina solo para este proceso (tu configuración de OpenCode no se toca):
//! - su configuración en `<carpeta>/opencode/opencode.json` (`OPENCODE_CONFIG_DIR`): sin tus servidores MCP,
//!   complementos ni AGENTS.md, sin la de proyecto ni la de Claude Code (CLAUDE.md, habilidades);
//! - un agente primario propio cuyo prompt de sistema son las instrucciones de flexDive (sustituye el de
//!   programador de OpenCode);
//! - las manos declaradas ahí con `codemode: false`: el modelo ve TODAS sus herramientas directamente. Pasadas por
//!   ACP entran en «Code Mode» (solo ve `execute` y tiene que escribir código para llamarlas: más vueltas);
//! - ninguna herramienta de OpenCode salvo `read` dentro de su carpeta (los modelos gratis de OpenCode Zen la exigen);
//! - el razonamiento más bajo que el modelo permita (`effort` low, o el que se pida con «modelo#variante»).
//!
//! Imágenes: si el modelo no las ve (según el catálogo de OpenCode o porque el agente rechazó la orden por la
//! imagen), las órdenes van sin la captura, con el marco y la ventana activa en texto, y se recuerda.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use nucleo::EventoCerebro;
use serde_json::{Value, json};

use crate::acp_traductor::{self as t, Entrante, Turno};
use plataforma::procesos::{Consola, atar_a_flexdive, ejecutable};
use crate::{AlEvento, Cerebro, Pedido};

/// Cuánto se espera a que el agente se presente (OpenCode: ≈ 0,5 s).
const PRESENTARSE: Duration = Duration::from_secs(30);
/// Cuánto se espera a que abra la sesión con las manos y cambie el modelo (OpenCode: ≈ 1 s y ≈ 0,02 s).
const ARRANQUE: Duration = Duration::from_secs(60);
/// Cuánto se espera a que cierre su turno tras pedirle que frene.
const FRENO: Duration = Duration::from_millis(2_500);

pub struct Ajustes {
    /// El agente (para OpenCode, su `opencode.exe` real, no el `.cmd` de npm: ver `buscar_opencode`).
    pub ejecutable: PathBuf,
    /// Lo que hace que hable ACP por stdio (OpenCode: `acp`).
    pub argumentos: Vec<String>,
    /// Variables de entorno extra para el agente (por ejemplo, la clave de un proveedor).
    pub entorno: Vec<(String, String)>,
    /// Vacía: sin herramientas (la IA que dibuja solo escribe).
    pub manos: PathBuf,
    /// Archivo donde las manos anotan cada acción.
    pub registro: PathBuf,
    /// Carpeta de trabajo del agente: ahí quedan su configuración y su único directorio legible.
    pub carpeta: PathBuf,
    /// «proveedor/modelo», con «#variante» opcional (por ejemplo «opencode/deepseek-v4.1-flash-free#low»).
    pub modelo: Option<String>,
    /// Nivel de razonamiento si el modelo lo permite; por defecto el más bajo que no lo apaga del todo.
    pub esfuerzo: Option<String>,
    pub instrucciones: String,
    /// Las de quien trabaja aparte ([`Cerebro::aparte`]).
    pub aparte: Option<String>,
}

impl Ajustes {
    /// Lo habitual con OpenCode: `opencode acp`.
    pub fn opencode(ejecutable: PathBuf, manos: PathBuf, registro: PathBuf, carpeta: PathBuf, modelo: Option<String>, instrucciones: String) -> Ajustes {
        Ajustes { ejecutable, argumentos: vec!["acp".into()], entorno: Vec::new(), manos, registro, carpeta, modelo, esfuerzo: None, instrucciones, aparte: None }
    }

    fn es_opencode(&self) -> bool {
        self.ejecutable.file_stem().and_then(|s| s.to_str()).is_some_and(|s| s.to_lowercase().starts_with("opencode"))
    }
}

/// Busca OpenCode: el ejecutable real de la instalación con npm, la del instalador oficial o el PATH.
pub fn buscar_opencode() -> Option<PathBuf> {
    let npm = |d: &Path| d.join("node_modules").join("@opencode").join("cli").join("bin").join(ejecutable("opencode"));
    let mut candidatos = Vec::new();
    candidatos.extend(plataforma::procesos::carpeta_de_npm().map(|d| npm(&d)));
    candidatos.extend(std::env::home_dir().map(|casa| casa.join(".opencode").join("bin").join(ejecutable("opencode"))));
    if let Some(rutas) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&rutas) {
            candidatos.push(d.join(ejecutable("opencode")));
            // El `.cmd` de npm solo envuelve al ejecutable real (y abriría una consola).
            if d.join("opencode.cmd").exists() {
                candidatos.push(npm(&d));
            }
        }
    }
    candidatos.into_iter().find(|p| p.is_file())
}

/// Lo que escribe un programa, junto en un texto (en su hilo).
fn juntar(mut f: impl Read + Send + 'static, destino: Arc<Mutex<String>>) {
    thread::spawn(move || {
        let mut buf = [0u8; 4096];
        while let Ok(n) = f.read(&mut buf) {
            if n == 0 {
                break;
            }
            if let Ok(mut s) = destino.lock() {
                s.push_str(&String::from_utf8_lossy(&buf[..n]));
            }
        }
    });
}

/// Entrar con tu cuenta pegando un código (ver [`Acp::entrar_con_codigo`]). Si se suelta sin terminar, el programa
/// se cierra.
pub struct EntradaConCodigo {
    hijo: Child,
    entrada: Option<ChildStdin>,
    salida: Arc<Mutex<String>>,
}

impl EntradaConCodigo {
    /// Arranca, sin ventana, el programa que escribe el enlace y espera el código.
    pub(crate) fn lanzar(mut programa: Command) -> Result<EntradaConCodigo> {
        let mut hijo = programa.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).sin_ventana().spawn()?;
        atar_a_flexdive(&hijo);
        let salida = Arc::new(Mutex::new(String::new()));
        if let Some(o) = hijo.stdout.take() {
            juntar(o, salida.clone());
        }
        if let Some(e) = hijo.stderr.take() {
            juntar(e, salida.clone());
        }
        let entrada = hijo.stdin.take();
        Ok(EntradaConCodigo { hijo, entrada, salida })
    }

    /// El enlace que hay que abrir para entrar (espera a que el agente lo escriba).
    pub fn enlace(&mut self, limite: Duration) -> Result<String> {
        let fin = Instant::now() + limite;
        loop {
            if let Some(e) = self.salida.lock().ok().and_then(|s| t::primer_enlace(&s)) {
                return Ok(e);
            }
            if self.hijo.try_wait()?.is_some() || Instant::now() > fin {
                let dicho = self.salida.lock().map(|s| s.trim().to_string()).unwrap_or_default();
                bail!("el agente no dio el enlace para entrar{}", if dicho.is_empty() { String::new() } else { format!(": {dicho}") });
            }
            thread::sleep(Duration::from_millis(100));
        }
    }

    /// Le pasa el código (o la dirección de la página a la que llegaste) y espera a que termine de entrar.
    pub fn terminar(mut self, codigo: &str, limite: Duration) -> Result<()> {
        let antes = self.salida.lock().map(|s| s.len()).unwrap_or(0);
        {
            let e = self.entrada.as_mut().context("el agente ya no espera el código")?;
            e.write_all(format!("{}\n", codigo.trim()).as_bytes())?;
            e.flush()?;
        }
        let fin = Instant::now() + limite;
        loop {
            let nuevo = self.salida.lock().map(|s| s.get(antes..).unwrap_or("").to_string()).unwrap_or_default();
            let ultima = nuevo.lines().map(str::trim).filter(|l| !l.is_empty()).last().unwrap_or("").to_string();
            if let Some(estado) = self.hijo.try_wait()? {
                if estado.success() {
                    return Ok(());
                }
                bail!("no se pudo entrar{}", if ultima.is_empty() { String::new() } else { format!(": {ultima}") });
            }
            // Si vuelve a pedir el código o dice que falló, no se espera más.
            let l = nuevo.to_lowercase();
            if ["invalid", "error", "failed", "paste the"].iter().any(|p| l.contains(p)) {
                thread::sleep(Duration::from_millis(300));
                if self.hijo.try_wait()?.is_none() {
                    bail!("no se pudo entrar: {ultima}");
                }
                continue;
            }
            if Instant::now() > fin {
                bail!("el agente no terminó de entrar en {} s", limite.as_secs());
            }
            thread::sleep(Duration::from_millis(150));
        }
    }
}

impl Drop for EntradaConCodigo {
    fn drop(&mut self) {
        if self.hijo.try_wait().ok().flatten().is_none() {
            let _ = self.hijo.kill();
            let _ = self.hijo.wait();
        }
    }
}

/// Un turno en marcha: la petición `session/prompt` que lo cierra y lo que se va juntando.
struct TurnoVivo {
    id: u64,
    sesion: String,
    turno: Turno,
    inicio: Instant,
    modelo: String,
    /// La misma orden sin la captura, por si el modelo no acepta imágenes.
    sin_imagen: Option<Vec<Value>>,
}

/// Un turno de quien trabaja aparte.
struct TurnoAparte {
    id: u64,
    turno: Turno,
    inicio: Instant,
    oyente: AlEvento,
}

/// Lo que comparten la app y el hilo que lee la salida del agente.
#[derive(Default)]
struct Compartido {
    oyente: Mutex<Option<AlEvento>>,
    ocupado: AtomicBool,
    /// Se cerró a propósito (freno u olvido): no es un fallo.
    a_proposito: AtomicBool,
    errores: Mutex<String>,
    entrada: Mutex<Option<ChildStdin>>,
    siguiente: AtomicU64,
    esperas: Mutex<HashMap<u64, mpsc::Sender<Result<Value, String>>>>,
    turno: Mutex<Option<TurnoVivo>>,
    /// Los turnos de quienes trabajan aparte, por conversación.
    aparte: Mutex<HashMap<String, TurnoAparte>>,
    /// Las `configOptions` vigentes de la sesión (modelo, esfuerzo, modo).
    opciones: Mutex<Value>,
    /// Modelos que no ven imágenes (compartido con el adaptador: sobrevive a los reinicios).
    sin_imagen: Arc<Mutex<HashSet<String>>>,
}

impl Compartido {
    fn avisar(&self, e: EventoCerebro) {
        if let Ok(o) = self.oyente.lock() {
            if let Some(f) = o.as_ref() {
                f(e);
            }
        }
    }

    fn escribir(&self, linea: &str) -> std::io::Result<()> {
        let mut e = self.entrada.lock().map_err(|_| std::io::Error::other("entrada bloqueada"))?;
        let e = e.as_mut().ok_or_else(|| std::io::Error::other("sin entrada"))?;
        e.write_all(linea.as_bytes())?;
        e.flush()
    }

    fn nuevo_id(&self) -> u64 {
        self.siguiente.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Una petición y su respuesta (el hilo lector la entrega).
    fn llamar(&self, metodo: &str, params: Value, limite: Duration) -> Result<Value> {
        let id = self.nuevo_id();
        let (tx, rx) = mpsc::channel();
        if let Ok(mut e) = self.esperas.lock() {
            e.insert(id, tx);
        }
        self.escribir(&t::peticion(id, metodo, params)).with_context(|| format!("no pude pedirle {metodo} al agente"))?;
        match rx.recv_timeout(limite) {
            Ok(Ok(v)) => Ok(v),
            Ok(Err(m)) => bail!("{m}"),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Ok(mut e) = self.esperas.lock() {
                    e.remove(&id);
                }
                bail!("el agente no respondió a {metodo} en {} s", limite.as_secs())
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => bail!("el agente se cerró"),
        }
    }

    /// Llegó la respuesta a `session/prompt`: se cuenta el final, o se repite sin la imagen si fue por ella.
    fn fin_de_turno(&self, resultado: Result<Value, String>) {
        let Ok(mut guarda) = self.turno.lock() else { return };
        let Some(vivo) = guarda.as_mut() else { return };
        if let Err(m) = &resultado {
            if t::es_error_de_imagen(m) {
                if let Some(bloques) = vivo.sin_imagen.take() {
                    if let Ok(mut s) = self.sin_imagen.lock() {
                        s.insert(vivo.modelo.clone());
                    }
                    let id = self.nuevo_id();
                    vivo.id = id;
                    if self.escribir(&t::peticion(id, "session/prompt", json!({ "sessionId": vivo.sesion, "prompt": bloques }))).is_ok() {
                        return;
                    }
                }
            }
        }
        let Some(vivo) = guarda.take() else { return };
        drop(guarda);
        let segundos = vivo.inicio.elapsed().as_secs_f64();
        let eventos = vivo.turno.terminar(resultado.as_ref().map_err(String::as_str), segundos);
        for e in eventos {
            let fin = matches!(e, EventoCerebro::Termino { .. });
            self.avisar(e);
            if fin {
                // Primero se avisa y luego queda libre: quien vea «libre» sabe que el final ya va en camino.
                self.ocupado.store(false, Ordering::SeqCst);
            }
        }
    }
}

/// Lee la salida del agente hasta que se cierra.
fn leer_salida(c: Arc<Compartido>, salida: ChildStdout) {
    for linea in BufReader::new(salida).lines() {
        let Ok(linea) = linea else { break };
        match t::leer(&linea) {
            Some(Entrante::Respuesta { id, resultado }) => {
                if let Some(v) = c.aparte.lock().ok().and_then(|mut g| {
                    let sesion = g.iter().find(|(_, v)| v.id == id).map(|(s, _)| s.clone())?;
                    g.remove(&sesion)
                }) {
                    v.turno.terminar(resultado.as_ref().map_err(String::as_str), v.inicio.elapsed().as_secs_f64()).into_iter().for_each(&v.oyente);
                    continue;
                }
                let del_turno = c.turno.lock().map(|g| g.as_ref().is_some_and(|v| v.id == id)).unwrap_or(false);
                if del_turno {
                    c.fin_de_turno(resultado);
                } else if let Some(tx) = c.esperas.lock().ok().and_then(|mut e| e.remove(&id)) {
                    let _ = tx.send(resultado);
                }
            }
            Some(Entrante::Aviso { metodo, params }) if metodo == "session/update" => {
                let u = params.get("update").unwrap_or(&Value::Null);
                if u.get("sessionUpdate").and_then(Value::as_str) == Some("config_option_update") {
                    if let (Some(o), Ok(mut g)) = (u.get("configOptions"), c.opciones.lock()) {
                        *g = o.clone();
                    }
                }
                let sesion = params.get("sessionId").and_then(Value::as_str).unwrap_or("");
                if let Some(v) = c.aparte.lock().ok().as_mut().and_then(|g| g.get_mut(sesion)) {
                    let eventos = v.turno.actualizar(u);
                    if eventos.is_empty() {
                        (v.oyente)(t::senal(u));
                    }
                    eventos.into_iter().for_each(&v.oyente);
                    continue;
                }
                let eventos = match c.turno.lock() {
                    Ok(mut g) => match g.as_mut() {
                        Some(v) if v.sesion == sesion => {
                            let e = v.turno.actualizar(u);
                            // Piensa o escribe: que no lo den por mudo (DeepSeek piensa hasta 13 s antes de actuar).
                            if e.is_empty() { vec![t::senal(u)] } else { e }
                        }
                        _ => vec![],
                    },
                    Err(_) => vec![],
                };
                for e in eventos {
                    c.avisar(e);
                }
            }
            Some(Entrante::Peticion { id, metodo, params }) => {
                // Permisos: solo las manos, una vez. Archivos, consola y lo demás: no.
                let r = if metodo == "session/request_permission" {
                    t::respuesta(&id, t::decidir_permiso(&params))
                } else {
                    t::respuesta_error(&id, -32601, "no permitido")
                };
                let _ = c.escribir(&r);
            }
            _ => {}
        }
    }
    // Se cerró: nadie más va a responder.
    if let Ok(mut e) = c.esperas.lock() {
        e.clear();
    }
    let aparte = c.aparte.lock().map(|mut g| std::mem::take(&mut *g)).unwrap_or_default();
    for v in aparte.into_values() {
        (v.oyente)(EventoCerebro::Fallo(motivo_de_cierre(&c)));
    }
    let estaba = c.turno.lock().ok().and_then(|mut g| g.take()).is_some();
    if (c.ocupado.swap(false, Ordering::SeqCst) || estaba) && !c.a_proposito.load(Ordering::SeqCst) {
        thread::sleep(Duration::from_millis(150));
        c.avisar(EventoCerebro::Fallo(motivo_de_cierre(&c)));
    }
}

/// La última línea que el agente escribió en su salida de errores, si escribió algo.
fn ultimo_error(c: &Compartido) -> Option<String> {
    let errores = c.errores.lock().ok()?;
    errores.lines().rev().map(str::trim).find(|l| !l.is_empty()).map(str::to_string)
}

fn motivo_de_cierre(c: &Compartido) -> String {
    ultimo_error(c).unwrap_or_else(|| "el agente se cerró sin responder".to_string())
}

struct Proceso {
    hijo: Child,
    compartido: Arc<Compartido>,
    sesion: String,
    modelo: String,
    steering: bool,
    imagenes: bool,
    /// Para retomar la conversación tras un cierre (`session/resume` o `session/load`).
    retomar: Option<&'static str>,
    cerrar_sesion: bool,
    /// Ya recibió las instrucciones en esta sesión (agente genérico; en OpenCode van en su agente).
    instruido: bool,
    /// Los modelos que ofreció la sesión (id, nombre).
    lista: Vec<(String, String)>,
}

impl Proceso {
    fn vivo(&mut self) -> bool {
        self.hijo.try_wait().ok().flatten().is_none()
    }

    fn cerrar(mut self) {
        self.compartido.a_proposito.store(true, Ordering::SeqCst);
        // Al cerrarse el agente, su servidor y las manos pierden la conexión y terminan solos (comprobado).
        let _ = self.hijo.kill();
        let _ = self.hijo.wait();
    }
}

/// Un agente ACP. Quienes trabajan aparte usan su mismo proceso.
pub struct Acp(Arc<Interior>);

impl std::ops::Deref for Acp {
    type Target = Interior;
    fn deref(&self) -> &Interior {
        &self.0
    }
}

pub struct Interior {
    ajustes: Ajustes,
    proceso: Mutex<Option<Proceso>>,
    /// Conversación que se retoma al rearrancar tras un freno.
    ultima_sesion: Mutex<Option<String>>,
    sin_imagen: Arc<Mutex<HashSet<String>>>,
    /// Modelos que da el catálogo de OpenCode (por si aún no hay sesión).
    catalogo: Arc<Mutex<Vec<String>>>,
    catalogo_pedido: AtomicBool,
}

impl Acp {
    pub fn nuevo(ajustes: Ajustes) -> Acp {
        Acp(Arc::new(Interior {
            ajustes,
            proceso: Mutex::new(None),
            ultima_sesion: Mutex::new(None),
            sin_imagen: Arc::new(Mutex::new(HashSet::new())),
            catalogo: Arc::new(Mutex::new(Vec::new())),
            catalogo_pedido: AtomicBool::new(false),
        }))
    }
}

impl Interior {
    /// Los modelos que ofrece el agente («proveedor/modelo»), para elegir en la interfaz. Vacío hasta que arranca
    /// (`preparar`); con OpenCode, también desde su catálogo.
    pub fn modelos(&self) -> Vec<String> {
        let de_sesion = self
            .proceso
            .lock()
            .ok()
            .and_then(|p| p.as_ref().and_then(|pr| pr.compartido.opciones.lock().ok().map(|o| o.clone())))
            .and_then(|o| t::opcion(&o, "model").map(t::valores))
            .unwrap_or_default();
        if !de_sesion.is_empty() {
            return de_sesion;
        }
        self.catalogo.lock().map(|c| c.clone()).unwrap_or_default()
    }

    /// El modelo de la sesión abierta.
    pub fn modelo_actual(&self) -> Option<String> {
        self.proceso.lock().ok()?.as_ref().map(|p| p.modelo.clone()).filter(|m| !m.is_empty())
    }

    /// Si el modelo actual ve imágenes (`None` si aún no se sabe).
    pub fn ve_imagenes(&self) -> Option<bool> {
        let p = self.proceso.lock().ok()?;
        let pr = p.as_ref()?;
        let sin = self.sin_imagen.lock().ok()?;
        Some(pr.imagenes && !sin.contains(&pr.modelo))
    }

    /// Arranca el agente, abre una sesión y lo cierra: si está listo, sus modelos (id, nombre) y el que usa; si falla,
    /// el motivo (con `acp_traductor::falta_sesion` se sabe si es porque falta entrar con tu cuenta). Bloquea.
    pub fn comprobar(&self) -> Result<(Vec<(String, String)>, String)> {
        let p = self.arrancar(None)?;
        let r = (p.lista.clone(), p.modelo.clone());
        p.cerrar();
        Ok(r)
    }

    /// Abre el agente solo para que entres con tu cuenta: `authenticate` con el método pedido (o el de tu cuenta);
    /// el agente abre tu navegador y responde al terminar. Si el agente pide su propio programa para entrar, se abre
    /// en una ventana y se espera a que la cierres. Bloquea hasta `limite`.
    pub fn iniciar_sesion(&self, metodo: Option<&str>, limite: Duration) -> Result<()> {
        let p = self.lanzar()?;
        let r = (|| -> Result<()> {
            let init = p.compartido.llamar("initialize", t::params_initialize(), PRESENTARSE)?;
            let metodos = t::metodos_de_entrada(&init);
            let elegido = t::elegir_metodo(&metodos, metodo).cloned().context("este agente no ofrece cómo entrar con tu cuenta")?;
            match elegido.terminal {
                Some((programa, argumentos)) => {
                    let programa = if programa.trim().is_empty() { self.ajustes.ejecutable.clone() } else { PathBuf::from(programa) };
                    let mut hijo = Command::new(&programa)
                        .args(&argumentos)
                        .current_dir(&self.ajustes.carpeta)
                        .envs(self.ajustes.entorno.iter().map(|(k, v)| (k, v)))
                        // Una ventana propia: ahí escribes o sigues lo que pida para entrar.
                        .en_su_ventana()
                        .spawn()
                        .with_context(|| format!("no pude abrir {}", programa.display()))?;
                    let fin = Instant::now() + limite;
                    loop {
                        if hijo.try_wait()?.is_some() {
                            return Ok(());
                        }
                        if Instant::now() > fin {
                            let _ = hijo.kill();
                            bail!("no terminaste de entrar en {} min", limite.as_secs() / 60);
                        }
                        thread::sleep(Duration::from_millis(250));
                    }
                }
                None => {
                    p.compartido.llamar("authenticate", json!({ "methodId": elegido.id }), limite)?;
                    Ok(())
                }
            }
        })();
        let detalle = if r.is_err() { ultimo_error(&p.compartido) } else { None };
        p.cerrar();
        r.map_err(|e| match detalle {
            Some(d) => anyhow!("{e:#} ({d})"),
            None => e,
        })
    }

    /// Si el agente ofrece entrar pegando un código (su método «terminal», p. ej. `agy acp --login`), lo arranca así:
    /// escribe un enlace, en esa página entras con tu cuenta y te dan un código que se le pasa con
    /// [`EntradaConCodigo::terminar`]. No depende de que el agente consiga mostrar tu navegador. `None` si no lo ofrece.
    pub fn entrar_con_codigo(&self) -> Result<Option<EntradaConCodigo>> {
        let p = self.lanzar()?;
        let init = p.compartido.llamar("initialize", t::params_initialize(), PRESENTARSE);
        p.cerrar();
        let Some((programa, extra)) = t::metodos_de_entrada(&init?).into_iter().find_map(|m| m.terminal) else { return Ok(None) };
        let a = &self.ajustes;
        let (ejecutable, mut argumentos) =
            if programa.trim().is_empty() { (a.ejecutable.clone(), a.argumentos.clone()) } else { (PathBuf::from(programa), Vec::new()) };
        argumentos.extend(extra);
        std::fs::create_dir_all(&a.carpeta)?;
        let mut c = Command::new(&ejecutable);
        c.args(&argumentos).current_dir(&a.carpeta).envs(a.entorno.iter().map(|(k, v)| (k, v)));
        EntradaConCodigo::lanzar(c).map(Some).with_context(|| format!("no pude arrancar {}", ejecutable.display()))
    }

    /// El proceso del agente con sus hilos de lectura, aún sin presentarse.
    fn lanzar(&self) -> Result<Proceso> {
        let a = &self.ajustes;
        if !a.ejecutable.exists() {
            bail!("no encuentro el agente en {}", a.ejecutable.display());
        }
        if !a.manos.exists() {
            bail!("no encuentro las manos en {}", a.manos.display());
        }
        std::fs::create_dir_all(&a.carpeta)?;
        let opencode = a.es_opencode();
        let mut c = Command::new(&a.ejecutable);
        c.args(&a.argumentos).current_dir(&a.carpeta);
        if opencode {
            let dir = a.carpeta.join("opencode");
            std::fs::create_dir_all(&dir)?;
            let config = t::config_opencode(&a.instrucciones, a.aparte.as_deref(), &a.manos, &a.registro);
            std::fs::write(dir.join("opencode.json"), serde_json::to_vec_pretty(&config)?)?;
            c.envs(t::entorno_opencode(&dir));
        }
        c.envs(a.entorno.iter().map(|(k, v)| (k, v)));
        c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).sin_ventana();
        let mut hijo = c.spawn().with_context(|| format!("no pude arrancar {}", a.ejecutable.display()))?;
        atar_a_flexdive(&hijo);
        let entrada = hijo.stdin.take().context("sin entrada")?;
        let salida = hijo.stdout.take().context("sin salida")?;
        let mut errores = hijo.stderr.take().context("sin salida de errores")?;
        let compartido = Arc::new(Compartido { sin_imagen: self.sin_imagen.clone(), ..Default::default() });
        if let Ok(mut e) = compartido.entrada.lock() {
            *e = Some(entrada);
        }
        let c2 = compartido.clone();
        thread::spawn(move || {
            // Se guarda lo último (lo de antes no explica un cierre).
            let mut buf = [0u8; 4096];
            while let Ok(n) = errores.read(&mut buf) {
                if n == 0 {
                    break;
                }
                if let Ok(mut t) = c2.errores.lock() {
                    t.push_str(&String::from_utf8_lossy(&buf[..n]));
                    if t.len() > 16_384 {
                        let corte = t.len() - 8_192;
                        let corte = (corte..t.len()).find(|i| t.is_char_boundary(*i)).unwrap_or(t.len());
                        t.drain(..corte);
                    }
                }
            }
        });
        let c3 = compartido.clone();
        thread::spawn(move || leer_salida(c3, salida));

        Ok(Proceso {
            hijo,
            compartido,
            sesion: String::new(),
            modelo: String::new(),
            steering: false,
            imagenes: false,
            retomar: None,
            cerrar_sesion: false,
            instruido: false,
            lista: Vec::new(),
        })
    }

    fn arrancar(&self, retomar: Option<String>) -> Result<Proceso> {
        let mut proceso = self.lanzar()?;
        match self.presentar(&mut proceso, retomar) {
            Ok(()) => Ok(proceso),
            Err(e) => {
                let detalle = ultimo_error(&proceso.compartido);
                proceso.cerrar();
                Err(match detalle {
                    Some(d) => anyhow!("{e:#} ({d})"),
                    None => e,
                })
            }
        }
    }

    /// `initialize` y la sesión (retomada o nueva), con el modelo y el esfuerzo.
    fn presentar(&self, p: &mut Proceso, retomar: Option<String>) -> Result<()> {
        let c = p.compartido.clone();
        let init = c.llamar("initialize", t::params_initialize(), PRESENTARSE)?;
        p.steering = t::admite_steering(&init);
        p.imagenes = t::admite_imagenes(&init);
        p.retomar = t::como_retomar(&init);
        p.cerrar_sesion = init.pointer("/agentCapabilities/sessionCapabilities/close").is_some_and(|v| !v.is_null());
        if let (Some(id), Some(metodo)) = (retomar.filter(|s| !s.is_empty()), p.retomar) {
            let params = json!({ "sessionId": id, "cwd": self.ajustes.carpeta.to_string_lossy(), "mcpServers": self.servidores() });
            if let Ok(r) = c.llamar(metodo, params, ARRANQUE) {
                p.sesion = id;
                p.instruido = true;
                return self.configurar(p, &r);
            }
        }
        self.sesion_nueva(p)
    }

    /// Las manos van por ACP salvo en OpenCode, que las tiene en su configuración (sin «Code Mode»).
    fn servidores(&self) -> Value {
        if self.ajustes.es_opencode() { json!([]) } else { json!([t::servidor_manos(&self.ajustes.manos, &self.ajustes.registro)]) }
    }

    fn sesion_nueva(&self, p: &mut Proceso) -> Result<()> {
        let params = json!({ "cwd": self.ajustes.carpeta.to_string_lossy(), "mcpServers": self.servidores() });
        let r = p.compartido.llamar("session/new", params, ARRANQUE)?;
        let id = r.get("sessionId").and_then(Value::as_str).context("el agente no abrió sesión")?;
        p.sesion = id.to_string();
        p.instruido = false;
        self.configurar(p, &r)
    }

    /// Una conversación más en el mismo proceso, con el agente que trabaja aparte y el esfuerzo más bajo.
    fn sesion_aparte(&self, p: &Proceso) -> Result<String> {
        let c = &p.compartido;
        let r = c.llamar("session/new", json!({ "cwd": self.ajustes.carpeta.to_string_lossy(), "mcpServers": [] }), ARRANQUE)?;
        let sesion = r.get("sessionId").and_then(Value::as_str).context("el agente no abrió otra conversación")?.to_string();
        let mut opciones = r.get("configOptions").cloned().unwrap_or(Value::Null);
        // El mismo modelo que la principal; con él cambian los esfuerzos que hay.
        let papel = self.ajustes.es_opencode().then_some(t::AGENTE_APARTE);
        for categoria in ["model", "thought_level", "mode"] {
            let Some(op) = t::opcion(&opciones, categoria) else { continue };
            let quiero = match categoria {
                "model" => Some(p.modelo.clone()).filter(|m| !m.is_empty()),
                "thought_level" => t::elegir_esfuerzo(&t::valores(op), Some("low")),
                _ => papel.map(str::to_string),
            };
            let Some(valor) = quiero.filter(|v| t::valor_actual(op).as_deref() != Some(v.as_str())) else { continue };
            let id = op.get("id").and_then(Value::as_str).unwrap_or(categoria).to_string();
            let r = c.llamar("session/set_config_option", json!({ "sessionId": sesion, "configId": id, "value": valor }), ARRANQUE)?;
            if let Some(o) = r.get("configOptions") {
                opciones = o.clone();
            }
        }
        Ok(sesion)
    }

    /// Modelo, esfuerzo y (en OpenCode) su agente propio.
    fn configurar(&self, p: &mut Proceso, sesion: &Value) -> Result<()> {
        let c = p.compartido.clone();
        let mut opciones = sesion.get("configOptions").cloned().unwrap_or(Value::Null);
        let mut variante = None;
        let actual = t::opcion(&opciones, "model").and_then(t::valor_actual).or_else(|| {
            sesion.pointer("/models/currentModelId").and_then(Value::as_str).map(str::to_string)
        });
        p.modelo = actual.clone().unwrap_or_default();
        let con_nombre = t::modelos_con_nombre(sesion);
        if !con_nombre.is_empty() {
            p.lista = con_nombre;
        }
        let disponibles = t::modelos_de(sesion);
        // Un agente que no deja elegir modelo (no da la lista) trabaja con el suyo.
        if let Some(pedido) = self.ajustes.modelo.as_deref().filter(|m| !m.trim().is_empty() && !disponibles.is_empty()) {
            let (valor, v) = t::elegir_modelo(&disponibles, pedido)
                .ok_or_else(|| anyhow!("el agente no ofrece el modelo «{pedido}» (hay: {})", disponibles.join(", ")))?;
            variante = v;
            if actual.as_deref() != Some(valor.as_str()) {
                if let Some(op) = t::opcion(&opciones, "model") {
                    let id = op.get("id").and_then(Value::as_str).unwrap_or("model").to_string();
                    let r = c.llamar("session/set_config_option", json!({ "sessionId": p.sesion, "configId": id, "value": valor }), ARRANQUE)?;
                    if let Some(o) = r.get("configOptions") {
                        opciones = o.clone();
                    }
                } else {
                    c.llamar("session/set_model", json!({ "sessionId": p.sesion, "modelId": valor }), ARRANQUE)?;
                }
            }
            p.modelo = valor;
        }
        // El razonamiento justo: pensar de más hace esperar.
        if let Some(op) = t::opcion(&opciones, "thought_level") {
            let pedido = variante.as_deref().or(self.ajustes.esfuerzo.as_deref());
            if let Some(valor) = t::elegir_esfuerzo(&t::valores(op), pedido) {
                if t::valor_actual(op).as_deref() != Some(valor.as_str()) {
                    let id = op.get("id").and_then(Value::as_str).unwrap_or("effort").to_string();
                    if let Ok(r) = c.llamar("session/set_config_option", json!({ "sessionId": p.sesion, "configId": id, "value": valor }), ARRANQUE) {
                        if let Some(o) = r.get("configOptions") {
                            opciones = o.clone();
                        }
                    }
                }
            }
        }
        // En OpenCode, su agente propio (ya es el de por defecto; por si la sesión retomada tenía otro).
        if self.ajustes.es_opencode() {
            if let Some(op) = t::opcion(&opciones, "mode") {
                let hay = t::valores(op).iter().any(|v| v == t::AGENTE_OPENCODE);
                if hay && t::valor_actual(op).as_deref() != Some(t::AGENTE_OPENCODE) {
                    let id = op.get("id").and_then(Value::as_str).unwrap_or("mode").to_string();
                    let params = json!({ "sessionId": p.sesion, "configId": id, "value": t::AGENTE_OPENCODE });
                    if let Ok(r) = c.llamar("session/set_config_option", params, ARRANQUE) {
                        if let Some(o) = r.get("configOptions") {
                            opciones = o.clone();
                        }
                    }
                }
            }
        }
        if let Ok(mut g) = c.opciones.lock() {
            *g = opciones;
        }
        Ok(())
    }

    /// El proceso vivo, arrancándolo si hace falta (y retomando la última conversación).
    fn vivo<'a>(&self, p: &'a mut Option<Proceso>) -> Result<&'a mut Proceso> {
        let muerto = match p.as_mut() {
            Some(pr) => !pr.vivo(),
            None => true,
        };
        if muerto {
            if let Some(viejo) = p.take() {
                viejo.cerrar();
            }
            let retomar = self.ultima_sesion.lock().ok().and_then(|s| s.clone());
            *p = Some(self.arrancar(retomar)?);
            self.pedir_catalogo();
        }
        p.as_mut().context("sin proceso")
    }

    fn recordar_sesion(&self, p: &Proceso) {
        if let Ok(mut u) = self.ultima_sesion.lock() {
            *u = Some(p.sesion.clone()).filter(|s| !s.is_empty());
        }
    }

    /// Frena el turno en curso y espera a que lo cierre; si no responde, cierra y retoma la conversación.
    fn frenar(&self, p: &mut Option<Proceso>) {
        let Some(pr) = p.as_mut() else { return };
        if !pr.compartido.ocupado.load(Ordering::SeqCst) {
            return;
        }
        let cancelar = t::aviso("session/cancel", json!({ "sessionId": pr.sesion }));
        if pr.vivo() && pr.compartido.escribir(&cancelar).is_ok() {
            let limite = Instant::now() + FRENO;
            while Instant::now() < limite {
                if !pr.compartido.ocupado.load(Ordering::SeqCst) {
                    return;
                }
                thread::sleep(Duration::from_millis(15));
            }
        }
        if let Some(viejo) = p.take() {
            self.recordar_sesion(&viejo);
            viejo.cerrar();
        }
        let _ = self.vivo(p);
    }

    /// Con OpenCode: qué modelos no ven imágenes, según su catálogo (`opencode api model.list`, ≈ 1,5 s, en
    /// segundo plano y una sola vez). Sin esto también funciona: OpenCode cambia la imagen por un aviso.
    fn pedir_catalogo(&self) {
        if !self.ajustes.es_opencode() || self.catalogo_pedido.swap(true, Ordering::SeqCst) {
            return;
        }
        let a = &self.ajustes;
        let (ejecutable, carpeta, extra) = (a.ejecutable.clone(), a.carpeta.clone(), a.entorno.clone());
        let (sin_imagen, catalogo) = (self.sin_imagen.clone(), self.catalogo.clone());
        thread::spawn(move || {
            let Some(lista) = catalogo_opencode(&ejecutable, &carpeta, &extra) else { return };
            if let Ok(mut s) = sin_imagen.lock() {
                s.extend(t::modelos_sin_imagen(&lista));
            }
            let todos: Vec<String> = lista
                .get("data")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|m| Some(format!("{}/{}", m.get("providerID")?.as_str()?, m.get("id")?.as_str()?)))
                .collect();
            if let Ok(mut c) = catalogo.lock() {
                *c = todos;
            }
        });
    }
}

/// Todos los modelos de OpenCode con lo que dice de cada uno (herramientas, imágenes, esfuerzo, precio…), para
/// ordenarlos con `nucleo::modelos`. `None` si no respondió en 30 s. Bloquea: llamarlo fuera del hilo de la interfaz.
pub fn catalogo_opencode_modelos(ejecutable: &Path, carpeta: &Path) -> Option<Vec<nucleo::modelos::Modelo>> {
    catalogo_opencode(ejecutable, carpeta, &[]).map(|v| t::modelos_de_catalogo(&v))
}

/// `opencode api --standalone model.list` con una configuración mínima (sin manos), con tope de 30 s.
fn catalogo_opencode(ejecutable: &Path, carpeta: &Path, extra: &[(String, String)]) -> Option<Value> {
    let dir = carpeta.join("opencode-catalogo");
    std::fs::create_dir_all(&dir).ok()?;
    std::fs::write(dir.join("opencode.json"), serde_json::to_vec_pretty(&t::config_opencode_catalogo()).ok()?).ok()?;
    let mut c = Command::new(ejecutable);
    c.args(["api", "--standalone", "model.list"])
        .current_dir(carpeta)
        .envs(t::entorno_opencode(&dir))
        .envs(extra.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .sin_ventana();
    let mut hijo = c.spawn().ok()?;
    atar_a_flexdive(&hijo);
    let mut salida = hijo.stdout.take()?;
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut s = String::new();
        let _ = salida.read_to_string(&mut s);
        let _ = tx.send(s);
    });
    let texto = rx.recv_timeout(Duration::from_secs(30));
    let _ = hijo.kill();
    let _ = hijo.wait();
    serde_json::from_str(texto.ok()?.trim()).ok()
}

impl Cerebro for Acp {
    fn preparar(&self) {
        if let Ok(mut p) = self.proceso.lock() {
            let _ = self.vivo(&mut p);
        }
    }

    fn pedir(&self, pedido: Pedido, al_evento: AlEvento) -> Result<()> {
        let mut p = self.proceso.lock().map_err(|_| anyhow!("cerebro ocupado"))?;
        // ACP no admite dos órdenes a la vez en una sesión: si sigue con la anterior, se frena primero.
        self.frenar(&mut p);
        let mut oyente = Some(al_evento);
        for intento in 0..2 {
            let pr = self.vivo(&mut p)?;
            let c = pr.compartido.clone();
            if let Ok(mut o) = c.oyente.lock() {
                *o = oyente.take();
            }
            let ve = pr.imagenes && !self.sin_imagen.lock().map(|s| s.contains(&pr.modelo)).unwrap_or(false);
            let instrucciones = (!self.ajustes.es_opencode() && !pr.instruido).then_some(self.ajustes.instrucciones.as_str());
            let bloques = t::bloques(&pedido, instrucciones, ve);
            let sin_imagen = (ve && pedido.captura.is_some()).then(|| t::bloques(&pedido, instrucciones, false));
            let id = c.nuevo_id();
            if let Ok(mut g) = c.turno.lock() {
                *g = Some(TurnoVivo { id, sesion: pr.sesion.clone(), turno: Turno::nuevo(), inicio: Instant::now(), modelo: pr.modelo.clone(), sin_imagen });
            }
            c.ocupado.store(true, Ordering::SeqCst);
            // Como el «init» de Claude Code al empezar cada orden: la conversación y si hay manos.
            c.avisar(EventoCerebro::Listo { sesion: pr.sesion.clone(), modelo: pr.modelo.clone(), manos: self.ajustes.manos.exists() });
            match c.escribir(&t::peticion(id, "session/prompt", json!({ "sessionId": pr.sesion, "prompt": bloques }))) {
                Ok(()) => {
                    pr.instruido = true;
                    return Ok(());
                }
                // El proceso murió entre órdenes: se arranca otro y se reintenta una vez.
                Err(_) if intento == 0 => {
                    oyente = c.oyente.lock().ok().and_then(|mut o| o.take());
                    if let Ok(mut g) = c.turno.lock() {
                        *g = None;
                    }
                    c.ocupado.store(false, Ordering::SeqCst);
                    if let Some(viejo) = p.take() {
                        self.recordar_sesion(&viejo);
                        viejo.cerrar();
                    }
                }
                Err(e) => return Err(e).context("no pude darle la orden al agente"),
            }
        }
        bail!("no pude darle la orden al agente")
    }

    fn agregar(&self, texto: String) -> Result<()> {
        let mut p = self.proceso.lock().map_err(|_| anyhow!("cerebro ocupado"))?;
        let pr = p.as_mut().context("el cerebro no está trabajando")?;
        if !pr.vivo() {
            bail!("el cerebro se cerró");
        }
        // Si ya cerró su turno, esto sería una orden suelta sin quien la escuche: que vaya como orden nueva.
        if !pr.compartido.ocupado.load(Ordering::SeqCst) {
            bail!("el cerebro ya terminó");
        }
        if !pr.steering {
            bail!("este cerebro no sabe recibir nada a mitad de una orden");
        }
        let params = json!({ "sessionId": pr.sesion, "prompt": [{ "type": "text", "text": texto }] });
        let r = pr.compartido.llamar("_session/steering", params, Duration::from_secs(5))?;
        if t::inyectado(&r) { Ok(()) } else { bail!("el cerebro ya terminó") }
    }

    fn detener(&self) {
        if let Ok(mut p) = self.proceso.lock() {
            self.frenar(&mut p);
        }
    }

    fn aparte(&self) -> Option<Arc<dyn Cerebro>> {
        self.ajustes.aparte.as_ref()?;
        Some(Arc::new(Aparte { de: Arc::downgrade(&self.0), lista: Mutex::new(None), en_curso: Mutex::new(None) }))
    }

    fn olvidar(&self) {
        if let Ok(mut u) = self.ultima_sesion.lock() {
            *u = None;
        }
        let Ok(mut p) = self.proceso.lock() else { return };
        if p.as_ref().is_some_and(|pr| pr.compartido.ocupado.load(Ordering::SeqCst)) {
            return;
        }
        // Conversación nueva en el mismo proceso: sin volver a arrancar el agente ni las manos.
        if let Some(pr) = p.as_mut() {
            if !pr.vivo() {
                if let Some(viejo) = p.take() {
                    viejo.cerrar();
                }
                let _ = self.vivo(&mut p);
                return;
            }
            let vieja = pr.sesion.clone();
            if self.sesion_nueva(pr).is_ok() {
                if pr.cerrar_sesion {
                    // Sin esperar la respuesta: que el agente suelte la conversación vieja.
                    let id = pr.compartido.nuevo_id();
                    let _ = pr.compartido.escribir(&t::peticion(id, "session/close", json!({ "sessionId": vieja })));
                }
                return;
            }
        }
        if let Some(viejo) = p.take() {
            viejo.cerrar();
        }
        let _ = self.vivo(&mut p);
    }

    fn descansar(&self) {
        if let Ok(mut u) = self.ultima_sesion.lock() {
            *u = None;
        }
        if let Ok(mut p) = self.proceso.lock() {
            let ocupado = p.as_ref().is_some_and(|pr| pr.compartido.ocupado.load(Ordering::SeqCst));
            if !ocupado {
                if let Some(viejo) = p.take() {
                    viejo.cerrar();
                }
            }
        }
    }
}

/// Trabaja aparte: otra conversación en el proceso de un [`Acp`], sin manos. Cada orden empieza de cero.
struct Aparte {
    de: Weak<Interior>,
    /// La conversación lista para la próxima orden y el proceso al que pertenece.
    lista: Mutex<Option<(Arc<Compartido>, String)>>,
    en_curso: Mutex<Option<(Arc<Compartido>, String)>>,
}

impl Aparte {
    fn tomar(&self) -> Result<(Arc<Compartido>, String, Arc<Interior>)> {
        let de = self.de.upgrade().context("el cerebro ya no está")?;
        let mut p = de.proceso.lock().map_err(|_| anyhow!("cerebro ocupado"))?;
        let pr = de.vivo(&mut p)?;
        let c = pr.compartido.clone();
        // De un proceso que ya se cerró: no vale.
        let lista = self.lista.lock().ok().and_then(|mut l| l.take()).filter(|(suyo, _)| Arc::ptr_eq(suyo, &c));
        let sesion = match lista {
            Some((_, s)) => s,
            None => de.sesion_aparte(pr)?,
        };
        drop(p);
        Ok((c, sesion, de))
    }
}

impl Cerebro for Aparte {
    fn preparar(&self) {
        if let Ok((c, s, _)) = self.tomar() {
            if let Ok(mut l) = self.lista.lock() {
                *l = Some((c, s));
            }
        }
    }

    fn pedir(&self, pedido: Pedido, al_evento: AlEvento) -> Result<()> {
        let (c, sesion, de) = self.tomar()?;
        let instrucciones = de.ajustes.aparte.as_deref().filter(|_| !de.ajustes.es_opencode());
        let bloques = t::bloques(&pedido, instrucciones, false);
        let id = c.nuevo_id();
        if let Ok(mut g) = c.aparte.lock() {
            g.insert(sesion.clone(), TurnoAparte { id, turno: Turno::nuevo(), inicio: Instant::now(), oyente: al_evento });
        }
        if let Ok(mut l) = self.en_curso.lock() {
            *l = Some((c.clone(), sesion.clone()));
        }
        c.escribir(&t::peticion(id, "session/prompt", json!({ "sessionId": sesion, "prompt": bloques }))).context("no pude darle la orden al agente")
    }

    fn detener(&self) {
        if let Some((c, s)) = self.en_curso.lock().ok().and_then(|mut l| l.take()) {
            // Sus avisos dejan de llegar desde ya.
            if c.aparte.lock().ok().and_then(|mut g| g.remove(&s)).is_some() {
                let _ = c.escribir(&t::aviso("session/cancel", json!({ "sessionId": s })));
            }
        }
    }

    /// Deja lista otra conversación para que la próxima orden no espere.
    fn olvidar(&self) {
        self.preparar();
    }

    fn descansar(&self) {
        self.detener();
        if let Ok(mut l) = self.lista.lock() {
            *l = None;
        }
    }
}

impl Drop for Interior {
    fn drop(&mut self) {
        if let Ok(mut p) = self.proceso.lock() {
            if let Some(viejo) = p.take() {
                viejo.cerrar();
            }
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::Captura;

    #[test]
    fn reconoce_opencode_por_su_ejecutable() {
        let a = Ajustes::opencode(
            PathBuf::from("x").join("opencode.exe"),
            PathBuf::from("manos.exe"),
            PathBuf::from("r.txt"),
            PathBuf::from("c"),
            None,
            String::new(),
        );
        assert!(a.es_opencode());
        assert_eq!(a.argumentos, vec!["acp".to_string()]);
        let g = Ajustes { ejecutable: PathBuf::from("x").join("gemini.exe"), ..a };
        assert!(!g.es_opencode());
    }

    #[test]
    fn sin_ejecutable_falla_con_motivo() {
        let a = Ajustes::opencode(
            PathBuf::from(r"Z:\no\existe\opencode.exe"),
            PathBuf::from(r"Z:\no\manos.exe"),
            PathBuf::from("r.txt"),
            std::env::temp_dir(),
            None,
            String::new(),
        );
        let acp = Acp::nuevo(a);
        let e = acp.pedir(Pedido { texto: "hola".into(), captura: None }, Box::new(|_| {})).unwrap_err();
        assert!(e.to_string().contains("no encuentro el agente"));
        assert!(acp.modelos().is_empty());
        assert_eq!(acp.ve_imagenes(), None);
    }

    /// Prueba de verdad con OpenCode (red y cuota gratis): `cargo test --offline -p cerebro -- --ignored --nocapture`.
    /// Solo deja ver al modelo `esperar` de las manos (inofensiva): nada de capturas, clics ni teclas.
    #[test]
    #[ignore]
    fn opencode_de_verdad() {
        use base64::Engine;
        use std::sync::mpsc;
        let Some(exe) = buscar_opencode() else { return };
        let raiz = std::env::temp_dir().join("flexdive-pruebas-opencode");
        std::fs::create_dir_all(raiz.join("rust")).unwrap();
        let modelo = std::env::var("FLEXDIVE_MODELO").unwrap_or_else(|_| "opencode/deepseek-v4.1-flash-free".into());
        let seguro = serde_json::json!([
            { "action": "*", "resource": "*", "effect": "deny" },
            { "action": "read", "resource": "*", "effect": "allow" },
            { "action": "manos_esperar", "resource": "*", "effect": "allow" },
        ]);
        let mut a = Ajustes::opencode(
            exe,
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/release/manos.exe"),
            raiz.join("registro-rust.txt"),
            raiz.join("rust"),
            Some(modelo.clone()),
            "Eres flexDive, un asistente de escritorio. Habla en español. Responde con 1 a 4 palabras, sin markdown.".into(),
        );
        let contenido = serde_json::json!({ "agents": { t::AGENTE_OPENCODE: { "permissions": seguro } }, "permissions": seguro });
        a.entorno.push(("OPENCODE_CONFIG_CONTENT".into(), contenido.to_string()));
        let acp = Acp::nuevo(a);

        let inicio = Instant::now();
        acp.preparar();
        println!("preparar: {:.2} s · modelo {:?} · {} modelos", inicio.elapsed().as_secs_f64(), acp.modelo_actual(), acp.modelos().len());
        assert_eq!(acp.modelo_actual().as_deref(), Some(modelo.as_str()));

        // Una orden y sus eventos hasta `Termino`; `durante` se llama con cada evento (para frenar o agregar).
        let orden = |texto: &str, captura: Option<Captura>, durante: &dyn Fn(&EventoCerebro)| -> (Vec<EventoCerebro>, f64) {
            let (tx, rx) = mpsc::channel();
            let t0 = Instant::now();
            acp.pedir(Pedido { texto: texto.into(), captura }, Box::new(move |e| {
                let _ = tx.send(e);
            }))
            .unwrap();
            let mut eventos = Vec::new();
            while let Ok(e) = rx.recv_timeout(Duration::from_secs(90)) {
                durante(&e);
                let fin = matches!(e, EventoCerebro::Termino { .. } | EventoCerebro::Fallo(_));
                eventos.push(e);
                if fin {
                    break;
                }
            }
            (eventos, t0.elapsed().as_secs_f64())
        };
        let nada = |_: &EventoCerebro| {};

        let (e, s) = orden("Responde solo con la palabra: hola", None, &nada);
        println!("corta: {s:.2} s → {e:?}");
        assert!(matches!(&e[0], EventoCerebro::Listo { manos: true, .. }));
        assert!(matches!(e.last(), Some(EventoCerebro::Termino { error: false, respuesta, .. }) if respuesta.to_lowercase().contains("hola")));

        let (e, s) = orden("Usa la herramienta esperar con segundos = 0.1 y después responde solo «listo».", None, &nada);
        println!("herramienta: {s:.2} s → {e:?}");
        assert!(e.iter().any(|x| matches!(x, EventoCerebro::Usa { herramienta, entrada }
            if herramienta == "mcp__manos__esperar" && entrada.get("segundos").is_some())));
        assert!(e.iter().any(|x| matches!(x, EventoCerebro::Resultado { error: false, texto } if texto.starts_with("Esperé"))));
        assert!(matches!(e.last(), Some(EventoCerebro::Termino { error: false, turnos: 2.., .. })));

        // Lo que dices mientras trabaja entra en la orden en curso (steering).
        let agregado = std::sync::atomic::AtomicBool::new(false);
        let (e, s) = orden("Usa la herramienta esperar con segundos = 4 y después responde solo «listo».", None, &|x| {
            if matches!(x, EventoCerebro::Usa { .. }) && !agregado.swap(true, Ordering::SeqCst) {
                let r = acp.agregar("Cambio: al terminar responde solo «verde», no «listo».".into());
                println!("  agregar → {r:?}");
            }
        });
        println!("agregar: {s:.2} s → {:?}", e.last());
        assert!(matches!(e.last(), Some(EventoCerebro::Termino { respuesta, .. }) if respuesta.to_lowercase().contains("verde")));

        // Frenar a mitad: responde enseguida y la conversación sigue.
        let frenado = std::sync::Mutex::new(None);
        let (e, _) = orden("Usa la herramienta esperar con segundos = 8 y después responde solo «listo».", None, &|x| {
            if matches!(x, EventoCerebro::Usa { .. }) {
                let t0 = Instant::now();
                acp.detener();
                *frenado.lock().unwrap() = Some(t0.elapsed().as_secs_f64());
            }
        });
        println!("detener: {:?} s → {:?}", frenado.lock().unwrap(), e.last());
        assert!(frenado.lock().unwrap().is_some_and(|s| s < 2.6));
        let (e, s) = orden("¿Qué palabra te pedí responder en la orden con esperar 4 segundos? Solo esa palabra.", None, &nada);
        println!("tras frenar: {s:.2} s → {:?}", e.last());
        assert!(matches!(e.last(), Some(EventoCerebro::Termino { error: false, .. })));

        // Con captura (sintética: un cuadrado rojo, no la pantalla).
        let rojo = base64::engine::general_purpose::STANDARD.decode(ROJO).unwrap();
        let captura = Captura { jpeg: rojo, ancho: 32, alto: 32, ventana_activa: "Prueba".into() };
        let (e, s) = orden("¿De qué color es la captura? Una palabra.", Some(captura), &nada);
        println!("imagen ({:?}): {s:.2} s → {:?}", acp.ve_imagenes(), e.last());

        let antes = acp.proceso.lock().unwrap().as_ref().map(|p| p.sesion.clone());
        let t0 = Instant::now();
        acp.olvidar();
        let despues = acp.proceso.lock().unwrap().as_ref().map(|p| p.sesion.clone());
        println!("olvidar: {:.2} s", t0.elapsed().as_secs_f64());
        assert_ne!(antes, despues);
        let (e, s) = orden("Responde solo con la palabra: nuevo", None, &nada);
        println!("tras olvidar: {s:.2} s → {:?}", e.last());
        assert!(matches!(e.last(), Some(EventoCerebro::Termino { error: false, .. })));

        // El catálogo de OpenCode dice qué modelos no ven imágenes (en segundo plano).
        thread::sleep(Duration::from_secs(3));
        let sin = acp.sin_imagen.lock().unwrap().clone();
        println!("sin imágenes: {sin:?}");
        assert!(sin.contains("opencode/big-pickle"));
        acp.descansar();
        assert!(acp.proceso.lock().unwrap().is_none());
    }

    /// JPEG de 32×32 todo rojo.
    const ROJO: &str = "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAA0JCgsKCA0LCgsODg0PEyAVExISEyccHhcgLikxMC4pLSwzOko+MzZGNywtQFdBRkxOUlNSMj5aYVpQYEpRUk//2wBDAQ4ODhMREyYVFSZPNS01T09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT0//wAARCAAgACADASIAAhEBAxEB/8QAHwAAAQUBAQEBAQEAAAAAAAAAAAECAwQFBgcICQoL/8QAtRAAAgEDAwIEAwUFBAQAAAF9AQIDAAQRBRIhMUEGE1FhByJxFDKBkaEII0KxwRVS0fAkM2JyggkKFhcYGRolJicoKSo0NTY3ODk6Q0RFRkdISUpTVFVWV1hZWmNkZWZnaGlqc3R1dnd4eXqDhIWGh4iJipKTlJWWl5iZmqKjpKWmp6ipqrKztLW2t7i5usLDxMXGx8jJytLT1NXW19jZ2uHi4+Tl5ufo6erx8vP09fb3+Pn6/8QAHwEAAwEBAQEBAQEBAQAAAAAAAAECAwQFBgcICQoL/8QAtREAAgECBAQDBAcFBAQAAQJ3AAECAxEEBSExBhJBUQdhcRMiMoEIFEKRobHBCSMzUvAVYnLRChYkNOEl8RcYGRomJygpKjU2Nzg5OkNERUZHSElKU1RVVldYWVpjZGVmZ2hpanN0dXZ3eHl6goOEhYaHiImKkpOUlZaXmJmaoqOkpaanqKmqsrO0tba3uLm6wsPExcbHyMnK0tPU1dbX2Nna4uPk5ebn6Onq8vP09fb3+Pn6/9oADAMBAAIRAxEAPwDBooorzD7kKKKKACiiigAooooA/9k=";
}
