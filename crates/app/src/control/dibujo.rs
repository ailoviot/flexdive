//! Dibujar deprisa: una segunda IA, solo dibujante, dicta la escena sin ver la pantalla ni pensar en clics, y otro hilo la
//! pinta en Paint mientras sigue dictando. Lo más simple ni siquiera pasa por la IA (`nucleo::dibujo`).
//!
//! Un modelo se queda trabado de vez en cuando (medido: 1 de cada 6 tarda 18 s en vez de 2). Por eso hay dos dibujantes: si
//! el primero no empieza pronto, sale el segundo con la misma orden y se queda el que antes dicte.
//!
//! Si algo falla antes de pintar (sin cupo, sin sesión, no era un dibujo), la orden sigue su camino de siempre.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use cerebro::Cerebro;
use manos::lienzo::Lienzo;
use nucleo::dibujo::{self, Dictado, Figura, Trazo};
use nucleo::textos::{Clave, t};
use nucleo::sesion::SIGUE;
use nucleo::{Entrada, EventoCerebro};

use slint::Timer;

use super::{Controlador, Tarea, armar_con, con_control, enviar};

/// Si en este tiempo el primero no ha dictado nada, sale el segundo.
const SALE_EL_SEGUNDO: Duration = Duration::from_millis(2_500);
/// Después de esto sin tocar el dibujo, lo que digas ya no se entiende como un retoque.
const DIBUJO_FRESCO: Duration = Duration::from_secs(4 * 60);

/// Lo que lleva uno de los dibujantes de una orden.
struct Corredor {
    dictado: Dictado,
    /// Ya falló o terminó sin dictar nada.
    caido: bool,
}

/// Una orden de dibujo en marcha.
struct EnCurso {
    id: u64,
    /// Lo que se les pide (vacío si se resolvió sin IA).
    pedido: String,
    corredores: Vec<Corredor>,
    /// El primero que dictó: el otro ya no cuenta.
    elegido: Option<usize>,
    empezo: Instant,
    senal: Instant,
    /// Para dársela al cerebro de siempre si hace falta.
    orden: (String, Option<String>, bool),
    /// Lo que pediste mientras pintaba: va después.
    despues: Vec<String>,
}

pub(super) struct Dibujante {
    /// Los dos, y el cerebro de siempre con el que se armaron.
    cerebros: Option<(Arc<dyn Cerebro>, [Arc<dyn Cerebro>; 2])>,
    escena: Vec<Figura>,
    tocada: Option<Instant>,
    curso: Option<EnCurso>,
    /// Respondió «otra» a un posible retoque: no se le vuelve a preguntar hasta el próximo dibujo.
    otra_cosa: bool,
    pintor: Sender<Pintar>,
}

impl Dibujante {
    pub(super) fn nuevo(corrida: Arc<AtomicU64>) -> Self {
        Dibujante { cerebros: None, escena: Vec::new(), tocada: None, curso: None, otra_cosa: false, pintor: hilo_pintor(corrida) }
    }

    fn fresco(&self) -> bool {
        !self.escena.is_empty() && self.tocada.is_some_and(|t| t.elapsed() < DIBUJO_FRESCO)
    }

    /// ¿Es un cambio claro a lo que acaba de dibujar?
    pub(super) fn es_retoque(&self, texto: &str) -> bool {
        self.fresco() && dibujo::retoque(texto, &self.escena).is_some()
    }

    /// Se apaga (en su hilo: cerrar un programa puede tardar).
    pub(super) fn descansar(&mut self) {
        if let Some((_, dos)) = self.cerebros.take() {
            thread::spawn(move || dos.iter().for_each(|c| c.descansar()));
        }
    }

    /// Lo que aún se puede dibujar encima (nada, si el último dibujo ya quedó atrás).
    fn debajo(&self) -> &[Figura] {
        if self.fresco() { &self.escena } else { &[] }
    }

    pub(super) fn ocupado(&self) -> bool {
        self.curso.is_some()
    }
}

// ───────────── el hilo que pinta ─────────────

enum Pintar {
    Trazos(u64, Vec<Trazo>),
    Fin(u64),
}

