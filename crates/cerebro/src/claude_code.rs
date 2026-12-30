//! Adaptador: tu Claude Code en una sesión siempre abierta (`--input-format stream-json`), con las manos
//! conectadas por MCP y ninguna otra herramienta (ni archivos, ni consola, ni web).
//!
//! Por qué siempre abierta: arrancar Claude Code cuesta varios segundos; con la sesión viva cada orden
//! empieza al instante (medido: de 9–14 s por orden a 2–5 s).
//! Frenar no la cierra: se le pide que interrumpa (`control_request` «interrupt»), responde al momento y
//! conserva la conversación (medido: 0 ms, frente a ~3 s de cerrar y retomar).
//! Arranca aislada de tu configuración de Claude Code (sin tus ganchos, complementos ni habilidades): menos
//! instrucciones que leer en cada orden y nada que la distraiga.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use anyhow::{Context, Result, bail};
use nucleo::EventoCerebro;

use plataforma::procesos::{Consola, atar_a_flexdive};
use crate::traductor::{repeticion, traducir};
use crate::{AlEvento, Cerebro, Pedido, mensaje};

pub struct Ajustes {
    pub ejecutable: PathBuf,
    pub manos: PathBuf,
    pub modelo: Option<String>,
    pub esfuerzo: Option<String>,
    /// Las de flexDive y también las de las manos: por MCP, Claude Code las corta a 2 048 letras.
    pub instrucciones: String,
    /// Carpeta de trabajo del cerebro: ahí quedan la configuración MCP y sus conversaciones.
    pub carpeta: PathBuf,
    /// Archivo donde las manos anotan cada acción.
    pub registro: PathBuf,
}

/// Lo que comparten la app y el hilo que lee la salida de un proceso.
#[derive(Default)]
struct Compartido {
    oyente: Mutex<Option<AlEvento>>,
    ocupado: AtomicBool,
    /// Se cerró a propósito (freno u olvido): no es un fallo.
    a_proposito: AtomicBool,
    sesion: Mutex<Option<String>>,
    errores: Mutex<String>,
    /// Mensajes tuyos que aún no ha leído: mientras quede alguno, un «result» no es el último.
    pendientes: Mutex<Vec<String>>,
}

/// Un identificador nuevo para cada mensaje (con forma de UUID).
fn nuevo_id() -> String {
    use std::sync::atomic::AtomicU64;
    use std::time::{SystemTime, UNIX_EPOCH};
    static CUENTA: AtomicU64 = AtomicU64::new(0);
    let n = CUENTA.fetch_add(1, Ordering::SeqCst);
    let t = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0) as u64;
    format!(
        "{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}",
        (t >> 32) as u32,
        (t >> 16) as u16,
        (std::process::id() & 0xfff),
        (n & 0xfff),
        t & 0xffff_ffff_ffff
    )
}

impl Compartido {
    fn avisar(&self, e: EventoCerebro) {
        if let Ok(o) = self.oyente.lock() {
            if let Some(f) = o.as_ref() {
                f(e);
            }
        }
    }
}

struct Proceso {
    hijo: Child,
    entrada: ChildStdin,
    compartido: Arc<Compartido>,
}

impl Proceso {
    fn cerrar(mut self) {
        self.compartido.a_proposito.store(true, Ordering::SeqCst);
        // Al cerrarse el cerebro, las manos pierden su conexión y terminan solas.
        let _ = self.hijo.kill();
        let _ = self.hijo.wait();
    }
}

pub struct ClaudeCode {
    ajustes: Ajustes,
    proceso: Mutex<Option<Proceso>>,
    /// Conversación que se retoma al rearrancar tras un freno.
    ultima_sesion: Mutex<Option<String>>,
}

/// Busca Claude Code: la ruta configurada, la instalación habitual o el PATH.
pub fn buscar_ejecutable(configurado: &str) -> Option<PathBuf> {
    let c = configurado.trim();
    if !c.is_empty() {
        return Some(PathBuf::from(c)).filter(|p| p.exists());
    }
    let programa = plataforma::procesos::ejecutable("claude");
    if let Some(p) = std::env::home_dir().map(|casa| casa.join(".local").join("bin").join(&programa)).filter(|p| p.exists()) {
        return Some(p);
    }
    let rutas = std::env::var_os("PATH")?;
    std::env::split_paths(&rutas).flat_map(|d| [d.join(&programa), d.join("claude.cmd")]).find(|p| p.exists())
}

