//! Hablar, en un hilo propio y con la posibilidad de callar al instante: con Fish Audio (si lo elegiste), con la voz
//! natural de este PC (Supertonic 3, `natural`) o, si ninguna está, con las voces del sistema.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;
use nucleo::Idioma;
use crate::elegir::VozDisponible;
use crate::fish::{self, AjustesFish};
use crate::natural::{self, AjustesNatural, Natural};
use crate::so;
use crate::so::voz_del_sistema::{Estado, VozDelSistema};

type AlTerminar = Box<dyn FnOnce() + Send>;
type Avisar = Arc<dyn Fn(String) + Send + Sync>;

/// Con qué voz habla. Cada una es el respaldo de la anterior: Fish Audio (si hay clave) → la natural → la del sistema.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AjustesBoca {
    pub natural: Option<AjustesNatural>,
    pub fish: Option<AjustesFish>,
    /// Por dónde suena (el nombre de la salida); vacío = la del sistema.
    pub salida: String,
}

enum Orden {
    Hablar { texto: String, idioma: Idioma, preferida: String, al_terminar: AlTerminar },
    /// Fish Audio no pudo: lo dice la voz de este PC.
    SinFish { texto: String, idioma: Idioma, preferida: String, al_terminar: AlTerminar },
    Callar,
    /// En pausa donde va (alguien empezó a hablar) o retomada desde ahí.
    Pausar(bool),
    Ajustar(AjustesBoca),
}

pub struct Boca {
    tx: Sender<Orden>,
    avisar: Arc<Mutex<Option<Avisar>>>,
    fallo_fish: Arc<Mutex<Option<Avisar>>>,
}

/// Voces instaladas en el sistema.
pub fn voces() -> Result<Vec<VozDisponible>> {
    so::voz_del_sistema::voces()
}