impl Pintar {
    fn id(&self) -> u64 {
        let (Pintar::Trazos(id, _) | Pintar::Fin(id)) = self;
        *id
    }
}

/// Pinta lo que va llegando. Mientras pega una parte se juntan las siguientes: nunca se atrasa.
fn hilo_pintor(corrida: Arc<AtomicU64>) -> Sender<Pintar> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut cola = VecDeque::new();
        loop {
            if cola.is_empty() {
                match rx.recv() {
                    Ok(p) => cola.push_back(p),
                    Err(_) => return,
                }
            }
            let id = corrida.load(Ordering::SeqCst);
            // De órdenes frenadas: ya no van.
            cola.retain(|p: &Pintar| p.id() == id);
            if cola.is_empty() {
                continue;
            }
            let vigente = || corrida.load(Ordering::SeqCst) == id;
            let r = pintar_una(id, &mut cola, &rx, &vigente);
            if vigente() {
                enviar(move |c| c.pintado(id, r));
            }
        }
    });
    tx
}

/// Una orden entera, hasta su `Fin` (o hasta que la frenen). Lo de otra orden se queda en la cola.
fn pintar_una(id: u64, cola: &mut VecDeque<Pintar>, rx: &Receiver<Pintar>, vigente: &dyn Fn() -> bool) -> Result<(), String> {
    let mut lienzo = Lienzo::abrir().map_err(|e| e.to_string())?;
    let mut hecho = Ok(());
    let mut acabo = false;
    while !acabo && hecho.is_ok() && vigente() {
        cola.extend(rx.try_iter());
        if cola.is_empty() {
            cola.extend(rx.recv_timeout(Duration::from_millis(100)));
            continue;
        }
        if cola.iter().any(|p| p.id() != id) {
            break;
        }
        let mut juntos = Vec::new();
        for p in cola.drain(..) {
            match p {
                Pintar::Trazos(_, t) => juntos.extend(t),
                Pintar::Fin(_) => acabo = true,
            }
        }
        if !juntos.is_empty() {
            hecho = lienzo.poner(&juntos).map_err(|e| e.to_string());
        }
    }
    let fijado = lienzo.terminar().map_err(|e| e.to_string());
    hecho.and(fijado)
}

// ───────────── la orden ─────────────

impl Controlador {
    /// ¿Lo que pides es un dibujo (o un cambio al que acabamos de hacer)? Entonces lo atiende el dibujante.
    pub(super) fn dibujar(&mut self, orden: &str, continuar: &Option<String>, mirar: bool) -> bool {
        let fresco = self.dibujante.fresco();
        // Si no era para dibujar, el cerebro la recibe entera, con su aviso delante.
        let entera = orden;
        let orden = orden.strip_prefix(SIGUE).map_or(orden, str::trim_start);
        let es_dibujo = dibujo::es_dibujo(orden) && orden == entera;
        if !es_dibujo && (!fresco || self.dibujante.otra_cosa || orden.starts_with('[')) {
            return false;
        }
        let id = self.corrida.fetch_add(1, Ordering::SeqCst) + 1;
        let d = &mut self.dibujante;
        // Lo simple, sin IA.
        let hecho = if let Some(f) = dibujo::suelta(orden) {
            let trazos = vec![Trazo::Pintar(f.clone())];
            if !fresco {
                d.escena.clear();
            }
            d.escena.push(f);
            Some(trazos)
        } else if let Some(nueva) = fresco.then(|| dibujo::retoque(orden, &d.escena)).flatten() {
            let trazos = dibujo::rehacer(&d.escena, &nueva);
            d.escena = nueva;
            Some(trazos)
        } else {
            None
        };
        let ahora = Instant::now();
        let pedido = if hecho.is_some() { String::new() } else { dibujo::pedido(orden, d.debajo()) };
        d.curso = Some(EnCurso {
            id,
            pedido,
            corredores: Vec::new(),
            elegido: None,
            empezo: ahora,
            senal: ahora,
            orden: (entera.to_string(), continuar.clone(), mirar),
            despues: Vec::new(),
        });
        if let Some(trazos) = hecho {
            manos::sistema::anotar("DIBUJO", &format!("«{orden}»: sin IA"));
            let _ = d.pintor.send(Pintar::Trazos(id, trazos));
            let _ = d.pintor.send(Pintar::Fin(id));
            self.mostrar_dibujando();
            return true;
        }
        if !self.cerebro_ocupado {
            self.poner_al_vigente();
        }
        if !self.salen(id) {
            self.dibujante.curso = None;
            return false;
        }
        manos::sistema::anotar("AL DIBUJANTE", orden);
        self.descanso.stop();
        true
    }