/// ¿Tiene la sesión iniciada? (`claude auth status`, menos de un segundo). `None` si no lo dice: se da por buena.
pub fn sesion_iniciada(ejecutable: &Path) -> Option<bool> {
    let o = Command::new(ejecutable).args(["auth", "status"]).stdin(Stdio::null()).sin_ventana().output().ok()?;
    serde_json::from_slice::<serde_json::Value>(&o.stdout).ok()?.get("loggedIn")?.as_bool()
}

/// Entrar con tu cuenta desde flexDive: da el enlace y espera el código, sin abrir él el navegador (lo abres tú con el
/// botón; un programa mudo recibe el enlace y no hace nada con él).
pub fn entrar_con_codigo(ejecutable: &Path) -> Result<crate::acp::EntradaConCodigo> {
    let mut c = Command::new(ejecutable);
    c.args(["auth", "login", "--claudeai"]).env("BROWSER", plataforma::procesos::programa_mudo());
    crate::acp::EntradaConCodigo::lanzar(c).context("no pude arrancar Claude Code")
}

impl ClaudeCode {
    pub fn nuevo(ajustes: Ajustes) -> ClaudeCode {
        ClaudeCode { ajustes, proceso: Mutex::new(None), ultima_sesion: Mutex::new(None) }
    }

    fn config_mcp(&self) -> Result<PathBuf> {
        let a = &self.ajustes;
        std::fs::create_dir_all(&a.carpeta)?;
        let archivo = a.carpeta.join("mcp-manos.json");
        let json = serde_json::json!({
            "mcpServers": { "manos": {
                "command": a.manos.to_string_lossy(),
                "env": { "MANOS_REGISTRO": a.registro.to_string_lossy(), "MANOS_SIN_INSTRUCCIONES": "1" }
            }}
        });
        std::fs::write(&archivo, serde_json::to_vec_pretty(&json)?)?;
        Ok(archivo)
    }

    fn arrancar(&self, retomar: Option<String>) -> Result<Proceso> {
        let a = &self.ajustes;
        if !a.ejecutable.exists() {
            bail!("no encuentro Claude Code en {}", a.ejecutable.display());
        }
        let con_manos = !a.manos.as_os_str().is_empty();
        if con_manos && !a.manos.exists() {
            bail!("no encuentro las manos en {}", a.manos.display());
        }
        std::fs::create_dir_all(&a.carpeta)?;
        let mut c = Command::new(&a.ejecutable);
        c.current_dir(&a.carpeta)
            .arg("-p")
            .args(["--input-format", "stream-json", "--output-format", "stream-json", "--verbose"])
            // Repite cada mensaje tuyo al leerlo: así se sabe si lo agregado a mitad de una orden ya entró.
            .arg("--replay-user-messages")
            // Avisa mientras escribe: sin esto, una página larga parece silencio y se le daría la orden a otro.
            .arg("--include-partial-messages")
            .arg("--strict-mcp-config")
            .args(["--tools", ""]) // sin herramientas de programador
            .args(["--allowedTools", "mcp__manos"])
            .args(["--permission-mode", "dontAsk"]) // lo no permitido se niega, nunca se pregunta
            .args(["--setting-sources", ""]) // sin tus ganchos ni complementos de Claude Code
            .arg("--disable-slash-commands"); // sin habilidades: menos que leer en cada orden
        if a.ejecutable.extension().is_some_and(|e| e.eq_ignore_ascii_case("cmd")) {
            // Un .cmd no admite más de 8 191 letras ni saltos de línea: van en un archivo.
            let archivo = a.carpeta.join("instrucciones.txt");
            std::fs::write(&archivo, &a.instrucciones)?;
            c.arg("--append-system-prompt-file").arg(archivo);
        } else {
            c.args(["--append-system-prompt", &a.instrucciones]);
        }
        if con_manos {
            c.args(["--mcp-config", &self.config_mcp()?.to_string_lossy()]);
        }
        if let Some(id) = retomar.as_deref().filter(|s| !s.is_empty()) {
            c.args(["--resume", id]);
        }
        if let Some(m) = a.modelo.as_deref().filter(|s| !s.is_empty()) {
            c.args(["--model", m]);
        }
        // Esfuerzo medio por defecto: piensa lo justo para manejar programas, sin hacerte esperar.
        let esfuerzo = a.esfuerzo.as_deref().filter(|s| !s.is_empty()).unwrap_or("low");
        c.args(["--effort", esfuerzo]);
        c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).sin_ventana();
        let mut hijo = c.spawn().context("no pude arrancar Claude Code")?;
        atar_a_flexdive(&hijo);
        let entrada = hijo.stdin.take().context("sin entrada")?;
        let salida = hijo.stdout.take().context("sin salida")?;
        let mut errores = hijo.stderr.take().context("sin salida de errores")?;
        let compartido = Arc::new(Compartido::default());

