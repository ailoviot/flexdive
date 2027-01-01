//! El controlador: une la interfaz con la sesión (núcleo) y con los adaptadores (cerebro, voz, manos).
//! Vive en el hilo de la interfaz; los demás hilos le hablan con `enviar`.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use cerebro::claude_code::{Ajustes, ClaudeCode};
use cerebro::{AlEvento, Captura, Cerebro, Pedido};
use manos::medios::{self, AccionMedio, Volumen};
use nucleo::conversacion::{self, Dicho};
use nucleo::oido_corregido::{ENTRE_PROGRAMAS, ENTRE_VENTANAS, el_que_suena};
use nucleo::quien::{self, Voces};
use nucleo::textos::{Clave, con, t};
use nucleo::{AccionLocal, Config, Efecto, Entrada, EventoCerebro, Fase, Idioma, Quien, Sesion};
use plataforma::procesos::ejecutable;
use slint::winit_030::winit::event::WindowEvent;
use slint::winit_030::{EventResult, WinitWindowAccessor};
use slint::{ComponentHandle, Timer, TimerMode};
use voz::fish::AjustesFish;
use voz::natural::AjustesNatural;
use voz::{AjustesBoca, AjustesOido, Boca, EventoOido, FalloOido, Oido};

use crate::{Principal, VentanaAjustes};
use crate::atajo::{self, Registrado, SinAtajo};
use crate::raton::{self, Raton};
use crate::rutas::Rutas;
use crate::ventana::{self, Modo};

mod actualizacion;
mod barra;
mod dibujo;
mod gestos;
mod ia;
mod oidos;
mod opencode;
mod preferencias;
mod suscripcion;
mod recetas;
mod voces;
mod relevo;

thread_local! {
    static CONTROL: RefCell<Option<Controlador>> = const { RefCell::new(None) };
}

/// Corre `f` con el controlador, en el hilo de la interfaz. Si ya está ocupado, lo deja para enseguida.
pub fn con_control(f: impl FnOnce(&mut Controlador) + 'static) {
    CONTROL.with(|c| match c.try_borrow_mut() {
        Ok(mut g) => {
            if let Some(ctl) = g.as_mut() {
                f(ctl);
            }
        }
        Err(_) => Timer::single_shot(Duration::ZERO, move || con_control(f)),
    });
}

/// Desde cualquier hilo.
pub fn enviar(f: impl FnOnce(&mut Controlador) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || con_control(f));
}

pub fn iniciar(ui: Principal, ajustes: VentanaAjustes, rutas: Rutas) {
    let c = Controlador::nuevo(ui, ajustes, rutas);
    CONTROL.with(|g| *g.borrow_mut() = Some(c));
    // En «Automático», el recomendado se revisa al arrancar (en su hilo): un modelo mejor entra sin abrir los ajustes.
    con_control(|c| c.revisar_modelos_al_arrancar());
}

// ───────────── el hilo del cerebro ─────────────

/// Lo que hace el hilo del cerebro, una cosa detrás de otra: así un freno nunca se cruza con una orden.
enum Tarea {
    Preparar(Arc<dyn Cerebro>),
    Detener(Arc<dyn Cerebro>),
    Olvidar(Arc<dyn Cerebro>),
    Descansar(Arc<dyn Cerebro>),
    Pedir { cerebro: Arc<dyn Cerebro>, id: u64, texto: String, mirar: bool },
    /// Una orden de dibujo a uno de los dibujantes (`cual`).
    Dictar { cerebro: Arc<dyn Cerebro>, id: u64, cual: usize, texto: String },
    /// Lo que dijiste mientras trabajaba: se le pasa sin frenarlo.
    Agregar { cerebro: Arc<dyn Cerebro>, texto: String },
}

fn hilo_del_cerebro(corrida: Arc<AtomicU64>) -> Sender<Tarea> {
    let (tx, rx) = mpsc::channel::<Tarea>();
    thread::spawn(move || {
        for tarea in rx {
            match tarea {
                Tarea::Preparar(c) => c.preparar(),
                Tarea::Detener(c) => c.detener(),
                Tarea::Olvidar(c) => c.olvidar(),
                Tarea::Descansar(c) => c.descansar(),
                Tarea::Agregar { cerebro, texto } => {
                    // Si justo terminó su turno, ya no lo puede leer: va como orden nueva (con la misma conversación).
                    if cerebro.agregar(texto.clone()).is_err() {
                        enviar(move |c| c.agregado_sin_leer(texto));
                    }
                }
                Tarea::Dictar { cerebro, id, cual, texto } => {
                    if corrida.load(Ordering::SeqCst) != id {
                        continue;
                    }
                    let al_evento: AlEvento = Box::new(move |e| enviar(move |c| c.del_dibujante(id, cual, e)));
                    if let Err(e) = cerebro.pedir(Pedido { texto, captura: None }, al_evento) {
                        let m = e.to_string();
                        enviar(move |c| c.del_dibujante(id, cual, EventoCerebro::Fallo(m)));
                    }
                }
                Tarea::Pedir { cerebro, id, texto, mirar } => {
                    // Si un adelanto está abriendo algo, la orden va ya, sin captura: el modelo piensa mientras se abre
                    // (antes se esperaban hasta 2 s a capturarlo) y su plan espera la ventana con esperar_ventana.
                    let captura = if mirar { capturar(60) } else { None };
                    // Si mientras tanto lo frenaste o le diste otra orden, esta ya no va.
                    if corrida.load(Ordering::SeqCst) != id {
                        continue;
                    }
                    let al_evento: AlEvento = Box::new(move |e| enviar(move |c| c.del_cerebro(id, e)));
                    if let Err(e) = cerebro.pedir(Pedido { texto, captura }, al_evento) {
                        let m = e.to_string();
                        enviar(move |c| c.del_cerebro(id, EventoCerebro::Fallo(m)));
                    }
                }
            }
        }
    });
    tx
}

/// Tu pantalla, tal como la verá el cerebro (flexDive no sale: está protegida). `espera_ms` deja que Windows
/// aplique la protección y devuelva el foco a tu ventana (o que termine de abrirse lo que se adelantó).
fn capturar(espera_ms: u64) -> Option<Captura> {
    // En las pruebas automáticas, la pantalla no sale de este PC.
    if std::env::var_os("FLEXDIVE_SIN_PANTALLA").is_some() {
        return None;
    }
    thread::sleep(Duration::from_millis(espera_ms));
    let (jpeg, marco) = manos::sistema::capturar(manos::herramientas::LADO_CAPTURA).ok()?;
    // Si te vas a otra ventana mientras la IA piensa, las manos vuelven a esta antes de actuar.
    manos::trabajo::apuntar();
    let ventana_activa = manos::sistema::ventana_activa()
        .filter(|v| !v.programa.eq_ignore_ascii_case(&ejecutable("flexdive")))
        .map(|v| v.titulo)
        .unwrap_or_default();
    Some(Captura { jpeg, ancho: marco.ancho, alto: marco.alto, ventana_activa })
}

// ───────────── el controlador ─────────────

pub struct Controlador {
    ui: Principal,
    /// La ventana de ajustes y de la bienvenida (con su propio global `Preferencias`).
    ajustes_ui: VentanaAjustes,
    rutas: Rutas,
    config: Config,
    config_fecha: Option<SystemTime>,
    sesion: Sesion,
    cerebro: Result<Arc<dyn Cerebro>, String>,
    tareas: Sender<Tarea>,
    /// Cada pedido al cerebro tiene su número; lo que llegue de uno viejo se descarta.
    corrida: Arc<AtomicU64>,
    /// La IA que dibuja y el hilo que pinta.
    dibujante: dibujo::Dibujante,
    /// El proceso del cerebro tiene una orden entre manos (hasta su final o su fallo).
    cerebro_ocupado: bool,
    /// Cuándo dio el cerebro la última señal de vida y si fue el inicio de una herramienta (que puede tardar).
    /// Sin señales, la IA se da por caída (sin conexión): se avisa y se frena, para que lo que digas después no se
    /// encole en un turno muerto.
    ultima_senal: Option<(Instant, bool)>,
    /// Hay una conversación abierta que la próxima orden continuaría.
    conversacion_viva: bool,
    /// Con frases grabadas (FLEXDIVE_OIDO_PRUEBA): anota cada cosa que llega del oído.
    depurar_oido: bool,
    boca: Boca,
    oido: Oido,
    /// La conversación por voz está abierta: el micrófono escucha y cada frase es una orden más.
    conversando: bool,
    /// Fuera de una conversación, el micrófono queda atento a su nombre: «Luna, abre Paint» la abre sin tocar nada.
    atento: bool,
    /// Apagaste el micrófono (o falló): no queda atento hasta que la vuelvas a llamar.
    sin_atento: bool,
    /// Cortes seguidos del oído y el reloj que lo vuelve a abrir.
    fallos_oido: u32,
    reabrir_oido: Timer,
    /// Estás hablando (la frase aún no llega).
    oyendo: bool,
    /// El micrófono cancela el eco: se le puede hablar encima mientras habla (y lo que suena en el PC no se oye).
    eco_cancelado: bool,
    /// La última vez que pasó algo en la conversación (tras un rato en silencio, deja de escuchar).
    ultima_actividad: Instant,
    /// Suena algo (música, un vídeo): solo cuentan las frases que empiezan con el nombre del asistente.
    suena: bool,
    /// flexDive acaba de poner algo a sonar: cuenta como «suena» aunque Windows aún no lo diga.
    suena_hasta: Option<Instant>,
    /// Lo que iba a decir mientras hablabas: lo dice cuando termines (nunca te habla encima).
    voz_pendiente: Option<String>,
    /// Ya se explicó en esta conversación que hay que decir el nombre.
    nombre_explicado: bool,
    /// El freno lo pidió tu voz («para») o el botón Detener: se sigue escuchando.
    freno_por_voz: bool,
    /// Alguien empezó a hablar mientras ella hablaba: su voz quedó en pausa hasta saber si era para ella.
    pausada: Option<Instant>,
    /// Lo último que dijo en voz alta (para reconocer su propia voz si vuelve por el micrófono).
    ultimo_dicho: String,
    /// Cuándo dejó de hablar por última vez (terminó o se calló).
    callo_en: Option<Instant>,
    /// La frase que estás diciendo empezó mientras ella hablaba (o justo al terminar): puede ser su eco.
    empezo_hablando: bool,
    /// Se oyen voces que no son para ella (lo juzgó el cerebro dos veces): solo cuentan las frases con su nombre.
    voces_de_fondo: bool,
    /// Con la escucha abierta se coló demasiada charla: hasta entonces hace falta su nombre.
    con_nombre_hasta: Option<Instant>,
    /// La última orden llegó sin nombrarla y sin haber hablado antes: el cerebro la mira con más cuidado.
    sin_nombrarla: Option<Instant>,
    /// Frases y palabras oídas en reposo que no eran para ella, y cuándo se anotaron por última vez.
    descartadas: (usize, usize),
    descartadas_en: Option<Instant>,
    /// Te habló con otra voz sonando (la tele): hasta entonces, oír que «alguien habla» no la hace callar ni esperar.
    voz_de_fondo_hasta: Option<Instant>,
    /// Cuándo se despertó al cerebro por oír hablar (no en cada frase).
    desperto: Option<Instant>,
    /// El programa de llamadas que tenía abierto el micrófono al empezar la última frase.
    en_llamada: Option<String>,
    /// Frases de esta conversación que parecían de fondo (la tele, otra charla): a la segunda, solo con su nombre.
    fondo_oido: u32,
    reloj_conversacion: Timer,
    habla: u64,
    modo: Modo,
    /// Último tamaño dado a la ventana (lógico).
    tamano: Option<(f32, f32)>,
    /// Escondida porque hay un programa a pantalla completa.
    escondida: bool,
    atajo: String,
    atajo_registrado: Option<Registrado>,
    inicio: Instant,
    /// La ventana en la que estabas antes de llamar a flexDive.
    previa: Option<isize>,
    plegar: Timer,
    encoger: Timer,
    barra: barra::Barra,
    /// Tras un rato sin órdenes, el cerebro se apaga (y olvida la conversación) para no ocupar memoria.
    descanso: Timer,
    vigia: Timer,
    /// Texto propio de la app (saludo, avisos) cuando la sesión no tiene nada que decir.
    nota: Option<(Quien, String)>,
    primera_vez: bool,
    /// La muestra de voz que suena en los ajustes (las viejas no tocan el panel).
    muestra: u64,
    /// Cuándo empezó a sonar la última muestra de voz de los ajustes (no es una llamada aunque diga su nombre).
    muestra_en: Option<Instant>,
    /// Lo escrito en los ajustes se aplica cuando dejas de escribir un momento.
    textos: Timer,
    /// Cambiaste el asistente mientras trabajaba: el cerebro lo toma al terminar.
    cerebro_viejo: bool,
    /// Cerraste la bienvenida sin ponerle nombre: no vuelve a abrirse hasta el próximo arranque.
    bienvenida_cerrada: bool,
    /// Las salidas de sonido que se mostraron en los ajustes (para saber cuál tocaste).
    salidas: Vec<voz::salidas::Salida>,
    /// Las voces que conoce (ver `control/voces.rs`).
    voces: Voces,
    /// La última petición que descartó por no conocer la voz: si la repiten, era para ella.
    descarto: Option<(String, Instant)>,
    /// La última orden suya que atendió: repetirla («siguiente presentación») sigue siendo para ella.
    atendida: Option<(String, Instant)>,
    /// Cuándo se oyó por última vez a otra persona hablando (más que una palabra suelta).
    ajena_en: Option<Instant>,
    /// Cuándo se mostró que diga su nombre, para que aprenda su voz.
    pedido_el_nombre: Option<Instant>,
    /// Quién sigue si el modelo se queda sin cupo.
    relevador: relevo::Relevador,
    /// La versión nueva, si salió una.
    actualizacion: actualizacion::Actualizacion,
    /// Los oídos que se están bajando.
    oidos: oidos::Oidos,
}

/// Con tanta voz seguida ya no es alguien pidiéndole algo: es la tele o una charla (una frase se corta a los 20 s).
const SEGUNDOS_VOZ_SIN_PARAR: f32 = 15.0;
/// Lo que se espera para volver a abrir el oído tras cada corte seguido.
const ESPERAS_OIDO: [Duration; 3] = [Duration::from_secs(1), Duration::from_secs(2), Duration::from_secs(5)];
/// Dudas seguidas que no eran para ella tras las que ya no se pregunta por las siguientes.
const DUDAS_EN_VANO: u32 = 2;
/// Tras atender a su dueño, lo que diga en este rato continúa esa tarea aunque no tenga forma de orden.
const SIGUE_LA_TAREA: Duration = Duration::from_secs(45);
/// Ya en reposo, durante este rato aún entiende «hazlo más grande» o «ciérralo» sin que la nombre.
const AUN_CON_ELLA: Duration = Duration::from_secs(5 * 60);
/// Si otra persona habló hace menos de esto, puede estar contestándole a ella.
const OTRA_PERSONA: Duration = Duration::from_secs(12);
/// Cuánto se da por sonando la tele después de que la llames con ella puesta.
const VOZ_DE_FONDO: Duration = Duration::from_secs(120);
/// Sin ninguna señal de la IA durante este tiempo, se da por caída (los modelos lentos piensan hasta ~30 s).
const SIN_SENALES_IA: Duration = Duration::from_secs(40);
/// Un agente que escribe una página entera sin ir avisando.
const ESCRIBE_LARGO: Duration = Duration::from_secs(90);
/// Mientras las manos hacen algo (un plan largo, una espera) se le da más margen.
const SIN_SENALES_HERRAMIENTA: Duration = Duration::from_secs(120);