    /// Seguiste hablando con un dibujo en marcha. Si faltaba decir qué, es el resto de la frase («necesito que me dibujes» … «un
    /// paisaje nocturno»): se empieza de nuevo con la orden completa. Si no, es lo siguiente.
    pub(super) fn sigue_el_dibujo(&mut self, texto: String) -> Option<Entrada> {
        // Algo que quizá no era para ella no cambia el dibujo.
        if texto.starts_with('[') {
            return None;
        }
        let curso = self.dibujante.curso.as_mut()?;
        if curso.elegido.is_some() || !dibujo::falta_decir_que(&curso.orden.0) {
            curso.despues.push(texto);
            return None;
        }
        let (orden, continuar, mirar) = curso.orden.clone();
        let orden = format!("{} {texto}", orden.trim_end_matches(['.', '…', ' ']));
        self.soltar(0, true);
        self.soltar(1, true);
        self.dibujante.curso = None;
        if self.dibujar(&orden, &continuar, mirar) { None } else { self.pedir_al_cerebro(orden, continuar, mirar) }
    }

    /// Sale el primero y, si no empieza pronto, el segundo.
    fn salen(&mut self, id: u64) -> bool {
        if !self.sale_otro(id) {
            return false;
        }
        Timer::single_shot(SALE_EL_SEGUNDO, move || {
            con_control(move |c| {
                if c.dibujante.curso.as_ref().is_some_and(|k| k.id == id && k.elegido.is_none() && k.corredores.len() == 1) && c.sale_otro(id) {
                    manos::sistema::anotar("DIBUJANTE", "el primero no empieza: sale el segundo");
                }
            })
        });
        true
    }

    /// Le da la orden en curso al siguiente dibujante.
    fn sale_otro(&mut self, id: u64) -> bool {
        let Some(dos) = self.los_que_dibujan() else { return false };
        let dictado = Dictado::sobre(self.dibujante.debajo());
        let Some(curso) = self.dibujante.curso.as_mut() else { return false };
        let cual = curso.corredores.len();
        let Some(cerebro) = dos.get(cual).cloned() else { return false };
        curso.corredores.push(Corredor { dictado, caido: false });
        let _ = self.tareas.send(Tarea::Dictar { cerebro, id, cual, texto: curso.pedido.clone() });
        true
    }

    /// La IA de siempre (o quien la releva), dos veces, con las instrucciones de dibujante, sin manos y pensando lo justo:
    /// dentro de lo que ya está encendido, si sabe; si no, aparte.
    fn los_que_dibujan(&mut self) -> Option<[Arc<dyn Cerebro>; 2]> {
        let siempre = self.cerebro.as_ref().ok()?.clone();
        if let Some((_, dos)) = self.dibujante.cerebros.as_ref().filter(|(s, _)| Arc::ptr_eq(s, &siempre)) {
            return Some(dos.clone());
        }
        self.dibujante.descansar();
        let mut config = self.config.clone();
        config.cerebro = self.relevador.actual().clone();
        config.cerebro.esfuerzo = "low".into();
        let armar = |carpeta: &str| {
            let mut rutas = self.rutas.clone();
            rutas.manos.clear();
            rutas.cerebro = rutas.cerebro.join(carpeta);
            armar_con(&config, &rutas, dibujo::instrucciones()).ok()
        };
        let dos = [siempre.aparte().or_else(|| armar("dibujante"))?, siempre.aparte().or_else(|| armar("dibujante-2"))?];
        self.dibujante.cerebros = Some((siempre, dos.clone()));
        Some(dos)
    }