        let c2 = compartido.clone();
        thread::spawn(move || {
            let mut s = String::new();
            let _ = errores.read_to_string(&mut s);
            if let Ok(mut t) = c2.errores.lock() {
                *t = s;
            }
        });

        let c3 = compartido.clone();
        thread::spawn(move || {
            for linea in BufReader::new(salida).lines() {
                let Ok(linea) = linea else { break };
                if let Some(id) = repeticion(&linea) {
                    if let Ok(mut p) = c3.pendientes.lock() {
                        p.retain(|x| *x != id);
                    }
                    continue;
                }
                for e in traducir(&linea) {
                    match &e {
                        EventoCerebro::Listo { sesion, .. } => {
                            if let Ok(mut s) = c3.sesion.lock() {
                                *s = Some(sesion.clone());
                            }
                        }
                        EventoCerebro::Termino { .. } => {
                            // Si le dijiste algo que aún no leyó, viene otra vuelta: este resultado no es el último.
                            let quedan = c3.pendientes.lock().map(|p| !p.is_empty()).unwrap_or(false);
                            if quedan {
                                continue;
                            }
                            // Primero se avisa y luego queda libre: quien vea «libre» sabe que el final ya va en camino.
                            c3.avisar(e);
                            c3.ocupado.store(false, Ordering::SeqCst);
                            continue;
                        }
                        _ => {}
                    }
                    c3.avisar(e);
                }
            }
            // Se cerró. Si estaba trabajando y nadie lo pidió, es un fallo que hay que contar.
            if c3.ocupado.swap(false, Ordering::SeqCst) && !c3.a_proposito.load(Ordering::SeqCst) {
                thread::sleep(std::time::Duration::from_millis(150));
                let errores = c3.errores.lock().map(|t| t.trim().to_string()).unwrap_or_default();
                let motivo = errores
                    .lines()
                    .last()
                    .filter(|l| !l.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| "Claude Code se cerró sin responder".to_string());
                c3.avisar(EventoCerebro::Fallo(motivo));
            }
        });
        Ok(Proceso { hijo, entrada, compartido })
    }

    /// El proceso vivo, arrancándolo si hace falta.
    fn vivo<'a>(&self, p: &'a mut Option<Proceso>) -> Result<&'a mut Proceso> {
        let muerto = match p.as_mut() {
            Some(pr) => pr.hijo.try_wait().ok().flatten().is_some(),
            None => true,
        };
        if muerto {
            let retomar = self.ultima_sesion.lock().ok().and_then(|s| s.clone());
            *p = Some(self.arrancar(retomar)?);
        }
        p.as_mut().context("sin proceso")
    }

    fn recordar_sesion(&self, p: &Proceso) {
        if let Some(s) = p.compartido.sesion.lock().ok().and_then(|s| s.clone()) {
            if let Ok(mut u) = self.ultima_sesion.lock() {
                *u = Some(s);
            }
        }
    }
}

impl Cerebro for ClaudeCode {
    fn preparar(&self) {
        if let Ok(mut p) = self.proceso.lock() {
            let _ = self.vivo(&mut p);
        }
    }

    fn pedir(&self, pedido: Pedido, al_evento: AlEvento) -> Result<()> {
        let id = nuevo_id();
        let linea = mensaje::linea(&pedido, &id);
        let mut p = self.proceso.lock().map_err(|_| anyhow::anyhow!("cerebro ocupado"))?;
        let mut oyente = Some(al_evento);
        for intento in 0..2 {
            let pr = self.vivo(&mut p)?;
            if let Ok(mut o) = pr.compartido.oyente.lock() {
                *o = oyente.take();
            }
            pr.compartido.ocupado.store(true, Ordering::SeqCst);
            if let Ok(mut p) = pr.compartido.pendientes.lock() {
                p.clear();
                p.push(id.clone());
            }
            match pr.entrada.write_all(linea.as_bytes()).and_then(|_| pr.entrada.flush()) {
                Ok(()) => return Ok(()),
                // El proceso murió entre órdenes: se arranca otro y se reintenta una vez.
                Err(_) if intento == 0 => {
                    if let Some(viejo) = p.take() {
                        oyente = viejo.compartido.oyente.lock().ok().and_then(|mut o| o.take());
                        viejo.cerrar();
                    }
                }
                Err(e) => return Err(e).context("no pude darle la orden a Claude Code"),
            }
        }
        bail!("no pude darle la orden a Claude Code")
    }