impl Boca {
    pub fn nueva() -> Boca {
        let (tx, rx) = mpsc::channel::<Orden>();
        let avisar: Arc<Mutex<Option<Avisar>>> = Arc::new(Mutex::new(None));
        let fallo_fish: Arc<Mutex<Option<Avisar>>> = Arc::new(Mutex::new(None));
        let (tx_hilo, avisar_hilo, fallo_hilo) = (tx.clone(), avisar.clone(), fallo_fish.clone());
        thread::spawn(move || {
            so::preparar_hilo();
            // El último respaldo: sin ella, las demás hablan igual.
            let mut del_sistema = VozDelSistema::nueva().ok();
            let anotar = |m: String| {
                let f = avisar_hilo.lock().ok().and_then(|a| a.clone());
                if let Some(f) = f {
                    f(m);
                }
            };
            let mut ajustes = AjustesBoca::default();
            let mut natural: Option<Natural> = None;
            let mut fish_cancelar: Option<Arc<AtomicBool>> = None;
            // La pausa de Fish Audio (su hilo la mira mientras suena).
            let fish_pausa = Arc::new(AtomicBool::new(false));
            let mut en_pausa = false;
            // Lo que dice la voz del sistema: se avisa al terminar (él no lo cuenta solo).
            let mut pendiente: Option<AlTerminar> = None;
            let mut empezo = false;
            let mut limite = Instant::now();
            loop {
                let orden = rx.recv_timeout(Duration::from_millis(80));
                // Antes de decir algo nuevo (o al callar), se calla lo que esté sonando, venga de donde venga.
                if matches!(orden, Ok(Orden::Hablar { .. } | Orden::Callar)) {
                    en_pausa = false;
                    fish_pausa.store(false, Ordering::SeqCst);
                    if let Some(v) = del_sistema.as_ref() {
                        v.pausar(true);
                    }
                    if let Some(f) = pendiente.take() {
                        f();
                    }
                    if let Some(n) = natural.as_mut() {
                        n.callar();
                    }
                    if let Some(c) = fish_cancelar.take() {
                        c.store(true, Ordering::SeqCst);
                    }
                }
                let local = match orden {
                    Ok(Orden::Ajustar(nuevos)) => {
                        // Otra voz u otra velocidad con el mismo modelo: sin recargarlo.
                        let en_su_sitio = match (natural.as_mut(), nuevos.natural.as_ref(), ajustes.natural.as_ref()) {
                            (Some(n), Some(a), Some(b)) if n.viva() && a.mismo_motor(b) => {
                                n.cambiar(&a.voz, a.velocidad);
                                true
                            }
                            _ => false,
                        };
                        if !en_su_sitio && nuevos.natural != ajustes.natural {
                            natural = None;
                            if let Some(a) = nuevos.natural.as_ref().filter(|a| a.instalada()) {
                                let t = Instant::now();
                                match Natural::arrancar(a) {
                                    Ok(n) => {
                                        anotar(format!("voz natural lista ({}) en {} ms", a.voz, t.elapsed().as_millis()));
                                        natural = Some(n);
                                    }
                                    Err(e) => anotar(format!("sin voz natural: {e}")),
                                }
                            }
                        }
                        ajustes = nuevos;
                        if let Some(n) = natural.as_mut() {
                            n.poner_salida(&ajustes.salida);
                        }
                        None
                    }
                    Ok(Orden::Hablar { texto, idioma, preferida, al_terminar }) => match ajustes.fish.clone() {
                        // Fish Audio, en su hilo: el audio suena mientras llega. Si falla, lo dice la voz de este PC.
                        Some(f) => {
                            let cancelar = Arc::new(AtomicBool::new(false));
                            fish_cancelar = Some(cancelar.clone());
                            let tx = tx_hilo.clone();
                            let avisar = avisar_hilo.clone();
                            let fallo = fallo_hilo.clone();
                            let salida = ajustes.salida.clone();
                            let pausa = fish_pausa.clone();
                            thread::spawn(move || match fish::decir(&f, &texto, idioma.codigo(), &cancelar, &salida, &pausa) {
                                Ok(()) => al_terminar(),
                                Err(_) if cancelar.load(Ordering::SeqCst) => al_terminar(),
                                Err(e) => {
                                    if let Some(a) = avisar.lock().ok().and_then(|a| a.clone()) {
                                        a(format!("Fish Audio no pudo ({e}): hablo con la voz de este PC"));
                                    }
                                    if let Some(f) = fallo.lock().ok().and_then(|f| f.clone()) {
                                        f(e.to_string());
                                    }
                                    let _ = tx.send(Orden::SinFish { texto, idioma, preferida, al_terminar });
                                }
                            });
                            None
                        }
                        None => Some((texto, idioma, preferida, al_terminar)),
                    },
                    Ok(Orden::SinFish { texto, idioma, preferida, al_terminar }) => Some((texto, idioma, preferida, al_terminar)),
                    Ok(Orden::Callar) => None,
                    Ok(Orden::Pausar(si)) => {
                        if si != en_pausa {
                            en_pausa = si;
                            fish_pausa.store(si, Ordering::SeqCst);
                            if let Some(n) = natural.as_mut() {
                                n.pausar(si);
                            }
                            if let Some(v) = del_sistema.as_ref().filter(|_| pendiente.is_some()) {
                                v.pausar(si);
                            }
                        }
                        None
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        // En pausa, la voz del sistema no terminó: solo espera (y su tope se corre).
                        if en_pausa && pendiente.is_some() {
                            limite += Duration::from_millis(80);
                        } else if pendiente.is_some() {
                            let fin = match del_sistema.as_ref().map(VozDelSistema::estado) {
                                Some(Estado::Sonando) => {
                                    empezo = true;
                                    false
                                }
                                Some(Estado::Preparando) => false,
                                Some(Estado::Quieta) => empezo,
                                None => true,
                            };
                            if fin || Instant::now() > limite {
                                if let Some(f) = pendiente.take() {
                                    f();
                                }
                            }
                        }
                        None
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                let Some((texto, idioma, preferida, mut al_terminar)) = local else { continue };
                // La voz natural (si está y sabe el idioma).
                if natural.as_ref().is_some_and(|n| !n.viva()) {
                    anotar("la voz natural se cerró: vuelvo a abrirla".to_string());
                    natural = ajustes.natural.as_ref().and_then(|a| Natural::arrancar(a).ok());
                    if let Some(n) = natural.as_mut() {
                        n.poner_salida(&ajustes.salida);
                    }
                }
                if let Some(n) = natural.as_mut().filter(|_| natural::sabe(idioma.codigo())) {
                    match n.decir(&texto, idioma.codigo(), al_terminar) {
                        Ok(()) => continue,
                        Err(f) => al_terminar = f,
                    }
                }
                // La del sistema.
                match del_sistema.as_mut().map(|v| v.decir(&texto, idioma, &preferida)) {
                    Some(Ok(())) => {
                        pendiente = Some(al_terminar);
                        empezo = false;
                        // Tope generoso por si el sistema no avisa el final.
                        limite = Instant::now() + Duration::from_secs(5 + texto.chars().count() as u64 / 8);
                    }
                    _ => al_terminar(),
                }
            }
        });
        Boca { tx, avisar, fallo_fish }
    }

    /// Qué voz usar (la natural tarda ≈ 1 s en cargar: se hace en su hilo).
    pub fn ajustar(&self, ajustes: AjustesBoca) {
        let _ = self.tx.send(Orden::Ajustar(ajustes));
    }

    /// Para el registro: qué voz quedó lista o por qué se usó otra.
    pub fn al_avisar(&self, f: impl Fn(String) + Send + Sync + 'static) {
        if let Ok(mut a) = self.avisar.lock() {
            *a = Some(Arc::new(f));
        }
    }

    /// Cuando Fish Audio no puede hablar (clave, saldo, conexión): para explicarlo en los ajustes.
    pub fn al_fallar_fish(&self, f: impl Fn(String) + Send + Sync + 'static) {
        if let Ok(mut a) = self.fallo_fish.lock() {
            *a = Some(Arc::new(f));
        }
    }

    /// Dice el texto; `al_terminar` se llama cuando acaba o cuando se le manda callar.
    pub fn hablar(&self, texto: &str, idioma: Idioma, preferida: &str, al_terminar: impl FnOnce() + Send + 'static) {
        let _ = self.tx.send(Orden::Hablar {
            texto: texto.to_string(),
            idioma,
            preferida: preferida.to_string(),
            al_terminar: Box::new(al_terminar),
        });
    }

    pub fn callar(&self) {
        let _ = self.tx.send(Orden::Callar);
    }

    /// Deja la voz en suspenso donde va (alguien empezó a hablar: ¿es para ella?) o la retoma desde ahí.
    /// Callar o decir otra cosa también quita la pausa.
    pub fn pausar(&self, si: bool) {
        let _ = self.tx.send(Orden::Pausar(si));
    }
}