    /// Se abrió Paint: lo normal es que ahora pidas un dibujo. Los encuentra encendidos.
    pub(super) fn preparar_dibujante(&mut self) {
        for c in self.los_que_dibujan().into_iter().flatten() {
            thread::spawn(move || c.preparar());
        }
    }

    pub(super) fn del_dibujante(&mut self, id: u64, cual: usize, e: EventoCerebro) {
        // De una orden vieja o del que perdió la carrera: ya no cuenta.
        let Some(curso) = self.dibujante.curso.as_mut().filter(|c| c.id == id && c.elegido.is_none_or(|x| x == cual)) else { return };
        let Some(corredor) = curso.corredores.get_mut(cual) else { return };
        curso.senal = Instant::now();
        match e {
            EventoCerebro::Escribe(trozo) => {
                let trazos = corredor.dictado.llega(&trozo);
                self.pintar_trazos(id, cual, trazos);
            }
            EventoCerebro::Termino { respuesta, error: false, .. } => {
                // Un cerebro que no cuenta lo que va escribiendo lo entrega todo al final.
                let mut trazos = if corredor.dictado.vacio() { corredor.dictado.llega(&respuesta) } else { Vec::new() };
                let dictado = std::mem::replace(&mut corredor.dictado, Dictado::sobre(&[]));
                let otra = dictado.es_otra() || respuesta.trim().eq_ignore_ascii_case("otra");
                match dictado.termina() {
                    Some((ultimos, escena)) => {
                        trazos.extend(ultimos);
                        self.dibujante.escena = escena;
                        self.pintar_trazos(id, cual, trazos);
                        let _ = self.dibujante.pintor.send(Pintar::Fin(id));
                        self.soltar(cual, false);
                    }
                    None if otra => {
                        self.dibujante.otra_cosa = true;
                        self.soltar(cual, false);
                        self.soltar(1 - cual, true);
                        self.al_cerebro_de_siempre("no era para dibujar");
                    }
                    None => self.se_cayo(cual, "no dictó ninguna figura"),
                }
            }
            EventoCerebro::Termino { respuesta: motivo, .. } | EventoCerebro::Fallo(motivo) => self.se_cayo(cual, &motivo),
            _ => {}
        }
    }

    /// Este dibujante no pudo: si el otro sigue en la carrera, se le espera.
    fn se_cayo(&mut self, cual: usize, motivo: &str) {
        let Some(curso) = self.dibujante.curso.as_mut() else { return };
        curso.corredores[cual].caido = true;
        // Sin cupo o sin sesión, el otro tampoco podrá: dibuja la IA de reserva, y lo que llegue con el número viejo no cuenta.
        if curso.elegido.is_none() && self.cambiar_de_cerebro(motivo) {
            let id = self.corrida.fetch_add(1, Ordering::SeqCst) + 1;
            if let Some(curso) = self.dibujante.curso.as_mut() {
                curso.id = id;
                curso.corredores.clear();
                curso.senal = Instant::now();
            }
            if self.salen(id) {
                return;
            }
        }
        let Some(curso) = self.dibujante.curso.as_ref() else { return };
        if curso.elegido.is_none() && curso.corredores.iter().any(|c| !c.caido) {
            return;
        }
        self.dibujante.descansar();
        self.al_cerebro_de_siempre(motivo);
    }

    fn pintar_trazos(&mut self, id: u64, cual: usize, trazos: Vec<Trazo>) {
        if trazos.is_empty() {
            return;
        }
        if let Some(c) = self.dibujante.curso.as_mut().filter(|c| c.elegido.is_none()) {
            c.elegido = Some(cual);
            let quien = if cual == 0 { "" } else { ", del segundo" };
            manos::sistema::anotar("DIBUJO", &format!("primera figura a los {:.1} s{quien}", c.empezo.elapsed().as_secs_f32()));
            self.soltar(1 - cual, true);
            self.mostrar_dibujando();
        }
        let _ = self.dibujante.pintor.send(Pintar::Trazos(id, trazos));
    }