fn nueva_sesion(c: &Config) -> Sesion {
    let mut s = Sesion::nueva(c.idioma, &c.asistente, c.voz.hablar, c.cerebro.minutos_de_memoria);
    s.sin_preguntar(c.sin_preguntar);
    s.aguantar_ruidos(if c.voz.atento_al_nombre && c.voz.sin_nombre { 4 } else { 2 });
    s
}

/// El cerebro elegido en la pestaña IA: tu Claude Code, OpenCode (por ACP), un servicio compatible con OpenAI
/// (con tu clave) u otro agente ACP. Todos detrás del mismo puerto: el resto de la app no sabe cuál piensa.
fn armar_cerebro(c: &Config, rutas: &Rutas) -> Result<Arc<dyn Cerebro>, String> {
    armar_con(c, rutas, cerebro::instrucciones::para(c))
}

/// La sección «IA» de los ajustes.
const PESTANA_IA: i32 = 4;

/// Lo mismo, con otras instrucciones (la IA que dibuja).
fn armar_con(c: &Config, rutas: &Rutas, instrucciones: String) -> Result<Arc<dyn Cerebro>, String> {
    let opcional = |s: &str| Some(s.trim().to_string()).filter(|m| !m.is_empty());
    let modelo = nucleo::ajustes::modelo_vigente(&c.cerebro);
    match c.cerebro.tipo.trim() {
        "opencode" => {
            let exe = crate::agentes::opencode(&rutas.agentes).ok_or("falta instalar OpenCode: pulsa «Instalar» en la pestaña IA de los ajustes")?;
            let mut a = cerebro::acp::Ajustes::opencode(
                exe,
                rutas.manos.clone(),
                rutas.registro.clone(),
                rutas.cerebro.join("opencode"),
                opcional(&modelo),
                instrucciones,
            );
            a.esfuerzo = opcional(&c.cerebro.esfuerzo);
            a.aparte = Some(nucleo::dibujo::instrucciones());
            Ok(Arc::new(cerebro::acp::Acp::nuevo(a)))
        }
        "api" => {
            let url = nucleo::ajustes::url_limpia(&c.cerebro.api_url);
            if url.is_empty() {
                return Err("elige un servicio en la pestaña IA de los ajustes".into());
            }
            if modelo.is_empty() {
                return Err("elige un modelo en la pestaña IA de los ajustes".into());
            }
            Ok(Arc::new(cerebro::api::Api::nueva(cerebro::api::Ajustes {
                clave: ia::clave_api(&url),
                url,
                modelo,
                esfuerzo: opcional(&c.cerebro.esfuerzo),
                instrucciones,
                manos: rutas.manos.clone(),
                registro: rutas.registro.clone(),
                carpeta: rutas.cerebro.join("api"),
                ..Default::default()
            })))
        }
        t if nucleo::agentes::es_acp(t) => {
            let ajustes = cerebro::acp::Ajustes { instrucciones, ..ajustes_de_agente(c, rutas, t, true)? };
            Ok(Arc::new(cerebro::acp::Acp::nuevo(ajustes)))
        }
        "acp" => {
            let partes = partir_comando(&c.cerebro.acp_comando);
            let (exe, argumentos) = partes.split_first().ok_or("escribe el comando del agente ACP")?;
            let exe = buscar_en_path(exe).ok_or_else(|| format!("no encuentro «{exe}»"))?;
            Ok(Arc::new(cerebro::acp::Acp::nuevo(cerebro::acp::Ajustes {
                ejecutable: exe,
                argumentos: argumentos.to_vec(),
                entorno: Vec::new(),
                manos: rutas.manos.clone(),
                registro: rutas.registro.clone(),
                carpeta: rutas.cerebro.join("acp"),
                modelo: opcional(&modelo),
                esfuerzo: opcional(&c.cerebro.esfuerzo),
                instrucciones,
                aparte: Some(nucleo::dibujo::instrucciones()),
            })))
        }
        _ => {
            let ejecutable = crate::agentes::claude(&rutas.agentes, &c.cerebro.ejecutable).ok_or_else(|| t(c.idioma, Clave::SinCerebro).to_string())?;
            Ok(Arc::new(ClaudeCode::nuevo(Ajustes {
                ejecutable,
                manos: rutas.manos.clone(),
                modelo: opcional(&modelo),
                esfuerzo: opcional(&c.cerebro.esfuerzo),
                instrucciones: format!("{instrucciones}\n\n{}", manos::herramientas::instrucciones()),
                carpeta: rutas.cerebro.clone(),
                registro: rutas.registro.clone(),
            })))
        }
    }
}

/// Cómo arrancar un agente de suscripción instalado (ChatGPT con Codex, Gemini con Antigravity…): su programa,
/// las manos por MCP y, si `con_modelo`, el modelo elegido (para revisarlo o entrar, el suyo por defecto).
fn ajustes_de_agente(c: &Config, rutas: &Rutas, id: &str, con_modelo: bool) -> Result<cerebro::acp::Ajustes, String> {
    let a = nucleo::agentes::buscar(id).ok_or_else(|| format!("no conozco el agente «{id}»"))?;
    let instalado = crate::agentes::instalado(&rutas.agentes, a.id)
        .ok_or_else(|| format!("falta instalar {} de {}: pulsa «Instalar» en la pestaña IA de los ajustes", a.herramienta, a.empresa))?;
    let (ejecutable, argumentos, entorno) = crate::agentes::comando(&instalado)?;
    let modelo = nucleo::ajustes::modelo_vigente(&c.cerebro);
    Ok(cerebro::acp::Ajustes {
        ejecutable,
        argumentos,
        entorno,
        manos: rutas.manos.clone(),
        registro: rutas.registro.clone(),
        carpeta: rutas.cerebro.join(a.id),
        modelo: Some(modelo).filter(|m| con_modelo && !m.trim().is_empty()),
        esfuerzo: Some(c.cerebro.esfuerzo.trim().to_string()).filter(|e| !e.is_empty()),
        instrucciones: cerebro::instrucciones::para(c),
        aparte: Some(nucleo::dibujo::instrucciones()),
    })
}

/// «gemini --experimental-acp» o «"C:\Program Files\x\agente.exe" acp» → el programa y sus argumentos.
fn partir_comando(comando: &str) -> Vec<String> {
    let mut partes = Vec::new();
    let mut actual = String::new();
    let mut comillas = false;
    for ch in comando.trim().chars() {
        match ch {
            '"' => comillas = !comillas,
            c if c.is_whitespace() && !comillas => {
                if !actual.is_empty() {
                    partes.push(std::mem::take(&mut actual));
                }
            }
            c => actual.push(c),
        }
    }
    if !actual.is_empty() {
        partes.push(actual);
    }
    partes
}

/// Un programa por su ruta o por su nombre en el PATH (con o sin «.exe»).
fn buscar_en_path(programa: &str) -> Option<std::path::PathBuf> {
    let p = std::path::PathBuf::from(programa);
    if p.is_file() {
        return Some(p);
    }
    let rutas = std::env::var_os("PATH")?;
    std::env::split_paths(&rutas).flat_map(|d| [d.join(programa), d.join(ejecutable(programa))]).find(|p| p.is_file())
}

fn fecha(ruta: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(ruta).and_then(|m| m.modified()).ok()
}

fn numero_fase(f: Fase) -> i32 {
    match f {
        Fase::Reposo => 0,
        Fase::Escuchando => 1,
        Fase::Pensando => 2,
        Fase::Actuando => 3,
        Fase::Permiso => 4,
        Fase::Hablando => 5,
    }
}

fn numero_quien(q: Quien) -> i32 {
    match q {
        Quien::Nadie => 0,
        Quien::Persona => 1,
        Quien::Asistente => 2,
        Quien::Paso => 3,
        Quien::Aviso => 4,
    }
}

/// ¿Suena algo (música, un vídeo) en el PC?
fn algo_suena() -> bool {
    medios::listar().map(|l| l.iter().any(|m| m.sonando)).unwrap_or(false)
}

/// Órdenes que se cumplen aquí mismo, sin gastar la IA.
fn local(accion: &AccionLocal) -> Result<bool, String> {
    hacer_local(accion).map_err(|e| e.to_string())
}

/// «notepad», «mspaint», «calc»: un programa por su nombre (no una web, un archivo ni una ruta).
fn es_programa(objetivo: &str) -> bool {
    !objetivo.contains("://") && !objetivo.contains(['.', '\\', '/', ':'])
}

/// Trae al frente la ventana que ya se llama así (`None` si no hay ninguna abierta).
fn traer_si_esta(nombre: &str) -> Option<anyhow::Result<()>> {
    let c = manos::sistema::buscar_ventanas(nombre).into_iter().next()?;
    Some(manos::sistema::enfocar(c.ventana.id).map(|_| ()))
}

fn hacer_local(accion: &AccionLocal) -> anyhow::Result<bool> {
    use manos::sistema;
    let medio = |a| medios::controlar(a, None).map(|n| n > 0);
    let volumen = |v, veces| medios::volumen(v, veces).map(|_| true);
    match accion {
        AccionLocal::Pausar => medio(AccionMedio::Pausar),
        AccionLocal::Reanudar => medio(AccionMedio::Reproducir),
        AccionLocal::Siguiente => medio(AccionMedio::Siguiente),
        AccionLocal::Anterior => medio(AccionMedio::Anterior),
        AccionLocal::SubirVolumen => volumen(Volumen::Subir, 5),
        AccionLocal::BajarVolumen => volumen(Volumen::Bajar, 5),
        AccionLocal::Silenciar => volumen(Volumen::Silenciar, 1),
        // Si ya está abierto, se trae al frente (no se abre otro); si no, se abre.
        // Un programa, primero como en el menú Inicio («Bloc de notas»), que sabe si ya está abierto: en algunos Windows
        // el viejo «notepad» solo da «Error del sistema». Una web o una ruta, directo.
        AccionLocal::Abrir { objetivo, nombre } => match es_programa(objetivo).then(|| sistema::abrir_programa(nombre)) {
            Some(Ok(Some(_))) => Ok(true),
            _ => {
                // Su programa, si lo tiene; luego su pestaña, aunque no sea la que se ve, sin cambiarle la página.
                let programa = sistema::buscar_ventanas(nombre).into_iter().find(|c| !c.pestana);
                if programa.is_some_and(|c| sistema::enfocar(c.ventana.id).is_ok()) || matches!(manos::navegador::ir(objetivo, true), Ok(Some(_))) {
                    return Ok(true);
                }
                sistema::abrir(objetivo, None).map(|_| true)
            }
        },
        // Cualquier programa del menú Inicio, sin teclear nada; si no hay ninguno, lo decide el cerebro.
        AccionLocal::AbrirPrograma { nombre } => match sistema::abrir_programa(nombre)? {
            Some(_) => Ok(true),
            None if matches!(traer_si_esta(nombre), Some(Ok(()))) => Ok(true),
            // El oído lo escribió como suena («Payne»): el programa que suena así, sin gastar la IA.
            _ => {
                let programas = sistema::programas();
                match el_que_suena(nombre, programas.iter().map(|p| p.nombre.as_str()), ENTRE_PROGRAMAS) {
                    Some(p) => sistema::abrir_programa(p).map(|p| p.is_some()),
                    None => Ok(false),
                }
            }
        },
        // El primer vídeo de la búsqueda, directo (≈ 0,6 s); si YouTube no responde, lo hace el cerebro.
        AccionLocal::ReproducirYouTube { consulta } => match manos::youtube::primer_video(consulta) {
            Ok(Some(url)) => sistema::abrir(&url, None).map(|_| true),
            _ => Ok(false),
        },
        // La ventana al frente; si no está abierta, se abre.
        AccionLocal::Mostrar { nombre, abrir } => match sistema::buscar_ventanas(nombre).first() {
            Some(c) => sistema::enfocar(c.ventana.id).map(|_| true),
            None if manos::navegador::mostrar(nombre).unwrap_or(false) => Ok(true),
            None => abrir.as_deref().map_or(Ok(false), hacer_local),
        },
        AccionLocal::Cerrar { nombre } => cerrar_ventanas(nombre, false),
        AccionLocal::CerrarSinGuardar { nombre } => cerrar_ventanas(nombre, true),
        AccionLocal::QuitarLoQueSuena => quitar_lo_que_suena(),
        AccionLocal::Pantalla(g) => gestos::hacer(g),
        AccionLocal::Serie(lista) => {
            for a in lista {
                if !hacer_local(a)? {
                    return Ok(false);
                }
                thread::sleep(Duration::from_millis(150));
            }
            Ok(true)
        }
    }
}

/// «Cierra esa canción»: lo que suena se va. Si es la pestaña de delante de un navegador, se cierra esa pestaña
/// (Ctrl+W, y solo si de verdad quedó delante); si no, se pausa. `Ok(false)`: no sonaba nada.
fn quitar_lo_que_suena() -> anyhow::Result<bool> {
    use manos::dominio::Tecla;
    use manos::sistema;
    let suenan: Vec<medios::Medio> = medios::listar()?.into_iter().filter(|m| m.sonando).collect();
    if suenan.is_empty() {
        return Ok(false);
    }
    let ventanas = sistema::ventanas();
    for m in &suenan {
        let cerrada = match sistema::pestana_que_suena(&m.titulo, &ventanas) {
            Some(v) => {
                sistema::enfocar(v.id)?;
                let delante = sistema::ventana_de_delante().is_some_and(|c| c.ventana.id == v.id);
                if delante {
                    sistema::pulsar(&[Tecla::Ctrl, Tecla::Caracter('w')], 1)?;
                    sistema::anotar("QUITADO", &format!("pestaña «{}»", m.titulo));
                }
                delante
            }
            None => false,
        };
        if !cerrada {
            let filtro = if m.titulo.trim().is_empty() { &m.app } else { &m.titulo };
            medios::controlar(AccionMedio::Pausar, Some(filtro))?;
        }
    }
    Ok(true)
}

