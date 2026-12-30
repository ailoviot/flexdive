//! El oído de flexDive: micrófono abierto (con cancelación de eco y de ruido), detector de voz neuronal
//! (Silero) y el reconocedor local del idioma (Parakeet o TinyASR). Quien viene de una versión vieja oye con Whisper
//! mientras llega el suyo. Mientras está abierto, cada frase que dices llega como un evento, también mientras flexDive trabaja o habla: si empiezas a hablar encima, llega `Empezo` y la app se calla al instante.
//! Nada sale del PC: el audio se transcribe aquí mismo.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;

use nucleo::quien::Huella;

use crate::huella::Huellas;
use crate::microfono;
use crate::motor::{self, Motor};
use crate::silero::{AjustesNeuronal, DetectorNeuronal, Silero, VENTANA};
use crate::vad::{Ajustes, Detector, EventoVoz};

/// Por qué no se pudo escuchar (la app lo dice en el idioma de la persona).
#[derive(Clone, Debug, PartialEq)]
pub enum FalloOido {
    /// Sin micrófono o sin permiso para usarlo.
    Microfono,
    /// Falta `oido.exe` o el modelo de voz.
    SinMotor,
    Otro(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum EventoOido {
    /// El micrófono quedó abierto: si cancela el eco (se le puede hablar encima) y con qué (para el registro).
    Abierto { eco: bool, detalle: String },
    /// Nivel del micrófono de 0 a 1 (unas 16 veces por segundo).
    Nivel(f32),
    /// Empezaste a hablar (también encima de flexDive, si cancela el eco).
    Empezo,
    /// Te oigo llamarla en medio de otra voz que sigue (la tele); lo que pides llega luego en `Frase`.
    Llamada,
    /// Lo que dijiste, y cómo se oyó: `detalle` para el registro; `segundos` de voz y, si se usó el oído preciso, lo
    /// que había escrito el rápido (`rapido`): en otro alfabeto o vacío, casi siempre era la tele o gente lejos.
    /// `entre_voces`: la dijiste mientras otra voz seguía sonando (la tele).
    Frase { texto: String, detalle: String, segundos: f32, rapido: Option<String>, entre_voces: bool, huella: Option<Huella> },
    /// Hubo sonido, pero no una frase (un golpe, una tos).
    Nada,
    /// Hubo voz, pero no se entendió: lo que salió (para el registro) y de quién puede ser.
    SinEntender { detalle: String, segundos: f32, huella: Option<Huella> },
    /// El oído se cerró por un problema.
    Fallo(FalloOido),
}

#[derive(Clone, Debug, PartialEq)]
pub struct AjustesOido {
    /// `oido.exe`.
    pub motor: PathBuf,
    /// El modelo de Whisper (`ggml-small-q5_1.bin`).
    pub modelo: PathBuf,
    /// El detector de voz (`ggml-silero-v5.1.2.bin`); sin él, se usa el nivel del sonido.
    pub detector: PathBuf,
    /// "es", "en"…
    pub idioma: String,
    /// Texto que orienta al reconocedor (nombres y palabras que suelen salir).
    pub pista: String,
    pub hilos: usize,
    /// El nombre del asistente: con un vídeo sonando, solo se transcribe entero lo que lo nombra.
    pub asistente: String,
    /// Por dónde habla flexDive (vacía = la salida de Windows): de ahí se resta el eco.
    pub salida: String,
    /// El oído rápido: `escucha.exe` y la carpeta de su modelo (Omnilingual, 11 idiomas en uno). Da el texto en
    /// ~0,2 s; si basta (una orden que se cumple aquí mismo, «para», «sí»), se usa ese; si no, el de Whisper, que
    /// empieza a la vez. `None`: solo Whisper, como antes.
    pub rapido: Option<(PathBuf, PathBuf)>,
    /// El rápido es de fiar en este idioma (Parakeet): su texto vale siempre y Whisper ni se carga, así no compiten
    /// por el procesador. Si no arranca y Whisper está, toma el relevo.
    pub rapido_basta: bool,
    /// Para saber quién habla: `escucha.exe` y el modelo de la huella. `None`: no se mira.
    pub huella: Option<(PathBuf, PathBuf)>,
}

/// Hilos del oído rápido: con 2 hace una frase de 2 s en ~0,15 s y deja el resto del procesador a Whisper (con 4
/// cada uno se estorbaban: una frase larga tardaba 2,4 s en vez de 1,8; medido el 21-12).
const HILOS_RAPIDO: usize = 2;

/// Un pedido al oído preciso, que trabaja en su propio hilo (a la vez que el rápido).
struct Pedido {
    audio: Vec<f32>,
    pista: String,
    /// Si ya no hace falta (la frase siguió, o bastó el rápido), se salta sin transcribirlo.
    vigente: Arc<AtomicBool>,
    respuesta: mpsc::Sender<Result<motor::Transcripcion, FalloOido>>,
}

/// Lo que el preciso está transcribiendo (o tiene en fila) para un audio.
struct EnCurso {
    audio: Vec<f32>,
    vigente: Arc<AtomicBool>,
    respuesta: mpsc::Receiver<Result<motor::Transcripcion, FalloOido>>,
}

impl EnCurso {
    fn soltar(self) {
        self.vigente.store(false, Ordering::SeqCst);
    }
}

struct Escucha {
    activo: Arc<AtomicBool>,
    silenciado: Arc<AtomicBool>,
    /// Suena un vídeo o música: su audio no se transcribe de más (solo se busca el nombre).
    nombre: Arc<AtomicBool>,
}

/// Lo que hace el motor, en orden.
enum Trabajo {
    /// Lo dicho hasta una pausa corta (por si la frase termina ahí).
    Adelanto { frase: u64, pausa: u64, audio: Vec<f32> },
    /// Los últimos segundos de una voz que no para: ¿la llamas en medio?
    Sondeo { frase: u64, hasta: u32, audio: Vec<f32> },
    /// Lo que dijo la voz más cercana mientras otra seguía de fondo.
    Cercana { frase: u64, audio: Vec<f32> },
    /// Una frase terminada, con su número.
    Frase { frase: u64, audio: Vec<f32> },
}

/// Lo que el motor le dice al detector de una voz que no para.
enum Aviso {
    /// En el sondeo que acabó en `hasta` la llamabas.
    Llamada { frase: u64, hasta: u32 },
    /// Ya se sabe qué pediste.
    Termina { frase: u64 },
    /// Esa frase es para ella: puede ser larga.
    Tuya { frase: u64 },
}

/// La frase que empezó siendo para ella.
struct Tuya {
    frase: u64,
    /// Empezó por su nombre, no solo con algo parecido a una orden.
    nombrada: bool,
}

impl Tuya {
    /// `texto`: el principio de la frase. `None` si no es para ella.
    fn si_lo_es(frase: u64, texto: &str, asistente: &str) -> Option<Tuya> {
        nucleo::llamada::es_tuya(texto, asistente)
            .then(|| Tuya { frase, nombrada: nucleo::conversacion::empieza_con_nombre(texto, asistente) })
    }
}

/// Lo ya transcrito de una orden larga que sigue: el audio hasta esa pausa y su texto.
#[derive(Default)]
struct Fijado {
    audio: Vec<f32>,
    texto: String,
}

/// La llamada que se está siguiendo dentro de una voz que no para.
struct Seguida {
    frase: u64,
    llamada: nucleo::llamada::Llamada,
    /// Lo que pediste, si ya se sabe: la frase no hace falta transcribirla.
    pedido: Option<String>,
    /// ¿Dijo su nombre (o siguió hablando con ella)? Si no, la app decide si era para ella, según de quién sea la voz.
    nombrada: bool,
    huella: Option<Huella>,
    /// Lo que duró solo esa voz, si se sacó aparte (la frase entera incluye la otra).
    segundos: Option<f32>,
}

/// Con un vídeo sonando, de una frase larga primero se transcribe el principio, para ver si es para el asistente.
const SEGUNDOS_PARA_EL_NOMBRE: f32 = 2.5;
/// Una orden de al menos estos segundos de voz va a la IA con el texto del oído rápido (si no lleva nada dictado).
const SEGUNDOS_ORDEN_LARGA: f32 = 3.0;
/// Frases más cortas que esto se transcriben enteras aunque suene algo (una orden dura 2-5 s: «cierra esa
/// canción que no me gustó» 3,6 s, el 21-12). Mirar antes el principio les sumaba ~0,9 s.
const SEGUNDOS_FRASE_CORTA: f32 = 5.0;
/// Una frase que empezó por su nombre es tuya entera y no se sondea. Si solo empezó con algo parecido a una orden, no
/// se sondea durante este rato: más allá, ya puede ser la tele.
const VENTANAS_TUYA: u32 = 8_000 / 32;
/// De una orden larga, cada vez que en una pausa hay más de esto sin fijar, se fija lo transcrito y desde ahí solo se
/// transcribe lo nuevo: al callar, 35 s de voz ya no cuestan 2,4 s (30-12).
const SEGUNDOS_POR_PARTE: f32 = 15.0;
/// Tras llamarla con la tele puesta, lo que digas durante este rato vale sin repetir su nombre.
const SIGUES_CON_ELLA: std::time::Duration = std::time::Duration::from_secs(15);

#[derive(Clone, Default)]
pub struct Oido {
    actual: Arc<Mutex<Option<Escucha>>>,
}

/// Tras hablar flexDive, se ignora un momento más (el eco de la sala).
const COLA_DE_ECO: u32 = 15; // 300 ms
/// Ventanas de 32 ms casi sin voz tras las que el detector «fresco» empieza de cero (≈ 1 s).
const CALMA_PARA_REINICIAR: u32 = 30;

impl Oido {
    pub fn nuevo() -> Oido {
        Oido::default()
    }

    pub fn abierto(&self) -> bool {
        self.actual.lock().map(|a| a.as_ref().is_some_and(|e| e.activo.load(Ordering::SeqCst))).unwrap_or(false)
    }

    /// Abre el micrófono y empieza a escuchar (si ya estaba abierto, no hace nada).
    pub fn abrir(&self, ajustes: AjustesOido, al_evento: impl Fn(EventoOido) + Send + Sync + 'static) {
        let Ok(mut actual) = self.actual.lock() else { return };
        if actual.as_ref().is_some_and(|e| e.activo.load(Ordering::SeqCst)) {
            return;
        }
        let activo = Arc::new(AtomicBool::new(true));
        let silenciado = Arc::new(AtomicBool::new(false));
        let nombre = Arc::new(AtomicBool::new(false));
        *actual = Some(Escucha { activo: activo.clone(), silenciado: silenciado.clone(), nombre: nombre.clone() });
        drop(actual);

        let al_evento = Arc::new(al_evento);
        let avisar = {
            let activo = activo.clone();
            let al_evento = al_evento.clone();
            move |e: EventoOido| {
                if activo.load(Ordering::SeqCst) {
                    al_evento(e);
                }
            }
        };
        let fallar = {
            let activo = activo.clone();
            let al_evento = al_evento.clone();
            move |f: FalloOido| {
                // Solo el primer fallo se cuenta; luego todo se cierra.
                if activo.swap(false, Ordering::SeqCst) {
                    al_evento(EventoOido::Fallo(f));
                }
            }
        };

        // Las frases van del micrófono a los motores por aquí; el micrófono nunca espera a la transcripción.
        let (tx, rx) = mpsc::channel::<Trabajo>();
        // Lo que se supo de la última pausa adelantada: (su número, si lo dicho suena completo).
        let veredicto: Arc<Mutex<Option<(u64, bool)>>> = Arc::new(Mutex::new(None));
        let hay_rapido = ajustes.rapido.is_some();
        // Lo que el motor sabe de una voz que no para, para el detector.
        let (tx_aviso, rx_aviso) = mpsc::channel::<Aviso>();

        // El preciso (Whisper), en su hilo: así trabaja a la vez que el rápido y no hace esperar a nadie.
        let (tx_preciso, rx_preciso) = mpsc::channel::<Pedido>();
        {
            let (f, act) = (fallar.clone(), activo.clone());
            let diferido = ajustes.rapido_basta && hay_rapido;
            let (exe, modelo, idioma, hilos) = (ajustes.motor.clone(), ajustes.modelo.clone(), ajustes.idioma.clone(), ajustes.hilos);
            thread::spawn(move || {
                let arrancar = || Motor::arrancar(&exe, &modelo, &idioma, hilos);
                // Con un rápido de fiar, solo se carga si algún día hace falta (el rápido no arrancó).
                let mut listo = if diferido { None } else { Some(match arrancar() {
                    Ok(m) => m,
                    Err(e) => return f(e),
                }) };
                while let Ok(p) = rx_preciso.recv() {
                    if !act.load(Ordering::SeqCst) {
                        return;
                    }
                    if p.vigente.load(Ordering::SeqCst) {
                        if listo.is_none() {
                            listo = Some(match arrancar() {
                                Ok(m) => m,
                                Err(e) => return f(e),
                            });
                        }
                        let Some(motor) = listo.as_mut() else { return };
                        let _ = p.respuesta.send(motor.transcribir(&p.audio, &p.pista));
                    }
                }
            });
        }

        let (a, f, act) = (avisar.clone(), fallar.clone(), activo.clone());
        let (ajustes_motor, ajustes_detector) = (ajustes.motor.clone(), ajustes.detector.clone());
        let salida = ajustes.salida.clone();
        let (veredicto_motor, nombre_motor) = (veredicto.clone(), nombre.clone());
        thread::spawn(move || {
            let hz = crate::vad::HZ as f32;
            let huellas = Huellas::nuevas(ajustes.huella.clone());
            // La huella que ya se calcula de lo dicho hasta la última pausa.
            let mut huella_adelantada = None;
            // Si el rápido no arranca (falta el modelo), se sigue solo con el preciso, como antes.
            let arrancado = ajustes.rapido.as_ref().map(|(exe, modelo)| {
                // Solo él transcribe: usa todos los hilos del oído.
                let hilos = if ajustes.rapido_basta { ajustes.hilos } else { HILOS_RAPIDO.min(ajustes.hilos) };
                Motor::arrancar(exe, modelo, &ajustes.idioma, hilos)
            });
            let mut rapido = match arrancado {
                // Es el único que hay: se dice por qué falló y se vuelve a intentar.
                Some(Err(e)) if !ajustes.modelo.is_file() => return f(e),
                otro => otro.and_then(Result::ok),
            };
            // ¿Un solo oído? Sí con un rápido de fiar, y también si no arrancó: `primero` ya usa entonces Whisper.
            let uno_solo = ajustes.rapido_basta || rapido.is_none();
            let pedir = |audio: &[f32]| -> EnCurso {
                let vigente = Arc::new(AtomicBool::new(true));
                let (tx_r, rx_r) = mpsc::channel();
                let _ = tx_preciso.send(Pedido {
                    audio: audio.to_vec(),
                    pista: ajustes.pista.clone(),
                    vigente: vigente.clone(),
                    respuesta: tx_r,
                });
                EnCurso { audio: audio.to_vec(), vigente, respuesta: rx_r }
            };
            let esperar = |e: EnCurso| -> Result<motor::Transcripcion, FalloOido> {
                e.respuesta.recv().unwrap_or_else(|_| Err(FalloOido::Otro("el oído preciso se cerró".into())))
            };
            // El primer oído que contesta: el rápido si está; si no, el preciso (esperándolo).
            let mut primero = |audio: &[f32]| -> Result<motor::Transcripcion, FalloOido> {
                match rapido.as_mut() {
                    Some(m) => m.transcribir(audio, ""),
                    None => esperar(pedir(audio)),
                }
            };
            // Una frase entera, o de la que ya está fijada solo lo nuevo. En una pausa (`fijar`) se guarda lo hecho.
            let mut fijado = Fijado::default();
            let mut entera = |primero: &mut dyn FnMut(&[f32]) -> Result<motor::Transcripcion, FalloOido>, audio: &[f32], fijar: bool| {
                if !audio.starts_with(&fijado.audio) {
                    fijado = Fijado::default();
                }
                let nuevo = &audio[fijado.audio.len()..];
                let mut t = primero(&crate::cercana::sin_lo_de_alrededor(nuevo))?;
                t.texto = nucleo::llamada::unir(&fijado.texto, &t.texto);
                if fijar && nuevo.len() as f32 > SEGUNDOS_POR_PARTE * hz {
                    fijado = Fijado { audio: audio.to_vec(), texto: t.texto.clone() };
                }
                Ok::<_, FalloOido>(t)
            };
            // La última transcripción adelantada: si la frase terminó en esa pausa, su audio es idéntico.
            let mut guardada: Option<(Vec<f32>, motor::Transcripcion)> = None;
            // Con el rápido: lo que el preciso ya empezó en esa pausa, por si la frase termina ahí y va a la IA.
            let mut especulado: Option<EnCurso> = None;
            let idioma = nucleo::Idioma::desde_codigo(&ajustes.idioma).unwrap_or(nucleo::Idioma::Es);
            // La llamada en medio de otra voz, y la frase que empezó siendo para ella (esa no se sondea).
            let mut seguida: Option<Seguida> = None;
            let mut tuya: Option<Tuya> = None;
            let mut llamada_en: Option<std::time::Instant> = None;
            while let Ok(siguiente) = rx.recv() {
                // Lo que se juntó mientras transcribía: de los adelantos solo sirve el último, y solo si no hay
                // nada detrás (si ya llegó la frase, se transcribe la frase).
                let mut cola = vec![siguiente];
                cola.extend(rx.try_iter());
                let n = cola.len();
                for (i, trabajo) in cola.into_iter().enumerate() {
                    if !act.load(Ordering::SeqCst) {
                        return;
                    }
                    match trabajo {
                        Trabajo::Adelanto { .. } if i + 1 < n => {}
                        Trabajo::Adelanto { frase, pausa, audio } => {
                            // Con el oído doble, el preciso empieza ya con este audio (la frase suele acabar en esta
                            // pausa), a la vez que el rápido: si lo rápido basta, lo del preciso se descarta.
                            if hay_rapido && !uno_solo {
                                if let Some(e) = especulado.take() {
                                    e.soltar();
                                }
                                especulado = Some(pedir(&audio));
                            }
                            huella_adelantada = Some((audio.len(), huellas.pedir(&audio)));
                            match entera(&mut primero, &audio, true) {
                                Ok(t) => {
                                    let texto = motor::limpiar(&t, &ajustes.pista);
                                    let completa = texto.as_deref().is_some_and(|x| !nucleo::conversacion::frase_incompleta(x));
                                    if let Ok(mut v) = veredicto_motor.lock() {
                                        *v = Some((pausa, completa));
                                    }
                                    // «Luna,» y una pausa: la frase entera es para ella, también lo que siga.
                                    if tuya.as_ref().is_none_or(|x| x.frase != frase) {
                                        let dicho = nucleo::llamada::con_su_nombre_bien(&t.texto, &ajustes.asistente, idioma, false);
                                        if let Some(x) = Tuya::si_lo_es(frase, &dicho, &ajustes.asistente) {
                                            tuya = Some(x);
                                            let _ = tx_aviso.send(Aviso::Tuya { frase });
                                        }
                                    }
                                    guardada = Some((audio, t));
                                }
                                Err(e) => return f(e),
                            }
                        }
                        Trabajo::Sondeo { .. } if i + 1 < n => {}
                        Trabajo::Sondeo { frase, hasta, audio } => {
                            if tuya.as_ref().is_some_and(|x| x.frase == frase && (x.nombrada || hasta < VENTANAS_TUYA))
                                || seguida.as_ref().is_some_and(|s| s.frase == frase && s.pedido.is_some())
                            {
                                continue;
                            }
                            let texto = match primero(&audio) {
                                Ok(t) => t.texto,
                                Err(e) => return f(e),
                            };
                            let texto = nucleo::llamada::con_su_nombre_bien(&texto, &ajustes.asistente, idioma, false);
                            // Solo cuenta si el sondeo trae la frase desde el principio (los demás empiezan a media voz).
                            if (audio.len() / VENTANA) as u32 >= hasta {
                                if let Some(x) = Tuya::si_lo_es(frase, &texto, &ajustes.asistente) {
                                    tuya = Some(x);
                                    let _ = tx_aviso.send(Aviso::Tuya { frase });
                                    continue;
                                }
                            }
                            let Some(desde) = nucleo::llamada::desde_su_nombre(&texto, &ajustes.asistente, false) else {
                                if let Some(s) = seguida.as_mut().filter(|s| s.frase == frase) {
                                    s.pedido = s.llamada.perdida(&ajustes.asistente, idioma);
                                    if s.pedido.is_some() {
                                        let _ = tx_aviso.send(Aviso::Termina { frase });
                                    }
                                }
                                continue;
                            };
                            if seguida.as_ref().is_none_or(|s| s.frase != frase) {
                                seguida = Some(Seguida { frase, llamada: Default::default(), pedido: None, nombrada: true, huella: None, segundos: None });
                                let _ = tx_aviso.send(Aviso::Llamada { frase, hasta });
                                a(EventoOido::Llamada);
                            }
                            if let Some(s) = seguida.as_mut() {
                                s.pedido = s.llamada.oir(&desde, &ajustes.asistente, idioma);
                                if s.pedido.is_some() {
                                    let _ = tx_aviso.send(Aviso::Termina { frase });
                                }
                            }
                        }
                        Trabajo::Cercana { frase, audio } => {
                            if tuya.as_ref().is_some_and(|x| x.frase == frase) || seguida.as_ref().is_some_and(|s| s.frase == frase && s.pedido.is_some()) {
                                continue;
                            }
                            // A la vez que se transcribe, para no esperarla después.
                            let huella = huellas.pedir(&audio);
                            let texto = match primero(&audio) {
                                Ok(t) => motor::limpiar(&t, ""),
                                Err(e) => return f(e),
                            };
                            let Some(texto) = texto else { continue };
                            // Aislada, «ahora» sola también es su nombre: es la voz que está más cerca.
                            let texto = nucleo::llamada::con_su_nombre_bien(&texto, &ajustes.asistente, idioma, true);
                            let sigues = llamada_en.is_some_and(|t| t.elapsed() < SIGUES_CON_ELLA);
                            let nombrada = nucleo::llamada::desde_su_nombre(&texto, &ajustes.asistente, true);
                            // Una orden sin su nombre también sale ya, con la huella de solo ese tramo: esperar a que la otra
                            // voz callara costó 20 s y mezcló la orden con la charla (26-12).
                            let con_ella = nombrada.is_some() || sigues;
                            let pedido = nombrada.or_else(|| nucleo::llamada::es_tuya(&texto, &ajustes.asistente).then(|| texto.clone()));
                            if pedido.is_some() {
                                let huella = if con_ella { None } else { huella.esperar() };
                                seguida = Some(Seguida { frase, llamada: Default::default(), pedido, nombrada: con_ella, huella, segundos: Some(audio.len() as f32 / hz) });
                                let _ = tx_aviso.send(Aviso::Termina { frase });
                            }
                        }
                        Trabajo::Frase { frase, audio } => {
                            let mut segundos = audio.len() as f32 / hz;
                            let llamada = seguida.take().filter(|s| s.frase == frase);
                            if let Some((texto, (nombrada, huella))) = llamada.as_ref().and_then(|s| Some((s.pedido.clone()?, (s.nombrada, s.huella.clone())))) {
                                let segundos = llamada.as_ref().and_then(|s| s.segundos).unwrap_or(segundos);
                                let detalle = format!("{segundos:.1} s de voz · te oí entre otras voces");
                                // Sin su nombre, aún no se sabe si era para ella.
                                if nombrada {
                                    llamada_en = Some(std::time::Instant::now());
                                }
                                a(EventoOido::Frase { texto, detalle, segundos, rapido: None, entre_voces: true, huella });
                                continue;
                            }
                            // Con un vídeo sonando, una frase larga casi siempre es el vídeo: primero se mira si su
                            // principio es para el asistente (su nombre, una orden), que cuesta una fracción de la entera.
                            if nombre_motor.load(Ordering::SeqCst) && segundos > SEGUNDOS_FRASE_CORTA && llamada.is_none() {
                                let principio = &audio[..(SEGUNDOS_PARA_EL_NOMBRE * hz) as usize];
                                match primero(principio) {
                                    Ok(t) if !nucleo::atencion::podria_ser_para_mi(
                                        &nucleo::llamada::con_su_nombre_bien(&t.texto, &ajustes.asistente, idioma, false),
                                        &ajustes.asistente,
                                    ) =>
                                    {
                                        let detalle = format!(
                                            "suena algo · «{}…» ({segundos:.1} s, no es una orden ni dice el nombre, {} ms)",
                                            t.texto.trim(),
                                            t.ms
                                        );
                                        a(EventoOido::SinEntender { detalle, segundos, huella: None });
                                        continue;
                                    }
                                    Ok(_) => {}
                                    Err(e) => return f(e),
                                }
                            }
                            // Se calcula mientras se transcribe; si la frase acabó en la pausa, ya está.
                            let huella = match huella_adelantada.take() {
                                Some((n, h)) if n == audio.len() => h,
                                _ => huellas.pedir(&audio),
                            };
                            let (t, adelantada) = match guardada.take() {
                                Some((ya, t)) if ya == audio => (t, true),
                                _ => match entera(&mut primero, &audio, false) {
                                    Ok(t) => (t, false),
                                    Err(e) => return f(e),
                                },
                            };
                            // Con voz de sobra y sin texto, el reconocedor se perdió entre varias voces: se le da solo la más
                            // cercana. Antes la frase se perdía entera (hasta 20 s, 27-12).
                            let (t, adelantada) = match t.texto.trim().is_empty().then(|| crate::cercana::trozo_cercano(&audio)).flatten() {
                                Some(trozo) => match primero(&trozo) {
                                    Ok(otra) if !otra.texto.trim().is_empty() => {
                                        segundos = trozo.len() as f32 / hz;
                                        (otra, false)
                                    }
                                    Ok(_) => (t, adelantada),
                                    Err(e) => return f(e),
                                },
                                None => (t, adelantada),
                            };
                            let (voz, fondo) = crate::cercana::voz_y_fondo(&audio);
                            let detalle = |t: &motor::Transcripcion, que: &str, adelantada: bool| {
                                format!(
                                    "{segundos:.1} s de voz a {voz:.0} dB, fondo {fondo:.0} · {} ms{}{que} · confianza {:.2} · sin voz {:.2}",
                                    t.ms,
                                    if adelantada { " (adelantada)" } else { "" },
                                    t.confianza,
                                    t.sin_voz
                                )
                            };
                            let (t, detalle, rapido) = if hay_rapido && !uno_solo {
                                let texto_rapido = motor::limpiar(&t, "");
                                // Basta lo rápido si no va a la IA, y también si va con una orden larga sin nada dictado: ahí la
                                // IA entiende una palabra mal oída por el contexto, y no espera ≈ 0,7 s al oído preciso. Las
                                // cortas, no: el rápido escribe «si era la ventana» o «sieralprelogh» por «cierra…» y la IA
                                // no lo entiende; el preciso las acierta y muchas se cumplen sin la IA (21-12, banco).
                                // La orden larga va con lo rápido solo si se reconoce como orden: si salió ilegible
                                // («aurane sesitoky aura jutu», 21-12) la IA no la entiende y espera al preciso.
                                let basta = |x: &str| {
                                    nucleo::atencion::basta_con_lo_rapido(x, &ajustes.asistente)
                                        || (segundos >= SEGUNDOS_ORDEN_LARGA
                                            && !nucleo::atencion::necesita_letra_exacta(x)
                                            && nucleo::atencion::parece_orden(x, &ajustes.asistente))
                                };
                                if texto_rapido.as_deref().is_some_and(basta) {
                                    if let Some(e) = especulado.take() {
                                        e.soltar();
                                    }
                                    let d = detalle(&t, " · oído rápido", adelantada);
                                    (t, d, None)
                                } else {
                                    // Va a la IA: el texto preciso (ya empezado en la pausa si la frase acabó ahí).
                                    let en_curso = match especulado.take() {
                                        Some(e) if e.audio == audio => e,
                                        otro => {
                                            if let Some(e) = otro {
                                                e.soltar();
                                            }
                                            pedir(&audio)
                                        }
                                    };
                                    match esperar(en_curso) {
                                        Ok(tp) => {
                                            let d = detalle(
                                                &tp,
                                                &format!(" · oído preciso (rápido {} ms: «{}»)", t.ms, t.texto.trim()),
                                                false,
                                            );
                                            let rapido = Some(t.texto.trim().to_string());
                                            (tp, d, rapido)
                                        }
                                        Err(e) => return f(e),
                                    }
                                }
                            } else {
                                let d = detalle(&t, "", adelantada);
                                (t, d, None)
                            };
                            match motor::limpiar(&t, &ajustes.pista) {
                                Some(texto) => {
                                    let espera = std::time::Instant::now();
                                    let huella = huella.esperar();
                                    let detalle = match espera.elapsed().as_millis() {
                                        0 => detalle,
                                        ms => format!("{detalle} · huella +{ms} ms"),
                                    };
                                    let entre_voces = llamada.is_some();
                                    // Con algo sonando, un «ahora» suelto es de lo que suena.
                                    let sola = !nombre_motor.load(Ordering::SeqCst);
                                    let texto = nucleo::llamada::con_su_nombre_bien(&texto, &ajustes.asistente, idioma, sola);
                                    let mut texto = nucleo::llamada::recortar(texto, &ajustes.asistente);
                                    // La llamaste, pero en la frase entera su nombre se perdió: vale lo que se oyó.
                                    if let Some(s) = llamada.filter(|_| !nucleo::llamada::es_tuya(&texto, &ajustes.asistente)) {
                                        texto = s.llamada.texto().to_string();
                                    }
                                    a(EventoOido::Frase { texto, detalle, segundos, rapido, entre_voces, huella })
                                }
                                None => a(EventoOido::SinEntender { detalle: format!("«{}» ({detalle})", t.texto), segundos, huella: huella.esperar() }),
                            }
                        }
                    }
                }
            }
        });

        let (exe, modelo_detector) = (ajustes_motor, ajustes_detector);
        thread::spawn(move || {
            // El nivel (para las barras) siempre; las frases, con Silero si está (si no, con el nivel).
            let mut energia = Detector::nuevo(Ajustes::default());
            // Dos detectores Silero (0,2 ms por ventana cada uno), medidos con resultados/voz:
            // - el continuo nunca se reinicia: con él, lo que queda del eco mientras flexDive habla sale bajo
            //   (≤ 0,6), así que es el que decide si le hablas encima;
            // - el fresco se reinicia tras 1 s de silencio: sin eso, una palabra corta después de un rato callado
            //   («para», «sí») sale con poca seguridad y se perdía. Es el que escucha cuando flexDive calla.
            let mut silero = Silero::arrancar(&exe, &modelo_detector).ok();
            let mut silero_fresco = Silero::arrancar(&exe, &modelo_detector).ok();
            let mut calma = 0u32;
            let mut neuronal = DetectorNeuronal::nuevo(AjustesNeuronal::default());
            let mut ventana: Vec<f32> = Vec::with_capacity(VENTANA * 2);
            let con_eco = AtomicBool::new(false);
            let por_que = Mutex::new(String::new());
            let mut cuenta = 0u32;
            let mut eco = 0u32;
            let mut estaba_silenciado = false;
            let mut anunciado = false;
            let despachar = |ev: EventoVoz, pausa: Option<u64>, frase: u64| match ev {
                EventoVoz::Empezo => avisar(EventoOido::Empezo),
                EventoVoz::Frase(audio) => {
                    let _ = tx.send(Trabajo::Frase { frase, audio });
                }
                EventoVoz::Cercana(audio) => {
                    let _ = tx.send(Trabajo::Cercana { frase, audio });
                }
                EventoVoz::Sondeo { audio, hasta } => {
                    let _ = tx.send(Trabajo::Sondeo { frase, hasta, audio });
                }
                EventoVoz::Pausa(audio) => {
                    if let Some(pausa) = pausa {
                        let _ = tx.send(Trabajo::Adelanto { frase, pausa, audio });
                    }
                }
                EventoVoz::Descartada => avisar(EventoOido::Nada),
            };
            // Diagnóstico: FLEXDIVE_OIDO_VOLCAR = archivo donde guardar lo que llega del micrófono (f32, 16 kHz).
            let ruta_volcado = std::env::var_os("FLEXDIVE_OIDO_VOLCAR").map(PathBuf::from);
            let mut volcado = ruta_volcado.as_ref().and_then(|r| std::fs::File::create(r).ok());
            // Y, al lado, la probabilidad de voz de cada ventana de 32 ms y si flexDive hablaba (f32, f32).
            let mut volcado_prob = ruta_volcado.as_ref().and_then(|r| std::fs::File::create(r.with_extension("prob")).ok());
            let r = microfono::grabar(&activo, &con_eco, &por_que, &salida, |tramo| {
                cuenta += 1;
                if let Some(f) = volcado.as_mut() {
                    use std::io::Write;
                    let bytes: Vec<u8> = tramo.iter().flat_map(|m| m.to_le_bytes()).collect();
                    let _ = f.write_all(&bytes);
                }
                let cancela = con_eco.load(Ordering::SeqCst);
                if !anunciado {
                    anunciado = true;
                    let eco_txt = if cancela {
                        "eco y ruido cancelados".to_string()
                    } else {
                        let m = por_que.lock().map(|m| m.clone()).unwrap_or_default();
                        format!("sin cancelar el eco ({})", if m.is_empty() { "prueba" } else { m.as_str() })
                    };
                    let det = if silero.is_some() { "detector Silero" } else { "detector por nivel" };
                    avisar(EventoOido::Abierto { eco: cancela, detalle: format!("{eco_txt} · {det}") });
                }
                let callado = silenciado.load(Ordering::SeqCst);
                if callado {
                    eco = COLA_DE_ECO;
                } else if eco > 0 {
                    eco -= 1;
                }
                let protegido = callado || eco > 0;
                // Sin cancelación de eco (o sin Silero), mientras flexDive habla no se escucha: se oiría a sí mismo.
                if protegido && !(cancela && silero.is_some()) {
                    if !estaba_silenciado {
                        estaba_silenciado = true;
                        if energia.hablando() || neuronal.hablando() {
                            avisar(EventoOido::Nada);
                        }
                        energia.reiniciar();
                        neuronal.reiniciar();
                        ventana.clear();
                        avisar(EventoOido::Nivel(0.0));
                    }
                    return;
                }
                estaba_silenciado = false;
                let por_nivel = energia.empujar(tramo);
                if let Some(s) = silero.as_mut() {
                    // Con eco cancelado se escucha también mientras habla, pero hace falta más seguridad para empezar.
                    neuronal.exigente(protegido);
                    // Con un vídeo sonando, su audio no se transcribe por adelantado con Whisper (y la pausa que termina
                    // es fija); con el oído rápido sí, que cuesta poco.
                    neuronal.adelantar(hay_rapido || !nombre.load(Ordering::SeqCst));
                    // Su nombre en medio de una voz que no para: solo si flexDive calla (si no, sería su propia voz).
                    neuronal.sondear(hay_rapido && !protegido);
                    neuronal.aislar(hay_rapido);
                    for aviso in rx_aviso.try_iter() {
                        match aviso {
                            Aviso::Llamada { frase, hasta } => neuronal.llamada(frase, hasta),
                            Aviso::Termina { frase } => neuronal.terminar(frase),
                            Aviso::Tuya { frase } => neuronal.es_tuya(frase),
                        }
                    }
                    ventana.extend_from_slice(tramo);
                    while ventana.len() >= VENTANA {
                        let trozo: Vec<f32> = ventana.drain(..VENTANA).collect();
                        match s.probabilidad(&trozo) {
                            Ok(p_continuo) => {
                                let mut p_fresco = None;
                                if let Some(f) = silero_fresco.as_mut() {
                                    let reinicio = if calma == CALMA_PARA_REINICIAR && !protegido { f.reiniciar() } else { Ok(()) };
                                    match reinicio.and_then(|_| f.probabilidad(&trozo)) {
                                        Ok(x) => p_fresco = Some(x),
                                        Err(_) => silero_fresco = None,
                                    }
                                }
                                let p = match p_fresco {
                                    Some(x) if !protegido => x,
                                    _ => p_continuo,
                                };
                                calma = if p_fresco.unwrap_or(p_continuo) < 0.15 { calma.saturating_add(1) } else { 0 };
                                if let Some(f) = volcado_prob.as_mut() {
                                    use std::io::Write;
                                    let _ = f.write_all(&p.to_le_bytes());
                                    let _ = f.write_all(&(if protegido { 1.0f32 } else { 0.0 }).to_le_bytes());
                                }
                                if let Some(ev) = neuronal.empujar(&trozo, p) {
                                    despachar(ev, neuronal.pausa_en_curso(), neuronal.frase_en_curso());
                                }
                                // Si ya se sabe qué dijiste hasta esta pausa, ella decide cuándo termina la frase.
                                if let Some(en_curso) = neuronal.pausa_en_curso() {
                                    let sabido = veredicto.lock().ok().and_then(|v| *v);
                                    if let Some((_, completa)) = sabido.filter(|(p, _)| *p == en_curso) {
                                        neuronal.decidir(completa);
                                    }
                                }
                            }
                            Err(_) => {
                                // Si el detector se cae, se sigue con el nivel.
                                silero = None;
                                ventana.clear();
                                break;
                            }
                        }
                    }
                } else if let Some(ev) = por_nivel {
                    despachar(ev, None, 0);
                }
                if cuenta % 3 == 0 {
                    avisar(EventoOido::Nivel(energia.nivel()));
                }
            });
            if let Err(e) = r {
                fallar(e);
            }
        });
    }

    /// Cierra el micrófono (y el motor, en cuanto termine lo que tenga entre manos).
    pub fn cerrar(&self) {
        if let Ok(mut a) = self.actual.lock() {
            if let Some(e) = a.take() {
                e.activo.store(false, Ordering::SeqCst);
            }
        }
    }

    /// Suena un vídeo o música: lo que oiga no se transcribe por adelantado y, de las frases largas, solo se mira
    /// si empiezan nombrando al asistente (así el audio del vídeo no ocupa al motor ni da órdenes).
    pub fn modo_nombre(&self, si: bool) {
        if let Ok(a) = self.actual.lock() {
            if let Some(e) = a.as_ref() {
                e.nombre.store(si, Ordering::SeqCst);
            }
        }
    }

    /// flexDive está hablando: con el eco cancelado se le puede interrumpir (pide más seguridad para empezar);
    /// sin cancelación, no se escucha (si no, se oiría a sí mismo).
    pub fn silenciar(&self, si: bool) {
        if let Ok(a) = self.actual.lock() {
            if let Some(e) = a.as_ref() {
                e.silenciado.store(si, Ordering::SeqCst);
            }
        }
    }
}

/// La pista de cada idioma: orienta a Whisper hacia órdenes de escritorio y el nombre del asistente.
pub fn pista(idioma: &str, asistente: &str) -> String {
    // Sin «verbo + programa» seguidos en chino, japonés, coreano ni hindi: `motor::limpiar` descarta lo que repite la
    // pista, y allí una orden como «Wordを開いて» ya pasa de 12 bytes.
    match idioma {
        "en" => format!(
            "Commands for {asistente}, a desktop assistant: open, close, close it, play, YouTube, video, song, Paint, Chrome, Word, draw, type, stop."
        ),
        "fr" => format!(
            "Ordres pour {asistente}, un assistant de bureau : ouvre, ferme, ferme-la, mets, YouTube, vidéo, chanson, Paint, Chrome, Word, dessine, écris, arrête."
        ),
        "it" => format!(
            "Comandi per {asistente}, un assistente per il computer: apri, chiudi, chiudila, metti, YouTube, video, canzone, Paint, Chrome, Word, disegna, scrivi, fermati."
        ),
        "de" => format!(
            "Befehle für {asistente}, einen Desktop-Assistenten: öffne, schließe, schließ es, spiel, YouTube, Video, Lied, Paint, Chrome, Word, zeichne, schreib, stopp."
        ),
        "pt" => format!(
            "Pedidos para {asistente}, um assistente de computador: abre, fecha, fecha isso, põe, YouTube, vídeo, música, Paint, Chrome, Word, desenha, escreve, para."
        ),
        "ar" => format!("أوامر لـ {asistente}، مساعد سطح المكتب: افتح الرسام، يوتيوب، كروم، وورد؛ ارسم؛ اكتب؛ توقف."),
        "hi" => format!(
            "{asistente} के लिए निर्देश, एक डेस्कटॉप सहायक: ऐप खोलना (Paint, YouTube, Chrome, Word), चित्र बनाना, लिखना, रुकना।"
        ),
        "ja" => format!("{asistente}への指示（デスクトップアシスタント）：Paint・YouTube・Chrome・Wordの起動、お絵描き、文字入力、停止。"),
        "zh" => format!("给{asistente}的指令（桌面助手）：启动Paint、YouTube、Chrome、Word，画画，打字，停下。"),
        "ko" => format!("{asistente}에게 하는 명령(데스크톱 도우미): 앱 실행(Paint, YouTube, Chrome, Word), 그리기, 입력하기, 멈추기."),
        // Los demás van con Parakeet, que no usa pista; si faltara, a Whisper le bastan los nombres.
        otro if otro != "es" => format!("{asistente}: Paint, YouTube, Chrome, Word."),
        _ => format!(
            "Órdenes para {asistente}, un asistente de escritorio: abre, cierra, ciérralo, quita, pon, YouTube, video, reguetón, canción, Paint, Chrome, Word, dibuja, escribe, para."
        ),
    }
}

/// Hilos para el motor: uno por núcleo físico, como mucho 4. Con más, cuando la voz habla a la vez, los hilos
/// se pisan y una frase de 1 s tardaba hasta 9 s (medido el 20-12: 6 hilos 4,4–9,2 s; 4 hilos 0,8–2,2 s).
pub fn hilos_recomendados() -> usize {
    let n = thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    (n / 2).clamp(2, 4)
}