    /// La cápsula deja de decir «Pensando»: ya está dibujando.
    fn mostrar_dibujando(&self) {
        // En su propia vuelta: quien llama puede estar a mitad de aplicar otra entrada.
        enviar(|c| {
            if c.dibujante.ocupado() {
                c.aplicar(Entrada::Cerebro(EventoCerebro::Usa { herramienta: "mcp__manos__dibujar".into(), entrada: serde_json::json!({}) }));
            }
        });
    }

    /// Ese dibujante ya acabó con la orden (o hay que frenarlo). Cada dibujo empieza conversación: lo ya dibujado viaja
    /// con la orden.
    fn soltar(&self, cual: usize, frenar: bool) {
        let salio = self.dibujante.curso.as_ref().is_some_and(|c| cual < c.corredores.len());
        let Some((_, dos)) = self.dibujante.cerebros.as_ref().filter(|_| salio) else { return };
        if frenar {
            let _ = self.tareas.send(Tarea::Detener(dos[cual].clone()));
        }
        let _ = self.tareas.send(Tarea::Olvidar(dos[cual].clone()));
    }

    /// El dibujante no pudo (o no era para él).
    fn al_cerebro_de_siempre(&mut self, motivo: &str) {
        let Some(curso) = self.dibujante.curso.take() else { return };
        manos::sistema::anotar("DIBUJANTE", &format!("{}: sigue el cerebro de siempre", nucleo::pasos::recortar(motivo, 120)));
        let (mut orden, continuar, mirar) = curso.orden;
        for mas in curso.despues {
            orden = format!("{orden} {mas}");
        }
        if let Some(e) = self.pedir_al_cerebro(orden, continuar, mirar) {
            self.aplicar(e);
        }
    }

    /// Acabó de pintar (o no pudo).
    fn pintado(&mut self, id: u64, r: Result<(), String>) {
        let Some(curso) = self.dibujante.curso.take_if(|c| c.id == id) else { return };
        self.programar_descanso();
        let segundos = curso.empezo.elapsed().as_secs_f64();
        match r {
            Ok(()) => {
                self.dibujante.tocada = Some(Instant::now());
                self.dibujante.otra_cosa = false;
                let respuesta = t(self.sesion.idioma(), Clave::Hecho).to_string();
                manos::sistema::anotar("RESPUESTA", &format!("{respuesta} ({} figuras en {segundos:.1} s)", self.dibujante.escena.len()));
                self.aplicar(Entrada::Cerebro(EventoCerebro::Termino { respuesta, error: false, segundos, turnos: 1 }));
                if !curso.despues.is_empty() {
                    self.aplicar(Entrada::Orden { texto: curso.despues.join(" "), ahora_ms: self.ahora() });
                }
            }
            Err(motivo) => {
                self.dibujante.escena.clear();
                manos::sistema::anotar("DIBUJO", &format!("no salió: {motivo}"));
                self.aplicar(Entrada::Cerebro(EventoCerebro::Fallo(motivo)));
            }
        }
    }

    /// Frenaste, o llegó otra orden: lo que quede por pintar ya no va (el pintor mira el número de la orden).
    pub(super) fn frenar_dibujante(&mut self) {
        if self.dibujante.curso.is_some() {
            self.soltar(0, true);
            self.soltar(1, true);
            self.dibujante.curso = None;
            // No se sabe cuánto alcanzó a pintar: el próximo cambio empieza de nuevo.
            self.dibujante.escena.clear();
        }
    }

    /// Ninguno da señales: que siga el cerebro de siempre (que a su vez tiene quien lo releve).
    pub(super) fn vigilar_dibujante(&mut self) {
        let paciencia = Duration::from_millis(nucleo::relevo::paciencia_ms(self.relevador.actual(), false));
        if self.dibujante.curso.as_ref().is_some_and(|c| !c.corredores.is_empty() && c.elegido.is_none() && c.senal.elapsed() > paciencia) {
            self.soltar(0, true);
            self.soltar(1, true);
            self.dibujante.descansar();
            self.al_cerebro_de_siempre("no dio señales");
        }
    }
}