/// Las ventanas abiertas cuyo programa suena como lo oído («pay» → Paint): por el final del título, donde Windows pone el
/// programa, o por su ejecutable.
fn ventanas_que_suenan(nombre: &str) -> Vec<manos::sistema::Coincidencia> {
    let abiertas = manos::sistema::ventanas();
    let nombres = abiertas.iter().flat_map(|v| {
        let del_titulo = v.titulo.rsplit([':', '-', '–', '—']).next().unwrap_or_default().trim();
        [del_titulo, v.programa.trim_end_matches(".exe")]
    });
    el_que_suena(nombre, nombres, ENTRE_VENTANAS).map(manos::sistema::buscar_ventanas).unwrap_or_default()
}

/// Cierra las ventanas que se llaman así (vacío: la de delante). `sin_guardar`: si preguntan por los cambios,
/// pulsa «No guardar»; si en alguna no aparece ese botón, `Ok(false)` (lo termina el cerebro).
fn cerrar_ventanas(nombre: &str, sin_guardar: bool) -> anyhow::Result<bool> {
    use manos::sistema;
    // Una web: todas sus pestañas, también las que no se ven. Si además es un programa abierto, se cierra el programa.
    let es_programa = |n: &str| sistema::buscar_ventanas(n).iter().any(|c| !c.pestana);
    if !nombre.is_empty() && !es_programa(nombre) && manos::navegador::cerrar(nombre)? > 0 {
        return Ok(true);
    }
    let lista = if nombre.is_empty() {
        sistema::ventana_de_delante().into_iter().collect()
    } else {
        match sistema::buscar_ventanas(nombre) {
            v if v.is_empty() => ventanas_que_suenan(nombre),
            v => v,
        }
    };
    if lista.is_empty() {
        return Ok(false);
    }
    for c in lista {
        if c.pestana {
            // En un navegador solo se ve la pestaña de delante: se cierra esa, no todo el navegador.
            sistema::enfocar(c.ventana.id)?;
            sistema::pulsar(&[manos::dominio::Tecla::Ctrl, manos::dominio::Tecla::Caracter('w')], 1)?;
            break;
        }
        if !sin_guardar {
            sistema::cerrar(c.ventana.id)?;
        } else if !sistema::cerrar_sin_guardar(c.ventana.id)? {
            return Ok(false);
        }
    }
    Ok(true)
}

impl Controlador {
    fn nuevo(ui: Principal, ajustes_ui: VentanaAjustes, rutas: Rutas) -> Controlador {
        let voces = voces::cargar(&rutas.config);
        let carga = rutas.cargar_config();
        let config = carga.config;
        let corrida = Arc::new(AtomicU64::new(0));
        let mut c = Controlador {
            sesion: {
                let mut s = nueva_sesion(&config);
                s.poner_recetas(recetas::cargar(&rutas.config));
                s
            },
            cerebro: Err(String::new()),
            tareas: hilo_del_cerebro(corrida.clone()),
            dibujante: dibujo::Dibujante::nuevo(corrida.clone()),
            corrida,
            cerebro_ocupado: false,
            ultima_senal: None,
            conversacion_viva: false,
            depurar_oido: std::env::var_os("FLEXDIVE_OIDO_PRUEBA").is_some(),
            config_fecha: fecha(&rutas.config),
            atajo: config.atajo.clone(),
            config,
            ui,
            ajustes_ui,
            rutas,
            boca: Boca::nueva(),
            oido: Oido::nuevo(),
            conversando: false,
            atento: false,
            sin_atento: false,
            fallos_oido: 0,
            reabrir_oido: Timer::default(),
            oyendo: false,
            eco_cancelado: false,
            ultima_actividad: Instant::now(),
            suena: false,
            suena_hasta: None,
            voz_pendiente: None,
            nombre_explicado: false,
            freno_por_voz: false,
            pausada: None,
            ultimo_dicho: String::new(),
            callo_en: None,
            empezo_hablando: false,
            voces_de_fondo: false,
            con_nombre_hasta: None,
            voces,
            pedido_el_nombre: None,
            descarto: None,
            atendida: None,
            ajena_en: None,
            sin_nombrarla: None,
            descartadas: (0, 0),
            descartadas_en: None,
            voz_de_fondo_hasta: None,
            desperto: None,
            en_llamada: None,
            fondo_oido: 0,
            reloj_conversacion: Timer::default(),
            habla: 0,
            modo: Modo::Punto,
            tamano: None,
            escondida: false,
            atajo_registrado: None,
            inicio: Instant::now(),
            previa: None,
            plegar: Timer::default(),
            encoger: Timer::default(),
            descanso: Timer::default(),
            vigia: Timer::default(),
            nota: carga.error.map(|e| (Quien::Aviso, e)),
            primera_vez: carga.primera_vez,
            muestra: 0,
            muestra_en: None,
            textos: Timer::default(),
            cerebro_viejo: false,
            bienvenida_cerrada: false,
            salidas: Vec::new(),
            relevador: relevo::Relevador::default(),
            actualizacion: actualizacion::Actualizacion::default(),
            oidos: oidos::Oidos::default(),
            barra: barra::Barra::default(),
        };
        c.poner_cerebro();
        c.boca.al_avisar(|m| manos::sistema::anotar("VOZ", &m));
        c.ajustar_boca();
        c.conectar();
        c.aplicar_config_a_ui();
        c
    }

    fn conectar(&self) {
        let ui = &self.ui;
        ui.on_enviar(|texto| con_control(move |c| c.enviar_orden(texto.to_string())));
        ui.on_hablar(|| con_control(|c| c.alternar_escucha()));
        ui.on_escribiendo(|| con_control(|c| c.escribiendo()));
        ui.on_responder(|si| con_control(move |c| c.responder(si)));
        // El punto se abre en pastilla: la zona que recibe tus clics crece con ella.
        ui.on_cambio_medida(|| con_control(|c| c.medir_la_linea()));
        ui.on_punto_encima(|_| con_control(|c| c.actualizar_raton()));
        ui.on_cerrar(|| con_control(|c| c.cerrar(true)));
        ui.on_alternar_ajustes(|| con_control(|c| c.alternar_ajustes()));
        ui.on_alternar_atento(|| con_control(|c| c.alternar_atento()));
        ui.on_alternar_sin_preguntar(|| con_control(|c| c.alternar_sin_preguntar()));
        ui.on_elegir_rapidez(|i| con_control(move |c| c.elegir_rapidez(i)));
        ui.on_abrir_ajustes(|i| con_control(move |c| c.abrir_ajustes_en(i)));
        // La ventana de ajustes: lo mismo que antes hacía el panel bajo la cápsula.
        let a = &self.ajustes_ui;
        a.on_elegir_idioma(|i| con_control(move |c| c.elegir_idioma(i)));
        a.on_alternar_voz(|| con_control(|c| c.alternar_voz()));
        a.on_abrir_registro(|| con_control(|c| c.abrir_registro()));
        a.on_abrir_archivo(|| con_control(|c| c.abrir_configuracion()));
        a.on_salir(|| con_control(|c| c.salir("botón Cerrar flexDive")));
        a.on_arrastrar(|| con_control(|c| ventana::arrastrar(c.ajustes_ui.window())));
        // Alt+F4 o cerrarla desde la barra de tareas: como «Listo» (o «por ahora», en la bienvenida).
        a.window().on_close_requested(|| {
            enviar(|c| c.cerrar_ventana_ajustes());
            slint::CloseRequestResponse::KeepWindowShown
        });
        ui.on_elegir_idioma(|i| con_control(move |c| c.elegir_idioma(i)));
        ui.on_alternar_voz(|| con_control(|c| c.alternar_voz()));
        ui.on_abrir_configuracion(|| con_control(|c| c.abrir_configuracion()));
        ui.on_abrir_registro(|| con_control(|c| c.abrir_registro()));
        ui.on_abrir_privacidad(|| con_control(|c| c.abrir_privacidad()));
        ui.on_salir(|| con_control(|c| c.salir("botón Cerrar flexDive")));
        ui.on_detener(|| con_control(|c| c.detener()));
        self.conectar_barra();
        self.conectar_preferencias();
        self.conectar_ia();
        self.conectar_suscripcion();
        self.conectar_opencode();
        self.conectar_actualizacion();
    }

    /// Ya con la ventana en pantalla: la deja como un punto arriba, registra el atajo y, si hace falta, avisa.
    pub fn arrancar(&mut self) {
        self.ui.window().on_winit_window_event(|_, evento| {
            if let WindowEvent::Focused(false) = evento {
                enviar(|c| c.perdio_foco());
            }
            EventResult::Propagate
        });
        let preparado = plataforma::preparar_escritorio();
        self.registrar_atajo();
        match preparado {
            Ok(false) => {}
            Ok(true) => self.nota = Some((Quien::Aviso, t(self.config.idioma, Clave::VuelveAEntrar).to_string())),
            Err(e) => manos::sistema::anotar("ERROR", &format!("no pude preparar el escritorio: {e:#}")),
        }
        // Tus clics llegan a la cápsula aunque deje pasar los de las manos.
        raton::vigilar(|r| enviar(move |c| c.del_raton(r)));
        if let Some(aviso) = self.recien_actualizada()
            && self.nota.is_none()
        {
            self.nota = Some((Quien::Asistente, aviso));
        }
        // Sin una IA todavía, la bienvenida va primero igual: al terminar lleva a elegirla.
        if self.nota.is_none() && self.config.nombre_elegido {
            if let Err(e) = &self.cerebro {
                self.nota = Some((Quien::Aviso, e.clone()));
            }
        }
        // En silencio, salvo la primera vez (se presenta) o si hay algo que arreglar. Mientras no le hayas
        // puesto nombre, se abre la bienvenida (idioma, nombre y voz).
        let hay_aviso = matches!(self.nota, Some((Quien::Aviso, _)));
        if !self.config.nombre_elegido {
            self.abrir_bienvenida();
        } else {
            if self.primera_vez && !hay_aviso {
                let saludo = self.saludo();
                self.decir(&saludo);
                self.nota = Some((Quien::Asistente, saludo));
            }
            self.poner_modo(if self.nota.is_some() { Modo::Estado } else { Modo::Punto });
            self.pintar();
        }
        if self.config.nombre_elegido && !self.hay_oido() {
            self.explicar_que_no_oye();
            self.poner_modo(Modo::Estado);
            self.pintar();
        }
        // Ya configurado, lista al momento: escucha por si dices su nombre (sin tocar nada) y el cerebro se va
        // despertando, para que la primera orden no espere su arranque.
        if self.config.nombre_elegido {
            self.revisar_atento();
            if self.atento && self.nota.is_none() {
                let aviso = con(self.sesion.idioma(), Clave::Atento, &self.config.asistente);
                self.avisar(Quien::Asistente, aviso);
            }
            self.calentar();
        }
        // Prueba con frases grabadas (FLEXDIVE_OIDO_PRUEBA): escucha desde el arranque (si está atenta a su
        // nombre, las frases le llegan igual y la prueba es esa).
        if std::env::var_os("FLEXDIVE_OIDO_PRUEBA").is_some() && !self.atento {
            self.empezar_conversacion();
        }
        self.vigia.start(TimerMode::Repeated, Duration::from_secs(1), || {
            con_control(|c| {
                c.mirar_config();
                // Tras un corte del oído manda su propia espera: si no, se reintentaría cada segundo sin fin.
                if !c.reabrir_oido.running() {
                    c.revisar_atento();
                }
                c.mirar_pantalla_completa();
                c.cerebro_al_dia();
                c.vigilar_cerebro();
                c.revisar_version_a_su_hora();
                c.revisar_oidos();
            })
        });
    }

    fn saludo(&self) -> String {
        t(self.sesion.idioma(), Clave::Saludo).replace("{x}", &self.config.asistente).replace("{y}", &self.atajo)
    }

    fn ahora(&self) -> u64 {
        self.inicio.elapsed().as_millis() as u64
    }

    // ───────────── cerebro ─────────────

    /// Arma el cerebro con la configuración actual (apagado: se enciende al llamarlo).
    fn poner_cerebro(&mut self) {
        if self.sesion.ocupada() {
            self.aplicar(Entrada::Freno);
        }
        self.cerebro = armar_cerebro(&self.config, &self.rutas);
        self.relevador.reiniciar(&self.config.cerebro);
        self.mirar_sesion_de_claude();
        self.cerebro_ocupado = false;
        self.conversacion_viva = false;
        if self.modo == Modo::Entrada {
            self.calentar();
        }
    }

    /// Enciende el cerebro mientras hablas o escribes (tarda ~1 s): la orden ya lo encuentra listo.
    fn calentar(&mut self) {
        if let Ok(c) = &self.cerebro {
            let _ = self.tareas.send(Tarea::Preparar(c.clone()));
        }
        self.preparar_reserva();
        if !self.cerebro_ocupado {
            self.programar_descanso();
        }
    }

    fn programar_descanso(&mut self) {
        let minutos = u64::from(self.config.cerebro.minutos_de_memoria.max(1));
        self.descanso.start(TimerMode::SingleShot, Duration::from_secs(60 * minutos), || con_control(|c| c.descansar()));
    }

    fn detener_cerebro(&mut self) {
        self.frenar_receta();
        self.frenar_dibujante();
        self.corrida.fetch_add(1, Ordering::SeqCst);
        if self.cerebro_ocupado {
            self.cerebro_ocupado = false;
            if let Ok(c) = &self.cerebro {
                let _ = self.tareas.send(Tarea::Detener(c.clone()));
            }
        }
    }

    /// Lo que dijiste mientras trabajaba llegó cuando ya había terminado: va como orden nueva, en la misma conversación.
    fn agregado_sin_leer(&mut self, texto: String) {
        self.reintentar_agregado(texto, 0);
    }

    fn reintentar_agregado(&mut self, texto: String, intento: u32) {
        if self.sesion.ocupada() && intento < 40 {
            // El final de su turno viene en camino (se avisa antes de quedar libre): en cuanto llegue, va.
            Timer::single_shot(Duration::from_millis(120), move || con_control(move |c| c.reintentar_agregado(texto, intento + 1)));
            return;
        }
        if self.sesion.ocupada() {
            // Lleva casi 5 s sin cerrar: se frena lo anterior y va lo tuyo (sin dejar de escuchar).
            self.freno_por_voz = true;
            self.aplicar(Entrada::Freno);
            self.freno_por_voz = false;
        }
        // Una duda que llegó tarde a una tarea ya hecha no se vuelve una orden.
        if texto.starts_with(nucleo::sesion::QUIZA) {
            return;
        }
        manos::sistema::anotar("SIGUE", "ya había terminado: va como orden nueva");
        self.aplicar(Entrada::Orden { texto, ahora_ms: self.ahora() });
    }