    fn agregar(&self, texto: String) -> Result<()> {
        let mut p = self.proceso.lock().map_err(|_| anyhow::anyhow!("cerebro ocupado"))?;
        let pr = p.as_mut().context("el cerebro no está trabajando")?;
        if pr.hijo.try_wait().ok().flatten().is_some() {
            bail!("el cerebro se cerró");
        }
        // Si ya cerró su turno, esto sería una orden suelta sin quien la escuche: que vaya como orden nueva.
        if !pr.compartido.ocupado.load(Ordering::SeqCst) {
            bail!("el cerebro ya terminó");
        }
        let id = nuevo_id();
        let linea = mensaje::linea(&Pedido { texto, captura: None }, &id);
        if let Ok(mut pend) = pr.compartido.pendientes.lock() {
            pend.push(id);
        }
        pr.compartido.ocupado.store(true, Ordering::SeqCst);
        pr.entrada.write_all(linea.as_bytes()).and_then(|_| pr.entrada.flush()).context("no pude pasarle lo que dijiste")
    }

    fn detener(&self) {
        if let Ok(mut p) = self.proceso.lock() {
            // Primero, pedirle que interrumpa: responde al momento y la conversación sigue abierta.
            if let Some(pr) = p.as_mut() {
                if !pr.compartido.ocupado.load(Ordering::SeqCst) {
                    return;
                }
                // Si tiene algo tuyo sin leer, lo haría después del freno: mejor cerrarlo y retomarlo.
                let sin_leer = pr.compartido.pendientes.lock().map(|x| x.len() > 1).unwrap_or(false);
                static PEDIDOS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                let n = PEDIDOS.fetch_add(1, Ordering::SeqCst);
                let freno = format!(
                    "{}\n",
                    serde_json::json!({ "type": "control_request", "request_id": format!("freno-{n}"), "request": { "subtype": "interrupt" } })
                );
                if let Ok(mut x) = pr.compartido.pendientes.lock() {
                    x.clear();
                }
                if !sin_leer && pr.entrada.write_all(freno.as_bytes()).and_then(|_| pr.entrada.flush()).is_ok() {
                    // Hasta que cierre su turno (su «result»), para que no se cruce con la orden siguiente.
                    let limite = std::time::Instant::now() + std::time::Duration::from_millis(2_500);
                    while std::time::Instant::now() < limite {
                        if !pr.compartido.ocupado.load(Ordering::SeqCst) {
                            return;
                        }
                        thread::sleep(std::time::Duration::from_millis(15));
                    }
                }
            }
            // Si no respondió: se cierra y se retoma la misma conversación.
            if let Some(viejo) = p.take() {
                self.recordar_sesion(&viejo);
                viejo.cerrar();
            }
            let _ = self.vivo(&mut p);
        }
    }

    fn olvidar(&self) {
        if let Ok(mut u) = self.ultima_sesion.lock() {
            *u = None;
        }
        if let Ok(mut p) = self.proceso.lock() {
            let ocupado = p.as_ref().is_some_and(|pr| pr.compartido.ocupado.load(Ordering::SeqCst));
            if ocupado {
                return;
            }
            if let Some(viejo) = p.take() {
                viejo.cerrar();
            }
            let _ = self.vivo(&mut p);
        }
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

impl Drop for ClaudeCode {
    fn drop(&mut self) {
        if let Ok(mut p) = self.proceso.lock() {
            if let Some(viejo) = p.take() {
                viejo.cerrar();
            }
        }
    }
}

#[cfg(test)]
mod entrada {
    /// Con Claude Code instalado: da el enlace sin abrir el navegador y, al soltarlo, se cierra.
    /// `cargo test -p cerebro -- --ignored claude_da_el_enlace`
    #[test]
    #[ignore = "usa el Claude Code de este PC"]
    fn claude_da_el_enlace() {
        let programa = super::buscar_ejecutable("").expect("Claude Code");
        assert!(super::sesion_iniciada(&programa).is_some());
        let enlace = super::entrar_con_codigo(&programa).unwrap().enlace(std::time::Duration::from_secs(20)).unwrap();
        assert!(enlace.starts_with("https://claude.com/") && enlace.contains("state="));
    }
}