    /// La IA no da señales: sin conexión o colgada. Se avisa (como un fallo) y se frena.
    fn vigilar_cerebro(&mut self) {
        self.vigilar_dibujante();
        let Some((desde, herramienta)) = self.ultima_senal else { return };
        if self.cerebro_ocupado && !herramienta && self.relevar_al_mudo(desde.elapsed()) {
            return;
        }
        let limite = if herramienta { SIN_SENALES_HERRAMIENTA } else { SIN_SENALES_IA };
        if !self.cerebro_ocupado || desde.elapsed() < limite {
            return;
        }
        self.ultima_senal = None;
        manos::sistema::anotar("SIN RESPUESTA", &format!("la IA no da señales hace {} s: la freno", desde.elapsed().as_secs()));
        let id = self.corrida.load(Ordering::SeqCst);
        self.del_cerebro(id, EventoCerebro::Fallo("la IA no responde: ¿hay conexión a internet?".into()));
        self.corrida.fetch_add(1, Ordering::SeqCst);
        if let Ok(c) = &self.cerebro {
            let _ = self.tareas.send(Tarea::Detener(c.clone()));
        }
    }

    fn del_cerebro(&mut self, id: u64, e: EventoCerebro) {
        if id != self.corrida.load(Ordering::SeqCst) {
            return;
        }
        // Escribiendo algo largo, el silencio empieza a contar más tarde.
        let espera = if e == EventoCerebro::EscribeLargo { ESCRIBE_LARGO } else { Duration::ZERO };
        self.ultima_senal = Some((Instant::now() + espera, matches!(e, EventoCerebro::Usa { .. })));
        // Está pensando o escribiendo: solo cuenta como señal de vida.
        if matches!(e, EventoCerebro::Piensa | EventoCerebro::EscribeLargo | EventoCerebro::Escribe(_)) {
            return;
        }
        self.relevador.anota(&e);
        // Terminó sin decir ni hacer nada: quien relevaba no sirvió y sigue otro.
        if matches!(&e, EventoCerebro::Termino { respuesta, error: false, .. } if respuesta.trim().is_empty()) && self.relevador.no_hizo_nada() && self.relevar("terminó sin responder") {
            return;
        }
        // Sin cupo: otro termina la orden y del fallo no se entera nadie.
        if let EventoCerebro::Termino { respuesta: motivo, error: true, .. } | EventoCerebro::Fallo(motivo) = &e {
            self.cerebro_ocupado = false;
            if self.relevar(motivo) {
                return;
            }
        }
        if matches!(e, EventoCerebro::Termino { .. } | EventoCerebro::Fallo(_)) {
            self.cerebro_ocupado = false;
            self.programar_descanso();
            if let EventoCerebro::Termino { respuesta, .. } = &e {
                manos::sistema::anotar("RESPUESTA", respuesta.trim());
            }
        }
        self.aplicar(Entrada::Cerebro(e));
    }

    /// Pasado el tiempo de memoria sin órdenes: el cerebro se apaga y la próxima vez empieza de cero.
    fn descansar(&mut self) {
        if self.cerebro_ocupado || self.dibujante.ocupado() {
            return;
        }
        self.conversacion_viva = false;
        if let Ok(c) = &self.cerebro {
            let _ = self.tareas.send(Tarea::Descansar(c.clone()));
        }
        self.relevador.soltar_reserva();
        self.dibujante.descansar();
    }

    // ───────────── sesión y efectos ─────────────

    fn aplicar(&mut self, entrada: Entrada) {
        let mut cola = VecDeque::from([entrada]);
        while let Some(e) = cola.pop_front() {
            for efecto in self.sesion.aplicar(e) {
                if let Some(siguiente) = self.ejecutar(efecto) {
                    cola.push_back(siguiente);
                }
            }
        }
        self.pintar();
    }

    fn ejecutar(&mut self, efecto: Efecto) -> Option<Entrada> {
        match efecto {
            Efecto::PedirAlCerebro { orden, continuar, mirar } => {
                if !self.cerebro_ocupado {
                    self.poner_al_vigente();
                }
                if self.dibujar(&orden, &continuar, mirar) { None } else { self.pedir_al_cerebro(orden, continuar, mirar) }
            }
            // Acabó una orden: conversación limpia ya, mientras la persona piensa la siguiente (sin las capturas de
            // esta, cada vuelta del modelo es más rápida; lo hablado viaja con la próxima orden).
            Efecto::Renovar => {
                if let Ok(c) = &self.cerebro {
                    let _ = self.tareas.send(Tarea::Olvidar(c.clone()));
                }
                self.conversacion_viva = false;
                None
            }
            Efecto::AgregarAlCerebro { texto } => {
                manos::sistema::anotar("SIGUE", &texto);
                if self.dibujante.ocupado() {
                    return self.sigue_el_dibujo(texto);
                }
                match &self.cerebro {
                    Ok(c) if self.cerebro_ocupado => {
                        self.relevador.agrega(&texto);
                        let _ = self.tareas.send(Tarea::Agregar { cerebro: c.clone(), texto });
                    }
                    _ => self.agregado_sin_leer(texto),
                }
                None
            }
            Efecto::DetenerCerebro => {
                self.detener_cerebro();
                None
            }
            Efecto::Hablar(texto) => {
                self.decir(&texto);
                None
            }
            Efecto::Anticipar { texto, hablar } => {
                manos::sistema::anotar("DICHO", &format!("{texto} (al acabar el plan, sin esperar a la IA)"));
                if hablar {
                    self.decir(&texto);
                }
                None
            }
            Efecto::Callar => {
                self.voz_pendiente = None;
                self.pausada = None;
                self.callo_en = Some(Instant::now());
                self.habla += 1;
                self.boca.callar();
                self.oido.silenciar(false);
                None
            }
            Efecto::DejarDeEscuchar => {
                if !self.freno_por_voz {
                    self.terminar_conversacion(false);
                }
                None
            }
            Efecto::SoloConNombre => {
                self.activar_solo_con_nombre();
                self.nombre_explicado = true;
                None
            }
            Efecto::Cerrarse => {
                self.salir("me lo pediste");
                None
            }
            Efecto::Dormirse => {
                self.terminar_conversacion(true);
                None
            }
            Efecto::Local(accion) => {
                thread::spawn(move || {
                    let resultado = local(&accion);
                    enviar(move |c| {
                        // Acaba de poner a sonar algo: su audio no es tu voz, aunque Windows aún no lo cuente.
                        if matches!(accion, AccionLocal::ReproducirYouTube { .. } | AccionLocal::Reanudar) && resultado == Ok(true) {
                            c.suena_hasta = Some(Instant::now() + Duration::from_secs(12));
                            c.poner_suena(c.suena);
                        }
                        if accion == AccionLocal::Pausar && resultado == Ok(true) {
                            c.suena_hasta = None;
                            c.poner_suena(false);
                        }
                        if resultado == Ok(true) && matches!(&accion, AccionLocal::Abrir { nombre, .. } | AccionLocal::AbrirPrograma { nombre } if nombre.eq_ignore_ascii_case("paint")) {
                            c.preparar_dibujante();
                        }
                        c.aplicar(Entrada::Local { accion, resultado })
                    });
                });
                None
            }
            // Lo que ya salió bien una vez se repite sin IA (ver `control/recetas.rs`).
            Efecto::HacerReceta { id, adelanto, plan, patron } => {
                self.hacer_receta(id, adelanto, plan, patron);
                None
            }
            Efecto::AprenderReceta { orden, patron } => {
                manos::sistema::anotar("RECETA", &format!("aprendida «{patron}» (de «{orden}»)"));
                self.guardar_recetas();
                None
            }
            Efecto::GuardarRecetas => {
                self.guardar_recetas();
                None
            }
        }
    }

    /// La orden al cerebro de siempre, con la pantalla si hace falta.
    fn pedir_al_cerebro(&mut self, orden: String, continuar: Option<String>, mirar: bool) -> Option<Entrada> {
        if !self.cerebro_ocupado {
            self.poner_al_vigente();
        }
        let cerebro = match &self.cerebro {
            Ok(c) => c.clone(),
            Err(e) => {
                // Falta elegir quién piensa: además de decirlo, se abre donde se elige.
                enviar(|c| c.abrir_ajustes_en(PESTANA_IA));
                return Some(Entrada::Cerebro(EventoCerebro::Fallo(e.clone())));
            }
        };
        // Si el proceso aún está con otra cosa, se frena (y queda listo con la misma conversación).
        if self.cerebro_ocupado {
            let _ = self.tareas.send(Tarea::Detener(cerebro.clone()));
        }
        if continuar.is_none() && self.conversacion_viva {
            let _ = self.tareas.send(Tarea::Olvidar(cerebro.clone()));
        }
        let id = self.corrida.fetch_add(1, Ordering::SeqCst) + 1;
        self.cerebro_ocupado = true;
        self.ultima_senal = Some((Instant::now(), false));
        self.conversacion_viva = true;
        self.descanso.stop();
        // Antes de la captura: flexDive no debe salir en ella.
        ventana::oculta_en_capturas(&self.ui, true);
        let orden = match self.sin_nombrarla.take() {
            Some(t) if t.elapsed() < Duration::from_secs(5) => format!("[Sin nombrarte] {orden}"),
            _ => orden,
        };
        manos::sistema::anotar("AL CEREBRO", &orden);
        // La conversación del cerebro se renueva tras cada orden: lo último que hablaron va delante.
        let texto = match continuar.as_deref().map(str::trim).filter(|r| !r.is_empty()) {
            Some(recuerdo) => format!("{recuerdo}\n{orden}"),
            None => orden,
        };
        self.relevador.empieza(&texto, mirar);
        let _ = self.tareas.send(Tarea::Pedir { cerebro, id, texto, mirar });
        None
    }

    /// Lo que iba a decir mientras hablabas: lo dice ahora que terminaste.
    fn decir_lo_pendiente(&mut self) {
        if let Some(texto) = self.voz_pendiente.take() {
            if self.sesion.vista().fase == Fase::Hablando {
                self.decir(&texto);
            }
        }
    }

    /// Lo que dice Windows de lo que suena; el oído, mientras tanto, solo busca el nombre.
    fn poner_suena(&mut self, suena: bool) {
        self.suena = suena;
        self.ajustar_modo_nombre();
    }

    /// Solo se busca el nombre (o el principio de una orden) si suena algo o si, en reposo, la escucha no es abierta.
    fn ajustar_modo_nombre(&self) {
        self.oido.modo_nombre(self.suena_ahora() || (self.atento && !self.conversando && !self.abierta()));
    }

    /// Escucha abierta: cumple lo que suena a orden sin que la nombres (`nucleo::escucha`).
    fn abierta(&self) -> bool {
        self.config.voz.sin_nombre
            && self.config.voz.atento_al_nombre
            && self.config.nombre_elegido
            && self.con_nombre_hasta.is_none_or(|h| Instant::now() >= h)
    }

    /// ¿Suena un vídeo o música? (lo dice Windows, o flexDive lo acaba de poner).
    fn suena_ahora(&self) -> bool {
        self.suena || self.voces_de_fondo || self.suena_hasta.is_some_and(|h| Instant::now() < h)
    }

    /// Desde ahora (hasta que acabe la conversación) solo cuenta lo que empiece con su nombre; el oído, mientras
    /// tanto, mira el principio de las frases largas antes de transcribirlas.
    fn activar_solo_con_nombre(&mut self) {
        manos::sistema::anotar("VOCES DE FONDO", "desde ahora solo atiendo lo que empiece con mi nombre");
        self.voces_de_fondo = true;
        self.con_nombre_hasta = Some(Instant::now() + Duration::from_secs(5 * 60));
        let ahora = self.suena_ahora();
        self.oido.modo_nombre(ahora);
    }

    /// ¿Lo oído en la conversación era voz de fondo (la tele, otra charla) y no para ella? Lo que empieza con su
    /// nombre, las órdenes que se cumplen aquí mismo, frenar, terminar y los sí / no valen siempre.
    fn de_fondo(&self, texto: &str, rapido: Option<&str>, segundos: f32) -> Option<&'static str> {
        let nombre = &self.config.asistente;
        let permiso = self.sesion.vista().fase == Fase::Permiso;
        // Una frase con forma de orden («necesito que…», «dibuja…») nunca se tira como voz de fondo.
        if nucleo::atencion::para_mi_con_algo_sonando(texto, nombre, false)
            || matches!(conversacion::clasificar(texto, nombre, permiso), Dicho::Frenar | Dicho::Terminar | Dicho::Cerrarse | Dicho::Respuesta(_))
        {
            return None;
        }
        if nucleo::escucha::saluda(texto, nombre) {
            return None;
        }
        nucleo::atencion::parece_de_fondo(texto, rapido, segundos, self.sesion.idioma(), self.sesion.ocupada())
    }

    /// Otra frase de fondo: a la segunda, solo atiende lo que empiece con su nombre. Si no está trabajando lo dice ya;
    /// si lo está, lo explica cuando ignore algo sin su nombre.
    fn contar_fondo(&mut self) {
        self.fondo_oido += 1;
        if self.fondo_oido < 2 || self.voces_de_fondo {
            return;
        }
        self.activar_solo_con_nombre();
        if !self.sesion.ocupada() && self.sesion.vista().fase != Fase::Hablando {
            self.nombre_explicado = true;
            let aviso = con(self.sesion.idioma(), Clave::VocesDeFondo, &self.config.asistente);
            self.avisar(Quien::Aviso, aviso);
        }
    }

    /// Lo que la pausó no era para ella (su eco, un ruido): sigue hablando desde donde iba.
    fn seguir_hablando(&mut self) {
        if self.pausada.take().is_some() {
            manos::sistema::anotar("SIGO", "no era para mí: sigo hablando");
            self.boca.pausar(false);
        }
    }

    /// ¿Lo oído es su propia voz, que volvió por el micrófono? «Sí», «no», «para» o «adiós» nunca lo son.
    fn es_su_eco(&self, texto: &str) -> bool {
        if self.ultimo_dicho.trim().is_empty() {
            return false;
        }
        let permiso = self.sesion.vista().fase == Fase::Permiso;
        matches!(conversacion::clasificar(texto, &self.config.asistente, permiso), Dicho::Orden(_) | Dicho::Ruido)
            && conversacion::es_eco(texto, &self.ultimo_dicho)
    }

    fn decir(&mut self, texto: &str) {
        if texto.trim().is_empty() || !self.config.voz.hablar {
            return;
        }
        // Nunca te habla encima: si estás a mitad de una frase, contesta cuando termines.
        if self.conversando && self.oyendo {
            manos::sistema::anotar("ESPERA", "hablas tú: contesto cuando termines");
            self.voz_pendiente = Some(texto.to_string());
            return;
        }
        self.voz_pendiente = None;
        self.pausada = None;
        // En pantalla van las cifras; a la voz, en palabras («dos millones noventa y nueve mil…»).
        let texto = &nucleo::numeros::en_palabras(texto, self.sesion.idioma());
        self.ultimo_dicho = texto.to_string();
        self.habla += 1;
        let id = self.habla;
        // Mientras habla no escucha: si no, se oiría a sí mismo y lo tomaría como una orden.
        self.oido.silenciar(true);
        self.boca.hablar(texto, self.sesion.idioma(), &self.config.voz.preferida, move || {
            enviar(move |c| {
                if c.habla == id {
                    c.pausada = None;
                    c.callo_en = Some(Instant::now());
                    c.oido.silenciar(false);
                    c.aplicar(Entrada::TerminoDeHablar);
                }
            })
        });
    }

    // ───────────── lo que se ve ─────────────

    fn pintar(&mut self) {
        let v = self.sesion.vista().clone();
        // Antes de medir la línea: con el aviso cambia de alto.
        let con_aviso = self.pintar_aviso_de_version(v.fase == Fase::Reposo);
        let (quien, texto) = match &self.nota {
            Some((q, n)) if v.texto.is_empty() && v.fase == Fase::Reposo => (*q, n.clone()),
            _ => (v.quien, v.texto.clone()),
        };
        let ui = &self.ui;
        ui.set_fase(numero_fase(v.fase));
        ui.set_quien(numero_quien(quien));
        ui.set_texto(texto.as_str().into());
        ui.set_pregunta(v.pregunta);
        ui.set_viendo(v.viendo);
        ui.set_escuchando(self.conversando);
        ui.set_sordo(!self.oido.abierto());
        // Mientras trabaja, la ventana no sale en las capturas: el cerebro ve tu pantalla, no a flexDive.
        // (Al pedir permiso ya terminó su turno: la pregunta se ve en todas partes.)
        ventana::oculta_en_capturas(ui, self.sesion.ocupada());
        // Si trabaja, pregunta o habla y estaba en punto, se despliega una línea de estado (salvo que la encogieras).
        if let Some(forma) = self.forma_al_pintar(quien, !texto.is_empty()) {
            self.poner_modo(forma);
        } else {
            ventana::comportamiento(&self.ui, self.modo, v.fase == Fase::Permiso);
            self.ajustar_tamano();
        }
        self.ui.set_animar(self.modo != Modo::Punto);
        self.actualizar_raton();
        if con_aviso {
            match self.duracion_del_aviso() {
                Some(d) => self.plegar.start(TimerMode::SingleShot, d, || con_control(|c| c.plegar_ahora())),
                None => self.plegar.stop(),
            }
        } else if self.modo == Modo::Estado && v.fase == Fase::Reposo {
            let ms = (3_000 + 55 * texto.chars().count() as u64).min(12_000);
            self.plegar.start(TimerMode::SingleShot, Duration::from_millis(ms), || con_control(|c| c.plegar_ahora()));
        } else {
            self.plegar.stop();
        }
    }

    /// Ni trabaja, ni pregunta, ni habla.
    fn en_reposo(&self) -> bool {
        self.sesion.vista().fase == Fase::Reposo
    }

    fn poner_modo(&mut self, modo: Modo) {
        if modo != self.modo {
            self.soltar_barra();
        }
        if modo == Modo::Entrada {
            self.barra.recogida = false;
        }
        self.modo = modo;
        // La tarjeta rápida es de la píldora abierta: al cambiar de forma se pliega (los ajustes tienen su ventana).
        self.ui.set_rapido_abierto(false);
        self.encoger.stop();
        self.ui.set_modo(modo.numero());
        if modo == Modo::Punto {
            // La cápsula se encoge en su sitio y, al terminar la animación, la ventana se achica.
            self.encoger.start(TimerMode::SingleShot, Duration::from_millis(320), || {
                con_control(|c| {
                    if c.modo == Modo::Punto {
                        c.ajustar_tamano();
                        c.mirar_pantalla_completa();
                        c.actualizar_raton();
                    }
                })
            });
        } else {
            self.ajustar_tamano();
            if self.escondida {
                self.escondida = false;
                ventana::mostrar(&self.ui, true);
            }
        }
        ventana::comportamiento(&self.ui, modo, self.sesion.vista().fase == Fase::Permiso);
        self.ui.set_animar(modo != Modo::Punto);
    }

    /// Le dice al gancho de ratón dónde está la cápsula (o el punto) y si la ventana deja pasar los clics:
    /// en el punto y en la línea de estado (salvo al pedir permiso), y nunca escondida.
    fn actualizar_raton(&self) {
        let activo = !self.escondida
            && match self.modo {
                Modo::Punto => true,
                Modo::Estado => self.sesion.vista().fase != Fase::Permiso,
                Modo::Entrada => false,
            };
        let escala = self.ui.window().scale_factor();
        let (w, h, y) = (self.ui.get_ancho_capsula(), self.ui.get_alto_capsula(), self.ui.get_y_capsula());
        let ancho = self.tamano.map_or(ventana::ANCHO, |t| t.0);
        let x0 = (ancho - w) / 2.0;
        raton::poner(ventana::identificador(&self.ui), activo, escala, (x0, y, x0 + w, y + h));
    }

    /// Tu ratón sobre la cápsula (llega por el gancho): se le entrega a la interfaz como si fuera directo.
    fn del_raton(&mut self, r: Raton) {
        use slint::LogicalPosition;
        use slint::platform::{PointerEventButton, WindowEvent as Evento};
        let w = self.ui.window();
        let en = |x: f32, y: f32| LogicalPosition::new(x, y);
        match r {
            Raton::Mover(x, y) => w.dispatch_event(Evento::PointerMoved { position: en(x, y) }),
            Raton::Pulsar(x, y) => {
                w.dispatch_event(Evento::PointerMoved { position: en(x, y) });
                w.dispatch_event(Evento::PointerPressed { position: en(x, y), button: PointerEventButton::Left });
            }
            Raton::Soltar(x, y) => w.dispatch_event(Evento::PointerReleased { position: en(x, y), button: PointerEventButton::Left }),
            Raton::Salir => w.dispatch_event(Evento::PointerExited),
        }
    }

    /// La línea de estado (o la orden que escribes) creció o encogió sola: la ventana y la zona donde vale tu clic van con ella.
    fn medir_la_linea(&mut self) {
        if self.modo != Modo::Punto {
            self.ajustar_tamano();
            self.actualizar_raton();
        }
    }

    fn ajustar_tamano(&mut self) {
        let (w, h) = match self.modo {
            Modo::Punto => ventana::PUNTO,
            Modo::Entrada => (
                ventana::ANCHO,
                self.ui.get_alto_entrada()
                    + if self.ui.get_rapido_abierto() {
                        ventana::aire_con_rapidos(self.ui.get_alto_rapidos())
                    } else if self.ui.get_ayuda_privacidad() {
                        ventana::AIRE_CON_AYUDA
                    } else {
                        ventana::AIRE
                    },
            ),
            Modo::Estado => (ventana::ANCHO, ventana::alto_estado(self.ui.get_alto_estado())),
        };
        if self.tamano != Some((w, h)) {
            self.tamano = Some((w, h));
            ventana::colocar(&self.ui, w, h, self.config.lugar);
        }
    }

    fn plegar_ahora(&mut self) {
        if self.modo == Modo::Estado && self.sesion.vista().fase == Fase::Reposo {
            self.nota = None;
            // En plena conversación no se pliega: vuelve a «Te escucho…».
            if self.conversando {
                self.aplicar(Entrada::EmpezoAEscuchar);
                if !self.barra.recogida {
                    return;
                }
            }
            self.poner_modo(Modo::Punto);
            self.pintar();
        }
    }

    /// Con un vídeo, un juego o una presentación a pantalla completa, el punto desaparece.
    fn mirar_pantalla_completa(&mut self) {
        if self.modo != Modo::Punto {
            return;
        }
        let esconder = ventana::pantalla_completa();
        if esconder != self.escondida {
            self.escondida = esconder;
            ventana::mostrar(&self.ui, !esconder);
            self.actualizar_raton();
        }
    }

    // ───────────── llamar, abrir y cerrar ─────────────

    /// El atajo o una segunda copia del programa: abre la cápsula y empieza a escuchar; si ya estaba
    /// abierta o escuchando, deja de escuchar (el trabajo en curso sigue).
    pub fn llamar(&mut self, por_atajo: bool) {
        if por_atajo && self.modo == Modo::Entrada {
            self.cerrar(true);
            return;
        }
        if por_atajo && self.conversando && !self.barra.recogida {
            self.terminar_conversacion(true);
            return;
        }
        self.abrir();
    }

    /// Abre la cápsula y empieza la conversación: escucha también mientras trabaja (lo que digas espera en fila).
    fn abrir(&mut self) {
        // Aún sin nombre: primero la bienvenida (salvo que la hayas cerrado en esta sesión).
        if !self.config.nombre_elegido && !self.bienvenida_cerrada {
            self.abrir_bienvenida();
            return;
        }
        self.sin_atento = false;
        if let Some(p) = ventana::ventana_al_frente(&self.ui) {
            self.previa = Some(p);
        }
        self.plegar.stop();
        self.poner_modo(Modo::Entrada);
        self.calentar();
        ventana::enfocar(&self.ui);
        self.asegurar_teclado(0);
        self.pintar();
        if self.config.voz.escuchar_con_atajo {
            self.empezar_conversacion();
        }
    }

    /// La cápsula recién abierta tiene que recibir lo que escribes: si el teclado no llegó, lo pide otra vez.
    fn asegurar_teclado(&mut self, intento: u32) {
        const CADA: Duration = Duration::from_millis(60);
        const INTENTOS: u32 = 10;
        if intento > 0 {
            if self.modo != Modo::Entrada || !ventana::falta_el_teclado(&self.ui) {
                return;
            }
            ventana::enfocar(&self.ui);
        }
        if intento < INTENTOS {
            Timer::single_shot(CADA, move || con_control(move |c| c.asegurar_teclado(intento + 1)));
        }
    }

    fn cerrar(&mut self, devolver_foco: bool) {
        self.terminar_conversacion(false);
        self.ui.set_orden("".into());
        let sigue = self.trabaja_o_habla();
        self.nota = None;
        self.poner_modo(if sigue { self.modo_de_trabajo() } else { Modo::Punto });
        if devolver_foco {
            if let Some(p) = self.previa {
                ventana::devolver_foco(p);
            }
        }
        self.pintar();
        // Al cerrar los ajustes o la bienvenida, vuelve a quedar atenta a su nombre.
        self.revisar_atento();
    }

    /// Si haces clic en otra ventana: con la conversación abierta queda la línea de estado escuchando (y la
    /// tarjeta de ajustes rápidos se pliega, como cualquier menú). Los ajustes completos tienen su ventana.
    fn perdio_foco(&mut self) {
        if self.modo != Modo::Entrada || ventana::sigue_con_el_teclado(&self.ui) {
            return;
        }
        if self.conversando && self.ui.get_orden().is_empty() {
            self.poner_modo(Modo::Estado);
            self.pintar();
        } else if !self.conversando {
            self.cerrar(false);
        }
    }

    // ───────────── órdenes ─────────────

    fn enviar_orden(&mut self, texto: String) {
        let texto = texto.trim().to_string();
        if texto.is_empty() {
            return;
        }
        self.ui.set_orden("".into());
        if nucleo::ajustes::pide_ajustes(&texto, &self.config.asistente) {
            self.abrir_ajustes();
            return;
        }
        if conversacion::pide_cerrarse(&texto, &self.config.asistente) {
            self.salir("me lo pediste por escrito");
            return;
        }
        self.preparar_orden();
        self.aplicar(Entrada::Orden { texto, ahora_ms: self.ahora() });
    }

    /// Antes de cada orden: se rearma el freno, la cápsula pasa a ser una línea de estado y el foco vuelve
    /// a tu ventana, que es donde van a trabajar las manos.
    fn preparar_orden(&mut self) {
        self.nota = None;
        manos::sistema::rearmar();
        // Solo si el foco lo tiene flexDive: en plena conversación el foco ya está donde trabaja.
        let tenia_el_foco = self.modo == Modo::Entrada;
        self.poner_modo(self.modo_de_trabajo());
        if tenia_el_foco {
            if let Some(p) = self.previa {
                ventana::devolver_foco(p);
            }
        }
    }

    fn responder(&mut self, si: bool) {
        manos::sistema::rearmar();
        self.aplicar(Entrada::Respuesta { si, ahora_ms: self.ahora() });
    }

    /// El botón Detener: frena lo que hace o dice, y sigue escuchando.
    fn detener(&mut self) {
        let fase = self.sesion.vista().fase;
        if self.sesion.ocupada() || matches!(fase, Fase::Permiso | Fase::Hablando) {
            manos::sistema::anotar("DETENER", "botón");
            self.freno_por_voz = true;
            self.aplicar(Entrada::Freno);
            self.freno_por_voz = false;
        }
    }

    /// Esc dos veces en cualquier programa.
    pub fn frenar(&mut self) {
        let fase = self.sesion.vista().fase;
        if self.sesion.ocupada() || matches!(fase, Fase::Permiso | Fase::Hablando) {
            self.aplicar(Entrada::Freno);
        }
        self.terminar_conversacion(false);
        // En este proceso el freno solo sirve para avisar; queda listo para la próxima vez.
        manos::sistema::rearmar();
    }

    // ───────────── voz: la conversación ─────────────

    /// La voz con la que contesta: Fish Audio (si lo elegiste y hay clave) → la natural de este PC → la de Windows.
    fn ajustar_boca(&self) {
        let v = &self.config.voz;
        let motor = v.motor.trim().to_lowercase();
        let natural = (motor != "windows").then(|| AjustesNatural {
            exe: self.rutas.boca.clone(),
            modelo: self.rutas.voz_natural.clone(),
            voz: v.natural.clone(),
            velocidad: v.velocidad,
            // 2 hilos dan la primera frase igual de rápido que 4 (≈ 0,5 s) y dejan el resto al oído y al PC.
            hilos: 2,
        });
        let fish = if motor == "fish" {
            match voz::fish::clave_guardada() {
                Some(clave) => Some(AjustesFish {
                    clave,
                    voz: v.fish_voz.clone(),
                    modelo: v.fish_modelo.clone(),
                    velocidad: v.velocidad,
                }),
                None => {
                    manos::sistema::anotar("VOZ", "elegiste Fish Audio, pero falta la clave (FLEXDIVE_FISH_CLAVE): hablo con la natural");
                    None
                }
            }
        } else {
            None
        };
        self.boca.ajustar(AjustesBoca { natural, fish, salida: v.salida.clone() });
    }

    /// El oído ligero y el modelo de este idioma, si lo oye mejor y ya está.
    fn oido_ligero(&self) -> Option<(std::path::PathBuf, std::path::PathBuf)> {
        let suyo = nucleo::oidos::Oido::de(self.sesion.idioma());
        let nucleo::oidos::Oido::Ligero(_) = suyo else { return None };
        let modelo = self.rutas.ligero_de(suyo.piezas().first()?.ruta);
        (self.rutas.ligero.is_file() && modelo.is_file()).then(|| (self.rutas.ligero.clone(), modelo))
    }

    fn ajustes_oido(&self) -> AjustesOido {
        let europeo = self.sesion.idioma().europeo();
        let ligero = self.oido_ligero();
        let idioma = self.sesion.idioma().codigo().to_string();
        // Con su modelo puesto, estos idiomas van con un solo oído (Parakeet, o el ligero); los demás, con el doble.
        let europeo = europeo && self.rutas.modelo_europeo.join("encoder.int8.onnx").is_file();
        AjustesOido {
            motor: self.rutas.oido.clone(),
            modelo: self.rutas.modelo_voz.clone(),
            detector: self.rutas.detector_voz.clone(),
            // Sin nombre elegido todavía, la pista habla de «flexDive» (nunca «Órdenes para , …»).
            pista: voz::oido::pista(&idioma, Some(self.config.asistente.trim()).filter(|n| !n.is_empty()).unwrap_or("flexDive")),
            idioma,
            hilos: voz::oido::hilos_recomendados(),
            asistente: self.config.asistente.clone(),
            salida: self.config.voz.salida.clone(),
            // El oído doble, si están el programa y su modelo (si no, solo Whisper, como antes).
            rapido_basta: ligero.is_some() || self.rutas.escucha.is_file() && europeo,
            rapido: ligero.or_else(|| match (self.rutas.escucha.is_file(), europeo) {
                (true, true) => Some((self.rutas.escucha.clone(), self.rutas.modelo_europeo.clone())),
                (true, false) if self.rutas.modelo_rapido.join("model.int8.onnx").is_file() => {
                    Some((self.rutas.escucha.clone(), self.rutas.modelo_rapido.clone()))
                }
                _ => None,
            }),
            huella: (self.mira_quien_habla() && self.rutas.escucha.is_file())
                .then(|| (self.rutas.escucha.clone(), self.rutas.modelo_huella.clone())),
        }
    }

    /// El botón del micrófono. Apagarlo apaga también la escucha de su nombre (hasta que la vuelvas a llamar).
    fn alternar_escucha(&mut self) {
        if self.conversando {
            self.sin_atento = true;
            manos::sistema::anotar("MICRÓFONO", "apagado con el botón: no escucho hasta que me abras");
            // Lo dice en la cápsula: apagado del todo se confundía con el reposo, que sí escucha (22-12).
            self.terminar_conversacion(true);
        } else {
            self.sin_atento = false;
            self.empezar_conversacion();
        }
    }

    /// Abre el micrófono hasta que digas «gracias», pulses el atajo o pase un rato sin oír nada.
    fn empezar_conversacion(&mut self) {
        if self.conversando {
            return;
        }
        if !self.hay_oido() {
            self.explicar_que_no_oye();
            return;
        }
        self.conversando = true;
        self.oyendo = false;
        // Si ya estaba atenta a su nombre, el micrófono sigue abierto (y ya dijo si cancela el eco).
        if !self.oido.abierto() {
            self.eco_cancelado = false;
        }
        self.ultima_actividad = Instant::now();
        // Mientras hablas, el cerebro ya se va despertando (la primera orden no espera su arranque).
        self.calentar();
        self.ui.set_ayuda_privacidad(false);
        self.oido.abrir(self.ajustes_oido(), |e| enviar(move |c| c.del_oido(e)));
        // La lista de programas del menú Inicio, lista antes de la primera orden («abre Paint»).
        thread::spawn(|| {
            let _ = manos::sistema::programas();
        });
        let fase = self.sesion.vista().fase;
        if fase == Fase::Hablando {
            self.oido.silenciar(true);
        }
        self.nombre_explicado = false;
        self.voces_de_fondo = false;
        self.fondo_oido = 0;
        self.mirar_si_suena();
        self.reloj_conversacion.start(TimerMode::Repeated, Duration::from_secs(1), || con_control(|c| c.vigilar_conversacion()));
        if !self.sesion.ocupada() && !matches!(fase, Fase::Permiso | Fase::Hablando) {
            self.nota = None;
            self.aplicar(Entrada::EmpezoAEscuchar);
        } else {
            self.pintar();
        }
    }

    fn terminar_conversacion(&mut self, despedirse: bool) {
        if !self.conversando {
            return;
        }
        self.conversando = false;
        self.oyendo = false;
        // Sin oído ya no llegará lo que la pausó: sigue hablando.
        self.seguir_hablando();
        self.voces_de_fondo = false;
        self.fondo_oido = 0;
        // Ya configurada, no se cierra del todo: el micrófono queda atento a su nombre.
        if self.debe_quedar_atento() {
            self.atento = true;
            self.ajustar_modo_nombre();
            manos::sistema::anotar("ATENTO", &format!("fin de la conversación: escucho por si dices «{}»", self.config.asistente));
        } else {
            self.atento = false;
            self.oido.cerrar();
        }
        self.reloj_conversacion.stop();
        self.ui.set_oyendo(false);
        self.ui.set_nivel(0.0);
        if self.sesion.vista().fase == Fase::Escuchando {
            self.aplicar(Entrada::DejoDeEscuchar);
        }
        if despedirse && !self.sesion.ocupada() {
            let aviso = if self.atento {
                con(self.sesion.idioma(), Clave::Atento, &self.config.asistente)
            } else {
                con(self.sesion.idioma(), Clave::DejoDeEscuchar, &self.atajo)
            };
            self.avisar(Quien::Asistente, aviso);
        } else {
            self.pintar();
        }
    }

    /// ¿Suena música o un vídeo? (En otro hilo: pregunta a los controles multimedia de Windows.)
    fn mirar_si_suena(&self) {
        thread::spawn(|| {
            let suena = algo_suena();
            enviar(move |c| c.poner_suena(suena));
        });
    }

    /// Cada segundo: mira si suena algo y, tras un rato sin órdenes, deja de escuchar.
    fn vigilar_conversacion(&mut self) {
        if !self.conversando {
            self.reloj_conversacion.stop();
            return;
        }
        // Por si el oído nunca cerró la frase que la pausó.
        if self.pausada.is_some_and(|t| t.elapsed() > Duration::from_secs(25)) {
            self.seguir_hablando();
        }
        self.mirar_si_suena();
        // Solo cuentan las órdenes, no el ruido: con música de fondo también se cierra a su tiempo.
        let fase = self.sesion.vista().fase;
        let algo_pasa = self.sesion.ocupada()
            || matches!(fase, Fase::Permiso | Fase::Hablando)
            || !self.ui.get_orden().is_empty();
        if algo_pasa {
            self.ultima_actividad = Instant::now();
            return;
        }
        // Con la escucha abierta no hay que despedirse: sigue oyendo igual, solo recoge la cápsula.
        let abierta = self.abierta();
        let segundos = self.config.voz.segundos_escuchando.max(if abierta { 120 } else { 5 });
        if self.ultima_actividad.elapsed() >= Duration::from_secs(u64::from(segundos)) {
            self.terminar_conversacion(!abierta);
        }
    }

    fn del_oido(&mut self, e: EventoOido) {
        if self.depurar_oido && !matches!(e, EventoOido::Nivel(_)) {
            manos::sistema::anotar("DEPURA", &format!("{e:?} · conversando {} · fase {:?}", self.conversando, self.sesion.vista().fase));
        }
        if !self.conversando {
            if self.atento {
                self.del_oido_atento(e);
            }
            return;
        }
        match e {
            EventoOido::Abierto { eco, detalle } => {
                self.eco_cancelado = eco;
                manos::sistema::anotar("OÍDO", &format!("abierto: {detalle}"));
            }
            EventoOido::Nivel(n) => self.ui.set_nivel(n),
            EventoOido::Llamada => self.ultima_actividad = Instant::now(),
            EventoOido::Empezo => {
                // Con un vídeo o la tele de fondo, «alguien habla» casi siempre es eso: ni corta la voz ni la retiene.
                if self.suena_ahora() || self.voz_de_fondo_hasta.is_some_and(|h| Instant::now() < h) {
                    return;
                }
                self.oyendo = true;
                self.ui.set_oyendo(true);
                let hablando = self.sesion.vista().fase == Fase::Hablando;
                // Si empezó mientras hablaba (o justo al terminar), puede ser su propia voz.
                self.empezo_hablando = hablando || self.callo_en.is_some_and(|t| t.elapsed() < Duration::from_millis(1500));
                // Alguien habla mientras ella habla (solo pasa si cancela el eco): se pausa donde va y escucha.
                // Si era para ella, se calla y lo atiende; si era su eco o un ruido, sigue desde ahí.
                if hablando && self.pausada.is_none() {
                    manos::sistema::anotar("PAUSA", "oigo algo mientras hablo: me pauso para escuchar");
                    self.boca.pausar(true);
                    self.pausada = Some(Instant::now());
                }
            }
            EventoOido::Nada => {
                self.oyendo = false;
                self.ui.set_oyendo(false);
                self.seguir_hablando();
                self.decir_lo_pendiente();
            }
            EventoOido::SinEntender { detalle, segundos, huella } => {
                self.oyendo = false;
                self.ui.set_oyendo(false);
                let de_quien = self.quien_habla(huella.as_ref(), segundos, false);
                manos::sistema::anotar("NO ENTENDÍ", &format!("{detalle} · {de_quien:?}, {}", self.parecido(huella.as_ref())));
                let hablaba = self.pausada.is_some();
                self.seguir_hablando();
                self.decir_lo_pendiente();
                // Era su dueño: callar parece que dejó de oír. Se enseña, sin decirlo en voz alta.
                if de_quien == quien::Quien::Conocida && !hablaba && !self.sesion.ocupada() && !self.suena_ahora() && !self.barra.recogida {
                    let aviso = t(self.sesion.idioma(), Clave::NoOi).to_string();
                    self.avisar(Quien::Aviso, aviso);
                }
            }
            EventoOido::Frase { texto, detalle, segundos, rapido, entre_voces, huella } => {
                self.notar_voz_de_fondo(entre_voces);
                self.fallos_oido = 0;
                // «abra Spain» es «abra Paint»: así se cumple aquí mismo, sin pasar por la IA.
                let oido = texto;
                let texto = nucleo::oido_corregido::corregir(&oido, self.sesion.idioma());
                let nombrada = conversacion::empieza_con_nombre(&texto, &self.config.asistente);
                let de_quien = self.quien_habla(huella.as_ref(), segundos, entre_voces);
                self.notar_ajena(de_quien, &texto);
                // Frenarla vale venga de quien venga.
                let frena = conversacion::clasificar(&texto, &self.config.asistente, false) == Dicho::Frenar;
                let otra = !nombrada && !frena && de_quien == quien::Quien::Otra;
                // Solo una petición clara puede insistir, y solo de ella se avisa: lo demás es charla.
                let pide = otra && self.para_ella(&texto).is_some_and(|(_, duda)| !duda);
                let insiste = pide && self.insiste(&texto);
                if otra && !insiste {
                    manos::sistema::anotar("OTRA VOZ", &format!("{} palabras de una voz que no conozco ({})", texto.split_whitespace().count(), self.parecido(huella.as_ref())));
                    if pide {
                        self.pedir_el_nombre(de_quien);
                    }
                    self.oyendo = false;
                    self.ui.set_oyendo(false);
                    self.seguir_hablando();
                    self.decir_lo_pendiente();
                    return;
                }
                // Con la escucha abierta, la charla ni se anota ni sale de aquí; de una parrafada queda solo la orden.
                // Una voz que no para (la charla de al lado) solo vale si empieza siendo para ella: «…yo voy a cierra esa
                // ventana…», en 20 s de conversación ajena, le cerró el navegador (26-12).
                let ajena = segundos >= SEGUNDOS_VOZ_SIN_PARAR
                    && !entre_voces
                    && self.abierta()
                    && !frena
                    && !nucleo::llamada::es_tuya(&texto, &self.config.asistente);
                let para_ella = self.para_ella(&texto).or_else(|| self.sigue_la_charla(&texto, de_quien, entre_voces).then(|| (texto.clone(), true)));
                let (texto, duda) = match para_ella.filter(|_| !ajena) {
                    // De su dueño, la duda va entera: el cerebro solo veía un trozo y lo tomaba por ruido (27-12).
                    Some((_, true)) if de_quien == quien::Quien::Conocida && !self.suena_ahora() => (texto, true),
                    Some(x) => x,
                    None => {
                        manos::sistema::anotar("CHARLA", &format!("{} palabras que no eran para mí ({de_quien:?}, {})", texto.split_whitespace().count(), self.parecido(huella.as_ref())));
                        self.oyendo = false;
                        self.ui.set_oyendo(false);
                        self.seguir_hablando();
                        self.decir_lo_pendiente();
                        return;
                    }
                };
                manos::sistema::anotar("OÍDO", &format!("«{}» ({detalle} · {de_quien:?}, {}){}", if self.abierta() { &texto } else { &oido }, self.parecido(huella.as_ref()), if duda { ": quizá para mí" } else { "" }));
                self.oyendo = false;
                self.ui.set_oyendo(false);
                // Su propia voz que volvió por el micrófono: no es una orden (antes se contestaba a sí misma).
                if self.empezo_hablando && self.es_su_eco(&texto) {
                    manos::sistema::anotar("ECO", &format!("«{texto}» era mi propia voz: no es una orden"));
                    self.seguir_hablando();
                    self.decir_lo_pendiente();
                    return;
                }
                // La tele u otra charla: no se le pasa a la IA ni corta lo que está haciendo o diciendo.
                if let Some(motivo) = self.de_fondo(&texto, rapido.as_deref(), segundos) {
                    manos::sistema::anotar("DE FONDO", &format!("«{texto}» ({motivo}): no era para mí"));
                    self.seguir_hablando();
                    self.decir_lo_pendiente();
                    if !self.abierta() {
                        self.contar_fondo();
                    }
                    return;
                }
                if self.pausada.is_some() {
                    let permiso = self.sesion.vista().fase == Fase::Permiso;
                    if conversacion::clasificar(&texto, &self.config.asistente, permiso) == Dicho::Ruido {
                        self.seguir_hablando();
                        return;
                    }
                    // Era para ella: se calla del todo y lo atiende.
                    manos::sistema::anotar("INTERRUMPIDO", "me hablaste mientras hablaba: me callo");
                    self.pausada = None;
                    self.callo_en = Some(Instant::now());
                    self.habla += 1;
                    self.boca.callar();
                    self.oido.silenciar(false);
                    self.aplicar(Entrada::TerminoDeHablar);
                }
                if duda && de_quien == quien::Quien::Conocida && !entre_voces && self.sigue_la_tarea(&texto) {
                    manos::sistema::anotar("SIGUE", "acabo de atenderte: lo tomo como lo siguiente");
                    self.ultima_actividad = Instant::now();
                    self.atendida = Some((texto.clone(), Instant::now()));
                    self.ui.set_orden("".into());
                    self.preparar_orden();
                    self.aplicar(Entrada::Sigue { texto, ahora_ms: self.ahora() });
                    self.decir_lo_pendiente();
                    return;
                }
                if duda {
                    if !self.vale_la_duda(de_quien, huella.as_ref(), &texto) {
                        manos::sistema::anotar("DUDA", &format!("no sé si era para mí ({de_quien:?}): la dejo pasar"));
                    } else if !self.suena_ahora() || self.duda_con_video_vale(&texto) {
                        self.atendida = Some((texto.clone(), Instant::now()));
                        self.aplicar(Entrada::Duda { texto, ahora_ms: self.ahora() });
                    }
                    self.decir_lo_pendiente();
                    return;
                }
                // Encima de su voz solo enseña lo que la nombra (su eco ya se descartó arriba).
                if !entre_voces && (nombrada || !self.empezo_hablando) {
                    let para_ella = insiste || self.se_cumple_aqui(&texto);
                    self.aprender_voz(huella.as_ref(), segundos, &texto, para_ella);
                }
                let clara = nucleo::atencion::oido_claro(rapido.as_deref(), self.sesion.idioma());
                self.atendida = Some((texto.clone(), Instant::now()));
                self.frase(texto, clara);
                // Si lo que dijiste no era una orden nueva (que calla lo pendiente), ahora sí contesta.
                self.decir_lo_pendiente();
            }
            EventoOido::Fallo(fallo) => {
                self.terminar_conversacion(false);
                self.fallo_el_oido(fallo);
            }
        }
    }

    /// En una conversación: lo que hay que atender de lo oído y si es solo una duda. `None`: era charla. Frenar, terminar
    /// y los sí / no valen tal cual, y sin escucha abierta todo sigue como estaba.
    fn para_ella(&self, texto: &str) -> Option<(String, bool)> {
        use nucleo::escucha::{Juicio, juzgar, saluda};
        let (nombre, permiso) = (&self.config.asistente, self.sesion.vista().fase == Fase::Permiso);
        if !self.abierta()
            || permiso
            || saluda(texto, nombre)
            || matches!(conversacion::clasificar(texto, nombre, permiso), Dicho::Frenar | Dicho::Terminar | Dicho::Cerrarse | Dicho::Ruido)
        {
            return Some((texto.to_string(), false));
        }
        // Le acaba de preguntar algo («¿Qué te dibujo?») o la frase sigue la anterior («Necesito que me dibujes» … «un
        // paisaje nocturno.», en minúscula): es la respuesta, no una duda.
        if !self.suena_ahora() && self.sesion.espera_respuesta(self.ahora(), texto) {
            return Some((texto.to_string(), false));
        }
        // «Rellénalo de verde» justo después de dibujar habla de ese dibujo.
        if !self.suena_ahora() && self.dibujante.es_retoque(texto) {
            return Some((texto.to_string(), false));
        }
        let suena = self.suena_ahora();
        let (frase, duda) = match juzgar(texto, nombre, self.sesion.idioma(), true, suena) {
            Juicio::Orden(o) => (o, false),
            // Las últimas dudas eran la tele: no se gasta la IA en más hasta que le digas algo claro.
            Juicio::Duda { pide: false, .. } if self.sesion.ruidos_seguidos() >= DUDAS_EN_VANO => return None,
            Juicio::Duda { texto, pide } => (texto, !pide),
            Juicio::Charla => return None,
        };
        // Con un vídeo sonando, lo que no tiene forma de orden se queda en duda.
        let duda = duda || (suena && !nucleo::atencion::para_mi_con_algo_sonando(&frase, nombre, false));
        Some((frase, duda))
    }

    /// En plena conversación, su dueño sigue hablando sin forma de orden («…la programación de los ciclos de la
    /// lavadora», 27-12): decide el cerebro, que sabe de qué hablaban. Darlo por charla parecía que dejaba de oír. Tras
    /// `DUDAS_EN_VANO` que no eran para ella, espera a que le digan algo claro.
    fn sigue_la_charla(&self, texto: &str, de_quien: quien::Quien, entre_voces: bool) -> bool {
        self.abierta()
            && self.mira_quien_habla()
            && de_quien == quien::Quien::Conocida
            && !entre_voces
            && !self.suena_ahora()
            && !self.sesion.ocupada()
            && self.sesion.ruidos_seguidos() < DUDAS_EN_VANO
            && nucleo::escucha::dice_algo(texto)
    }

    /// ¿Lo que dice su dueño continúa lo que acaba de pedirle? «Está muy oscuro» tras un dibujo no necesita más contexto: había
    /// que repetirlo entero (28-12). Con otra persona hablando, o si lo último no era para ella, se queda en duda.
    fn sigue_la_tarea(&self, texto: &str) -> bool {
        self.abierta()
            && self.mira_quien_habla()
            && !self.suena_ahora()
            && !self.sesion.ocupada()
            && self.en_llamada.is_none()
            && self.sesion.ruidos_seguidos() == 0
            && self.ultima_actividad.elapsed() < SIGUE_LA_TAREA
            && self.ajena_en.is_none_or(|t| t.elapsed() >= OTRA_PERSONA)
            && texto.split_whitespace().count() <= 25
    }

    /// En reposo, ¿sigue siendo con ella lo que diga su dueño? Dormirla o cerrarla, no: ahí hace falta su nombre. Cerrar algo
    /// tampoco se da por supuesto: «ciérralo», dicho a otra persona, le quitaría la ventana. Recién abierta aún no ha
    /// hablado con nadie («Ciérrala, ábrela», 28-12).
    fn aun_con_ella(&self, texto: &str, de_quien: quien::Quien) -> bool {
        use nucleo::locales::{AccionLocal, Intencion, intencion};
        let nombre = &self.config.asistente;
        let cierra = matches!(intencion(texto, nombre), Some(Intencion::Local(AccionLocal::Cerrar { .. } | AccionLocal::CerrarSinGuardar { .. })));
        self.atendida.is_some()
            && !cierra
            && self.mira_quien_habla()
            && de_quien == quien::Quien::Conocida
            && !self.suena_ahora()
            && self.en_llamada.is_none()
            && self.ultima_actividad.elapsed() < AUN_CON_ELLA
            && self.ajena_en.is_none_or(|t| t.elapsed() >= OTRA_PERSONA)
            && !conversacion::pide_cerrarse(texto, nombre)
            && !conversacion::pide_dormirse(texto, nombre)
    }

    fn notar_ajena(&mut self, de_quien: quien::Quien, texto: &str) {
        if de_quien == quien::Quien::Otra && texto.split_whitespace().count() >= 3 {
            self.ajena_en = Some(Instant::now());
        }
    }

    /// Con un vídeo sonando, una duda suele ser el vídeo; pero corta y justo después de atenderte es una corrección
    /// tuya («otros treinta, por favor»). El audio del PC ya va restado del micrófono.
    fn duda_con_video_vale(&self, texto: &str) -> bool {
        self.eco_cancelado && !self.voces_de_fondo && self.ultima_actividad.elapsed() < Duration::from_secs(20) && texto.split_whitespace().count() <= 12
    }

    /// En reposo, sin que la nombren: la orden que hay en lo oído, si es una orden de verdad. Con música o un vídeo
    /// sonando solo valen las que se cumplen aquí mismo; en una llamada, ninguna (hablas con otra persona).
    /// `reciente`: hace poco que habló con su dueño y es él quien habla.
    fn orden_sin_nombre(&self, texto: &str, segundos: f32, reciente: bool) -> Option<String> {
        use nucleo::escucha::{Juicio, juzgar};
        if !self.abierta() || self.es_su_eco(texto) {
            return None;
        }
        let (nombre, suena) = (&self.config.asistente, self.suena_ahora());
        // «Hola», «¿me escuchas?» poco después de hablar con ella: sigue siendo con ella.
        if !suena
            && self.en_llamada.is_none()
            && self.ultima_actividad.elapsed() < Duration::from_secs(5 * 60)
            && nucleo::escucha::saluda(texto, nombre)
        {
            return Some(texto.to_string());
        }
        let orden = match juzgar(texto, nombre, self.sesion.idioma(), reciente, suena) {
            // Dentro de una voz que no para, solo lo que se cumple tal cual («abre la calculadora»).
            Juicio::Orden(o) if segundos < SEGUNDOS_VOZ_SIN_PARAR || nucleo::locales::intencion(&o, nombre).is_some() => o,
            // Un «quiero que…» dentro de una voz que no para es la tele o una charla, no una petición para ella.
            Juicio::Duda { texto: o, pide: true } if segundos < SEGUNDOS_VOZ_SIN_PARAR => o,
            _ => return None,
        };
        if conversacion::empieza_con_nombre(&orden, nombre) {
            return Some(orden);
        }
        if suena && !matches!(nucleo::locales::intencion(&orden, nombre), Some(nucleo::locales::Intencion::Local(_))) {
            return None;
        }
        if let Some(programa) = &self.en_llamada {
            manos::sistema::anotar("EN LLAMADA", &format!("{programa} usa el micrófono: mientras tanto solo atiendo si me nombran"));
            return None;
        }
        Some(orden)
    }

    /// El oído se cerró por un problema: se anota, se avisa una vez y se vuelve a abrir solo. Antes se quedaba sordo hasta
    /// que lo abrieras tú, con la línea igual que si escuchara (22-12).
    fn fallo_el_oido(&mut self, fallo: FalloOido) {
        self.oido.cerrar();
        self.atento = false;
        let espera = ESPERAS_OIDO[(self.fallos_oido as usize).min(ESPERAS_OIDO.len() - 1)];
        self.fallos_oido += 1;
        if self.anotar_oido() {
            manos::sistema::anotar("OÍDO", &format!("se cerró ({fallo:?}): lo abro otra vez en {} s", espera.as_secs()));
        }
        // El primer corte casi siempre se arregla solo: no molesta con un aviso.
        if self.fallos_oido == 2 || !matches!(fallo, FalloOido::Otro(_)) && self.fallos_oido == 1 {
            let aviso = self.aviso_del_oido(fallo);
            self.avisar(Quien::Aviso, aviso);
        } else {
            self.pintar();
        }
        self.reabrir_oido.start(TimerMode::SingleShot, espera, || {
            con_control(|c| {
                c.reabrir_oido.stop();
                c.revisar_atento();
            })
        });
    }

    /// Los primeros cortes seguidos se anotan; los demás no, para no llenar el registro.
    fn anotar_oido(&self) -> bool {
        self.fallos_oido as usize <= ESPERAS_OIDO.len()
    }

    fn aviso_del_oido(&self, fallo: FalloOido) -> String {
        let idioma = self.sesion.idioma();
        match fallo {
            FalloOido::Microfono => {
                self.ui.set_ayuda_privacidad(true);
                t(idioma, Clave::SinMicrofono).to_string()
            }
            FalloOido::SinMotor => t(idioma, Clave::SinOido).to_string(),
            FalloOido::Otro(m) => con(idioma, Clave::Fallo, &m),
        }
    }

    // ───────────── atenta a su nombre ─────────────

    /// ¿Queda el micrófono atento a su nombre? Ya configurada (con nombre), con la opción puesta, sin la bienvenida
    /// abierta y sin que hayas apagado el micrófono. Con los ajustes abiertos también (es otra ventana: si se queda
    /// abierta detrás, no puede dejarla sorda); sus muestras de voz no cuentan como llamada.
    fn debe_quedar_atento(&self) -> bool {
        self.config.nombre_elegido
            && self.config.voz.atento_al_nombre
            && !self.sin_atento
            && !self.config.asistente.trim().is_empty()
            && !self.bienvenida_abierta()
            && self.hay_oido()
    }

    /// Abre o cierra la escucha de su nombre según toque (en una conversación el micrófono ya está abierto).
    pub(super) fn revisar_atento(&mut self) {
        if self.conversando {
            return;
        }
        let debe = self.debe_quedar_atento();
        if debe && (!self.atento || !self.oido.abierto()) {
            self.atento = true;
            self.eco_cancelado = false;
            if self.anotar_oido() {
                manos::sistema::anotar("ATENTO", &format!("escucho por si dices «{}»", self.config.asistente));
            }
            self.oido.abrir(self.ajustes_oido(), |e| enviar(move |c| c.del_oido(e)));
            // Sin escucha abierta solo busca el nombre: lo largo que no lo nombra no se transcribe entero.
            self.ajustar_modo_nombre();
        } else if !debe && self.atento {
            self.dejar_atento();
        }
        self.ui.set_sordo(!self.oido.abierto());
    }

    pub(super) fn dejar_atento(&mut self) {
        if !self.atento {
            return;
        }
        self.atento = false;
        if !self.conversando {
            self.oido.cerrar();
        }
        manos::sistema::anotar("ATENTO", "ya no escucho mi nombre");
    }

    /// Atenta a su nombre: solo una frase que empiece llamándola abre la conversación (y lo que sigue al nombre es
    /// la orden). Lo demás ni se anota: es lo que se habla cerca del PC.
    fn del_oido_atento(&mut self, e: EventoOido) {
        match e {
            EventoOido::Abierto { eco, detalle } => {
                self.eco_cancelado = eco;
                manos::sistema::anotar("OÍDO", &format!("atento a mi nombre: {detalle}"));
            }
            EventoOido::Llamada => {
                if !self.sonando_muestra() {
                    manos::sistema::anotar("OÍDO", "me llamas entre otras voces: te atiendo");
                    self.atender();
                }
            }
            EventoOido::Frase { texto, detalle, segundos, entre_voces, huella, .. } => {
                self.notar_voz_de_fondo(entre_voces);
                self.fallos_oido = 0;
                let texto = nucleo::oido_corregido::corregir(&texto, self.sesion.idioma());
                if self.sonando_muestra() {
                    return;
                }
                let quien = self.quien_habla(huella.as_ref(), segundos, entre_voces);
                self.notar_ajena(quien, &texto);
                let reciente = self.aun_con_ella(&texto, quien);
                if conversacion::empieza_con_nombre(&texto, &self.config.asistente) {
                    manos::sistema::anotar("OÍDO", &format!("«{texto}» ({detalle}): me llamaste"));
                    if !entre_voces {
                        self.aprender_voz(huella.as_ref(), segundos, &texto, false);
                    }
                    self.llamado_por_nombre(texto);
                } else if let Some(orden) = self.orden_sin_nombre(&texto, segundos, reciente) {
                    let vale = self.vale_sin_nombre(quien, huella.as_ref(), &orden);
                    // Con su voz ya conocida, una ajena no la despierta ni repitiendo (el estribillo de una canción).
                    let insiste = !vale && !(quien == nucleo::quien::Quien::Otra && self.voces.conocidas() > 0) && self.insiste(&orden);
                    if !vale && !insiste {
                        manos::sistema::anotar("OTRA VOZ", &format!("parecía una orden, sin nombrarme ({quien:?}, {}): no la atiendo", self.parecido(huella.as_ref())));
                        self.contar_descartada(&texto);
                        self.pedir_el_nombre(quien);
                        return;
                    }
                    let para_ella = insiste || self.se_cumple_aqui(&orden);
                    if !entre_voces {
                        self.aprender_voz(huella.as_ref(), segundos, &orden, para_ella);
                    }
                    manos::sistema::anotar("OÍDO", &format!("«{orden}» ({detalle} · {quien:?}, {}): parece una orden, sin nombrarme", self.parecido(huella.as_ref())));
                    self.sin_nombrarla = (!conversacion::empieza_con_nombre(&orden, &self.config.asistente)).then(Instant::now);
                    self.llamado_por_nombre(orden);
                } else {
                    self.contar_descartada(&texto);
                }
            }
            EventoOido::Fallo(fallo) => {
                self.fallo_el_oido(fallo);
            }
            EventoOido::Empezo if self.abierta() => {
                // Para cuando acabe la frase: saber si suena un vídeo y tener al cerebro despierto.
                self.mirar_si_suena();
                thread::spawn(|| {
                    let programa = voz::llamadas::en_llamada();
                    enviar(move |c| c.en_llamada = programa);
                });
                if !self.suena_ahora() && self.desperto.is_none_or(|t| t.elapsed() > Duration::from_secs(60)) {
                    self.desperto = Some(Instant::now());
                    self.calentar();
                }
            }
            EventoOido::Nivel(_) | EventoOido::Empezo | EventoOido::Nada | EventoOido::SinEntender { .. } => {}
        }
    }

    /// Dijiste su nombre: empieza la conversación sin tocar nada (la línea de estado escucha y tu ventana sigue
    /// con el foco) y lo que dijiste tras el nombre va como orden.
    fn llamado_por_nombre(&mut self, texto: String) {
        self.atender();
        self.atendida = Some((texto.clone(), Instant::now()));
        self.frase(texto, true);
        self.decir_lo_pendiente();
    }

    /// Lo dicho sonó con otra voz detrás: durante un rato, esa voz ni la calla ni la hace esperar.
    fn notar_voz_de_fondo(&mut self, entre_voces: bool) {
        if entre_voces {
            self.voz_de_fondo_hasta = Some(Instant::now() + VOZ_DE_FONDO);
        }
    }

    /// Lo que oyó en reposo y no era para ella: solo cuántas veces y cuántas palabras, como mucho una línea cada 15 s
    /// (sin esto, el registro no dejaba saber si no oía o si oía y lo descartaba).
    fn contar_descartada(&mut self, texto: &str) {
        self.descartadas.0 += 1;
        self.descartadas.1 += texto.split_whitespace().count();
        if self.descartadas_en.is_none_or(|t| t.elapsed() >= Duration::from_secs(15)) {
            let (frases, palabras) = std::mem::take(&mut self.descartadas);
            manos::sistema::anotar("CHARLA", &format!("en reposo: {frases} frases ({palabras} palabras) que no eran para mí"));
            self.descartadas_en = Some(Instant::now());
        }
    }

    /// Abre la conversación desde el reposo y muestra que te atiende.
    fn atender(&mut self) {
        // Con los ajustes abiertos: se guardan y se cierran, y te atiende.
        if self.ajustes_abiertos() {
            self.cerrar_ajustes_al_llamarla();
        }
        self.atento = false;
        self.plegar.stop();
        if self.modo == Modo::Punto {
            self.poner_modo(self.modo_de_trabajo());
        }
        self.empezar_conversacion();
    }

    /// Lo que dijiste: una orden (ahora o en fila), un freno, un sí o un no, o el final de la conversación.
    /// `clara`: los dos oídos la oyeron igual (ver `nucleo::atencion::oido_claro`).
    fn frase(&mut self, texto: String, clara: bool) {
        let fase = self.sesion.vista().fase;
        let ocupada = self.sesion.ocupada();
        // Con música o un vídeo sonando, la letra de una canción no puede dar órdenes («dale», «mira cómo se mueve»).
        // Vale lo que es para ella (nucleo::atencion): su nombre, una orden que se cumple aquí mismo («cierra esa
        // canción», «abre Paint») o una orden clara («necesito que…», «pon…», «cierra…»). Con voces de fondo
        // (gente hablando cerca) solo el nombre o una orden conocida. Frenar lo que hace vale siempre.
        let suena = self.suena_ahora();
        // «Hola», «¿me escuchas?», su nombre solo: contesta en el acto. Callar parecía que se había colgado (22-12).
        if (!suena || conversacion::empieza_con_nombre(&texto, &self.config.asistente))
            && fase != Fase::Permiso
            && nucleo::escucha::saluda(&texto, &self.config.asistente)
        {
            manos::sistema::anotar("SALUDO", if ocupada { "me llamaste: sigo con lo que estoy" } else { "me llamaste: te escucho" });
            self.ultima_actividad = Instant::now();
            self.aplicar(Entrada::Saludo);
            return;
        }
        let frena = (ocupada || matches!(fase, Fase::Permiso | Fase::Hablando))
            && conversacion::clasificar(&texto, &self.config.asistente, false) == Dicho::Frenar;
        // Con voces de fondo, una orden clara («vale, cierra Paint») oída igual por los dos oídos también vale.
        let solo_con_nombre = self.voces_de_fondo && !clara && ocupada;
        let para_mi = nucleo::atencion::para_mi_con_algo_sonando(&texto, &self.config.asistente, solo_con_nombre);
        if suena && !frena && !para_mi {
            manos::sistema::anotar("IGNORADO", &format!("«{texto}» (suena algo: no parece una orden ni empieza con «{}»)", self.config.asistente));
            let libre = !ocupada && matches!(fase, Fase::Escuchando | Fase::Reposo);
            if !self.nombre_explicado && libre {
                self.nombre_explicado = true;
                let aviso = con(self.sesion.idioma(), Clave::DiMiNombre, &self.config.asistente);
                self.aplicar(Entrada::Oido { resultado: Err(aviso), ahora_ms: self.ahora() });
            }
            return;
        }
        let dicho = conversacion::clasificar(&texto, &self.config.asistente, fase == Fase::Permiso);
        if dicho != Dicho::Ruido {
            self.ultima_actividad = Instant::now();
        }
        match dicho {
            Dicho::Ruido => {}
            Dicho::Terminar => self.terminar_conversacion(true),
            Dicho::Cerrarse => self.salir("me lo pediste de viva voz"),
            Dicho::Frenar => {
                if ocupada || matches!(fase, Fase::Permiso | Fase::Hablando) {
                    self.freno_por_voz = true;
                    self.aplicar(Entrada::Freno);
                    self.freno_por_voz = false;
                }
            }
            Dicho::Respuesta(si) => self.responder(si),
            Dicho::Orden(orden) => {
                self.ui.set_orden("".into());
                // «Abre los ajustes», «cambia tu voz»: el panel, sin gastar la IA.
                if nucleo::ajustes::pide_ajustes(&orden, &self.config.asistente) {
                    self.abrir_ajustes();
                    return;
                }
                // Si estaba trabajando, se le pasa sin frenarlo (SIGUE); si hablaba, se calla y va lo nuevo.
                if fase == Fase::Hablando {
                    manos::sistema::anotar("INTERRUMPE", &orden);
                }
                self.preparar_orden();
                self.aplicar(Entrada::Orden { texto: orden, ahora_ms: self.ahora() });
            }
        }
    }

    /// Escribir es elegir el teclado: deja de escuchar.
    fn escribiendo(&mut self) {
        self.terminar_conversacion(false);
    }

    // ───────────── idioma, voz y archivos (también desde los ajustes) ─────────────

    fn aplicar_config_a_ui(&mut self) {
        let ui = &self.ui;
        ui.set_voz_activa(self.config.voz.hablar);
        self.ajustes_ui.set_voz_activa(self.config.voz.hablar);
        self.ajustes_ui.set_idioma(self.config.idioma.indice() as i32);
        let idioma = self.config.idioma;
        nucleo::paquetes::activar(idioma);
        // El español es el idioma original de la interfaz.
        let codigo = if idioma == Idioma::Es { "" } else { idioma.codigo() };
        let _ = slint::select_bundled_translation(codigo);
        ui.set_idioma(idioma.indice() as i32);
        ui.set_rtl(idioma.de_derecha_a_izquierda());
        self.poner_nombre_en_ui();
    }

    /// El nombre que se ve en la pastilla y en los ajustes (ninguno hasta que se lo pongas).
    pub(super) fn poner_nombre_en_ui(&self) {
        let nombre = if self.config.nombre_elegido { self.config.asistente.as_str() } else { "" };
        self.ui.set_nombre(nombre.into());
        self.ajustes_ui.set_nombre(nombre.into());
    }

    fn elegir_idioma(&mut self, i: i32) {
        let Some(idioma) = Idioma::TODOS.get(i as usize).copied() else { return };
        if idioma == self.config.idioma {
            return;
        }
        let antes = self.config.idioma;
        self.config.idioma = idioma;
        self.traducir_forma(antes);
        self.guardar_config();
        self.sesion.cambiar_idioma(idioma);
        self.poner_cerebro();
        self.aplicar_config_a_ui();
        if !self.sesion.ocupada() {
            self.renovar_sesion();
        }
        self.pintar();
    }

    fn alternar_voz(&mut self) {
        self.config.voz.hablar = !self.config.voz.hablar;
        self.guardar_config();
        self.sesion.cambiar_voz(self.config.voz.hablar);
        if !self.config.voz.hablar {
            self.habla += 1;
            self.pausada = None;
            self.boca.callar();
        }
        self.aplicar_config_a_ui();
    }

    fn guardar_config(&mut self) {
        self.rutas.guardar_config(&self.config);
        self.config_fecha = fecha(&self.rutas.config);
    }

    /// «Opciones avanzadas»: el archivo de configuración (lo que el panel no muestra).
    fn abrir_configuracion(&mut self) {
        self.cerrar_todo();
        let _ = plataforma::abrir::texto(&self.rutas.config);
    }

    fn abrir_registro(&mut self) {
        self.cerrar_todo();
        let _ = plataforma::abrir::texto(self.rutas.registro_listo());
    }

    /// Cierra la cápsula (y la ventana de ajustes, guardando lo escrito) para dejar paso a otra ventana.
    fn cerrar_todo(&mut self) {
        if self.bienvenida_abierta() {
            self.cerrar_bienvenida();
            return;
        }
        if self.ajustes_abiertos() {
            self.plegar_ajustes();
            let _ = self.ajustes_ui.hide();
        }
        self.cerrar(false);
    }

    /// Sin permiso para el micrófono: abre la página del sistema donde se da.
    fn abrir_privacidad(&mut self) {
        let _ = plataforma::abrir::permisos_del_microfono();
        self.ui.set_ayuda_privacidad(false);
        self.cerrar(false);
    }

    /// Si guardaste cambios en la configuración, se aplican al momento.
    fn mirar_config(&mut self) {
        let ahora = fecha(&self.rutas.config);
        if ahora == self.config_fecha {
            return;
        }
        self.config_fecha = ahora;
        let carga = self.rutas.cargar_config();
        if let Some(e) = carga.error {
            self.avisar(Quien::Aviso, e);
            return;
        }
        let nueva = carga.config;
        if nueva == self.config {
            return;
        }
        let cambia_atajo = nueva.atajo != self.config.atajo;
        let cambia_voz = nueva.voz != self.config.voz;
        let cambia_cerebro = nueva.cerebro != self.config.cerebro
            || nueva.idioma != self.config.idioma
            || nueva.asistente != self.config.asistente
            || nueva.persona != self.config.persona
            || nueva.personalidad != self.config.personalidad
            || nueva.sin_preguntar != self.config.sin_preguntar;
        self.config = nueva;
        if self.sesion.ocupada() {
            self.sesion.cambiar_idioma(self.config.idioma);
            self.sesion.cambiar_voz(self.config.voz.hablar);
            self.sesion.sin_preguntar(self.config.sin_preguntar);
        } else {
            self.renovar_sesion();
        }
        if cambia_cerebro {
            self.poner_cerebro();
        }
        if cambia_atajo {
            self.registrar_atajo();
        }
        if cambia_voz {
            self.ajustar_boca();
        }
        self.aplicar_config_a_ui();
        let nota = match &self.cerebro {
            Err(e) => (Quien::Aviso, e.clone()),
            Ok(_) => self.nota.clone().filter(|(q, _)| *q == Quien::Aviso && cambia_atajo).unwrap_or((
                Quien::Asistente,
                t(self.config.idioma, Clave::ConfigAplicada).to_string(),
            )),
        };
        self.avisar(nota.0, nota.1);
    }

    /// Un mensaje propio de la app en la línea de estado (se pliega sola).
    fn avisar(&mut self, quien: Quien, texto: String) {
        // Encogida, lo que solo informa no la abre.
        if self.barra.recogida && quien != Quien::Aviso {
            self.pintar();
            return;
        }
        self.nota = Some((quien, texto));
        if self.modo == Modo::Punto {
            self.poner_modo(Modo::Estado);
        }
        self.pintar();
    }

    fn registrar_atajo(&mut self) {
        if let Some(r) = self.atajo_registrado.take() {
            r.soltar();
            thread::sleep(Duration::from_millis(50));
        }
        let elegido = match atajo::parsear(&self.config.atajo) {
            Ok(a) => a,
            Err(e) => {
                self.atajo = self.config.atajo.clone();
                self.nota = Some((Quien::Aviso, e));
                return;
            }
        };
        // El elegido primero; si otro programa ya lo usa, el primero libre de las alternativas.
        let candidatos = std::iter::once((self.config.atajo.clone(), elegido.clone())).chain(
            atajo::ALTERNATIVAS.iter().filter_map(|t| atajo::parsear(t).ok().map(|a| (t.to_string(), a))),
        );
        for (texto, a) in candidatos {
            match atajo::registrar(&a, || enviar(|c| c.llamar(true))) {
                Ok(r) => {
                    self.atajo_registrado = Some(r);
                    self.atajo = a.texto.clone();
                    if a != elegido {
                        self.config.atajo = texto;
                        self.guardar_config();
                    }
                    return;
                }
                Err(SinAtajo::Ocupado(e)) => manos::sistema::anotar("ATAJO", &format!("{} está ocupado ({e})", a.texto)),
                // Con otro atajo pasaría lo mismo, y decir que está ocupado sería mentira.
                Err(SinAtajo::NoSePuede(e)) => {
                    manos::sistema::anotar("ATAJO", &format!("sin atajo: {e}"));
                    self.atajo = elegido.texto.clone();
                    return;
                }
            }
        }
        self.atajo = elegido.texto.clone();
        self.nota = Some((Quien::Aviso, con(self.config.idioma, Clave::AtajoOcupado, &elegido.texto)));
    }

    fn salir(&mut self, motivo: &str) {
        manos::sistema::anotar("SALIR", motivo);
        // Se va a la vista ya, no vuelve a escuchar y, pase lo que pase al soltar lo demás, termina: el 26-12 hubo que
        // pulsar «Cerrar» dos veces.
        self.sin_atento = true;
        let _ = self.ui.hide();
        thread::spawn(|| {
            thread::sleep(Duration::from_secs(3));
            std::process::exit(0);
        });
        if self.ajustes_abiertos() || self.bienvenida_abierta() {
            self.aplicar_textos();
        }
        raton::poner(None, false, 1.0, (0.0, 0.0, 0.0, 0.0));
        self.detener_cerebro();
        self.boca.callar();
        self.oido.cerrar();
        // Al soltar el cerebro se cierra su proceso (y con él las manos).
        self.cerebro = Err(String::new());
        let _ = slint::quit_event_loop();
    }
}
