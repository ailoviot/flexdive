//! «Tu suscripción» en la pestaña IA: Claude, ChatGPT (con Codex), Gemini (con Antigravity), Copilot, Grok…
//! Elegir uno lo deja pensando al momento; si falta instalarlo o entrar con tu cuenta, lo dice y un botón lo hace:
//! - «Instalar» baja la última versión del registro oficial de ACP a `datos\agentes` (ver `crate::agentes`);
//! - «Iniciar sesión» da el enlace de la página de su empresa y espera el código que te da: al copiarlo allí se usa
//!   solo (o lo pegas); luego revisa que ya funcione y trae sus modelos.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use nucleo::agentes::{self, AGENTES, Agente, CLAUDE};
use nucleo::ajustes;
use nucleo::modelos::Modelo;
use plataforma::portapapeles;
use slint::{ComponentHandle, SharedString};

use super::{Controlador, con_control, enviar};
use crate::Preferencias;
use crate::agentes::{Fallo, Paso};

/// Cómo está el agente elegido (ver `estado-agente` en `preferencias.slint`).
mod estado {
    pub const REVISANDO: i32 = 1;
    pub const LISTO: i32 = 2;
    pub const FALTA_INSTALAR: i32 = 3;
    pub const INSTALANDO: i32 = 4;
    pub const FALTA_SESION: i32 = 5;
    pub const ENTRANDO: i32 = 6;
    pub const FALLO: i32 = 7;
    pub const SIN_NODE: i32 = 8;
    /// Esperando el código: el enlace para entrar está en `enlace-agente`.
    pub const CODIGO: i32 = 9;
    /// El código no sirvió (de otro intento o vencido): el botón pide otro.
    pub const CODIGO_MALO: i32 = 10;
}

/// Cuántas suscripciones van en la primera fila del panel (las demás, en la segunda).
const PRIMERA_FILA: usize = 4;
/// Lo más que se espera a que entres con tu cuenta en el navegador.
const ENTRAR: Duration = Duration::from_secs(5 * 60);
const NODE: &str = "https://nodejs.org/";

/// El agente que se está instalando o con el que estás entrando (no se repite mientras tanto).
static OCUPADO: Mutex<Option<&'static str>> = Mutex::new(None);
/// Cada revisión renueva este número: lo que llegue de una revisión anterior (otro agente) no cuenta.
static REVISION: AtomicU64 = AtomicU64::new(0);
/// Entrando con código: de qué agente, el programa que espera el código y el enlace.
static ENTRADA: Mutex<Option<(&'static str, cerebro::acp::EntradaConCodigo, String)>> = Mutex::new(None);
/// Lo que se espera a que el agente dé el enlace y, con el código, a que termine de entrar.
const DAR_ENLACE: Duration = Duration::from_secs(30);
const CON_CODIGO: Duration = Duration::from_secs(90);

/// ¿Espera el código de este agente?
fn esperando(id: &str) -> bool {
    ENTRADA.lock().ok().is_some_and(|e| e.as_ref().is_some_and(|(i, ..)| *i == id))
}

/// Mientras espera tu código, nota si copias algo nuevo (sin abrir el portapapeles hasta que cambia) y se lo pasa a
/// `codigo_copiado`. Solo durante la espera y solo lo copiado después de dar el enlace: lo de antes no cuenta.
fn vigilar_portapapeles(id: &'static str, enlace: String) {
    let mut visto = portapapeles::cambios();
    thread::spawn(move || {
        let fin = std::time::Instant::now() + ENTRAR;
        while std::time::Instant::now() < fin && esperando(id) {
            thread::sleep(Duration::from_millis(400));
            let ahora = portapapeles::cambios();
            if ahora != visto {
                visto = ahora;
                let enlace = enlace.clone();
                enviar(move |c| c.codigo_copiado(id, &enlace));
            }
        }
    });
}

/// Suelta la entrada con código en curso (su programa se cierra).
fn soltar_entrada() {
    if let Ok(mut e) = ENTRADA.lock() {
        *e = None;
    }
}

/// Agentes ya revisados en esta sesión con su resultado (no se arranca uno cada vez que abres la pestaña).
static REVISADOS: Mutex<Vec<(&'static str, i32, String)>> = Mutex::new(Vec::new());

/// Aparta el turno para instalar o entrar (de a uno). `false` si ya hay otro en ello.
pub(super) fn ocupar(id: &'static str) -> bool {
    match OCUPADO.lock() {
        Ok(mut o) if o.is_none() => {
            *o = Some(id);
            true
        }
        _ => false,
    }
}

/// Cómo se cuenta en la pestaña el avance de una instalación: «12 / 80 MB» o «40 s».
pub(super) fn detalle_de(paso: &Paso) -> String {
    match paso {
        Paso::Registro | Paso::Verificando | Paso::Descomprimiendo => String::new(),
        Paso::Descargando { megas, total: Some(t) } => format!("{megas:.0} / {t:.0} MB"),
        Paso::Descargando { megas, total: None } => format!("{megas:.0} MB"),
        Paso::Npm { segundos } => format!("{segundos} s"),
    }
}

pub(super) fn ocupado() -> Option<&'static str> {
    OCUPADO.lock().ok().and_then(|o| *o)
}

pub(super) fn soltar() {
    if let Ok(mut o) = OCUPADO.lock() {
        *o = None;
    }
}

fn recordar(id: &'static str, estado: i32, detalle: &str) {
    if let Ok(mut r) = REVISADOS.lock() {
        r.retain(|(i, ..)| *i != id);
        r.push((id, estado, detalle.to_string()));
    }
}

fn olvidar(id: &str) {
    if let Ok(mut r) = REVISADOS.lock() {
        r.retain(|(i, ..)| *i != id);
    }
}

impl Controlador {
    pub(super) fn conectar_suscripcion(&self) {
        let p = self.ajustes_ui.global::<Preferencias>();
        p.on_elegir_suscripcion(|i| con_control(move |c| c.elegir_suscripcion(i)));
        p.on_accion_agente(|| con_control(|c| c.accion_agente()));
        p.on_pagina_agente(|| con_control(|c| c.pagina_agente()));
        p.on_abrir_enlace_agente(|| con_control(|c| c.abrir_enlace_agente()));
        p.on_copiar_enlace_agente(|| con_control(|c| c.copiar_enlace_agente()));
        p.on_pegar_codigo_agente(|| con_control(|c| c.pegar_codigo_agente()));
        p.on_enviar_codigo_agente(|t| {
            let t = t.to_string();
            con_control(move |c| c.enviar_codigo_agente(t))
        });
    }

    fn agente_elegido(&self) -> &'static Agente {
        agentes::buscar(ajustes::suscripcion(&self.config.cerebro)).unwrap_or(&AGENTES[0])
    }

    /// Las suscripciones del panel, la elegida y cómo está (revisándola si hace falta).
    pub(super) fn llenar_suscripcion(&self) {
        let p = self.prefs();
        let nombres: Vec<SharedString> = AGENTES.iter().map(|a| agentes::etiqueta(a).into()).collect();
        let fila = |v: &[SharedString]| -> slint::ModelRc<SharedString> { std::rc::Rc::new(slint::VecModel::from(v.to_vec())).into() };
        p.set_suscripciones_1(fila(&nombres[..PRIMERA_FILA]));
        p.set_suscripciones_2(fila(&nombres[PRIMERA_FILA..]));
        let a = self.agente_elegido();
        p.set_suscripcion(agentes::indice(a.id) as i32);
        p.set_empresa_agente(a.empresa.into());
        p.set_herramienta_agente(a.herramienta.into());
        p.set_planes_agente(a.planes.into());
        self.revisar_agente(false);
    }

    fn poner_estado(&self, estado: i32, detalle: &str) {
        let p = self.prefs();
        p.set_estado_agente(estado);
        p.set_detalle_agente(detalle.into());
    }

    /// Claude: si está su programa y su sesión sigue abierta (el 24-12 había vencido y aquí decía «Listo»).
    fn revisar_claude(&self, n: u64) {
        let Some(programa) = crate::agentes::claude(&self.rutas.agentes, &self.config.cerebro.ejecutable) else {
            self.poner_estado(estado::FALTA_INSTALAR, "");
            return;
        };
        self.poner_estado(estado::REVISANDO, "");
        thread::spawn(move || {
            let falta = cerebro::claude_code::sesion_iniciada(&programa) == Some(false);
            enviar(move |c| {
                if falta {
                    manos::sistema::anotar("AJUSTES", "claude-code: falta iniciar sesión");
                }
                if REVISION.load(Ordering::SeqCst) == n && c.agente_elegido().id == CLAUDE {
                    c.poner_estado(if falta { estado::FALTA_SESION } else { estado::LISTO }, "");
                }
            });
        });
    }

    /// ¿Está listo el agente elegido? Claude: `revisar_claude`. Los demás: si está instalado y, arrancándolo
    /// aparte, si abre sesión (o si falta entrar con tu cuenta). `de_nuevo` repite la revisión aunque ya se hizo.
    pub(super) fn revisar_agente(&self, de_nuevo: bool) {
        let a = self.agente_elegido();
        let n = REVISION.fetch_add(1, Ordering::SeqCst) + 1;
        if ocupado() == Some(a.id) {
            return;
        }
        // Esperando tu código: se sigue mostrando el enlace y el campo.
        if let Some(enlace) = ENTRADA.lock().ok().and_then(|e| e.as_ref().filter(|(i, ..)| *i == a.id).map(|(.., l)| l.clone())) {
            self.prefs().set_enlace_agente(enlace.into());
            self.poner_estado(estado::CODIGO, "");
            return;
        }
        if a.id == CLAUDE {
            self.revisar_claude(n);
            return;
        }
        let Some(instalado) = crate::agentes::instalado(&self.rutas.agentes, a.id) else {
            olvidar(a.id);
            self.poner_estado(estado::FALTA_INSTALAR, "");
            return;
        };
        if !de_nuevo {
            let ya = REVISADOS.lock().ok().and_then(|r| r.iter().find(|(i, ..)| *i == a.id).map(|(_, e, d)| (*e, d.clone())));
            if let Some((e, d)) = ya {
                self.poner_estado(e, &d);
                return;
            }
        }
        let ajustes = match super::ajustes_de_agente(&self.config, &self.rutas, a.id, false) {
            Ok(x) => x,
            Err(e) => {
                self.poner_estado(estado::FALLO, &e);
                return;
            }
        };
        self.poner_estado(estado::REVISANDO, "");
        let id = a.id;
        let version = instalado.version;
        thread::spawn(move || {
            let r = cerebro::acp::Acp::nuevo(ajustes).comprobar();
            enviar(move |c| {
                let (e, detalle) = match r {
                    Ok((lista, actual)) => {
                        manos::sistema::anotar("AJUSTES", &format!("{id} {version}: listo, {} modelos (por defecto «{actual}»)", lista.len()));
                        c.recibir_modelos_de_agente(id, lista, actual);
                        (estado::LISTO, String::new())
                    }
                    Err(e) => {
                        let motivo = format!("{e:#}");
                        manos::sistema::anotar("AJUSTES", &format!("{id} {version}: {motivo}"));
                        let corto: String = motivo.chars().take(160).collect();
                        if cerebro::acp_traductor::falta_sesion(&motivo) { (estado::FALTA_SESION, String::new()) } else { (estado::FALLO, corto) }
                    }
                };
                recordar(id, e, &detalle);
                // Si mientras tanto elegiste otro, el resultado queda guardado pero no se muestra.
                if REVISION.load(Ordering::SeqCst) == n && c.agente_elegido().id == id {
                    c.poner_estado(e, &detalle);
                }
            });
        });
    }

    /// Los modelos que ofreció el agente al revisarlo: van a la lista de la pestaña, y su modelo por defecto es el
    /// de «Automático».
    fn recibir_modelos_de_agente(&mut self, id: &'static str, lista: Vec<(String, String)>, actual: String) {
        let modelos: Vec<Modelo> = lista.into_iter().map(|(id, nombre)| Modelo { id, nombre, ..Default::default() }).collect();
        if !modelos.is_empty() {
            super::ia::poner_catalogo(id.to_string(), modelos);
        }
        if !actual.is_empty() && self.config.cerebro.recomendados.get(id) != Some(&actual) {
            self.config.cerebro.recomendados.insert(id.to_string(), actual);
            self.guardar_config();
        }
        if ajustes::origen(&self.config.cerebro) == id {
            self.poner_lista();
        }
    }

    fn elegir_suscripcion(&mut self, i: i32) {
        let Some(a) = AGENTES.get(i.max(0) as usize) else { return };
        let c = &mut self.config.cerebro;
        if c.tipo.trim() == a.id && c.suscripcion == a.id {
            return;
        }
        c.suscripcion = a.id.to_string();
        c.tipo = a.id.to_string();
        soltar_entrada();
        self.aplicar_cerebro(&format!("quién piensa: {} ({})", a.nombre, a.id));
        self.llenar_ia();
    }

    /// El botón del agente: instalar, entrar con tu cuenta, reintentar o bajar Node.js, según cómo esté.
    fn accion_agente(&mut self) {
        let a = self.agente_elegido();
        if ocupado().is_some() {
            return;
        }
        match self.prefs().get_estado_agente() {
            estado::SIN_NODE => {
                manos::sistema::abrir_pagina(NODE);
            }
            estado::FALTA_SESION | estado::CODIGO_MALO => self.entrar_agente(a),
            _ if self.falta_agente(a) => self.instalar_agente(a),
            _ => self.revisar_agente(true),
        }
    }

    fn falta_agente(&self, a: &Agente) -> bool {
        let base = &self.rutas.agentes;
        if a.id == CLAUDE { crate::agentes::claude(base, &self.config.cerebro.ejecutable).is_none() } else { crate::agentes::instalado(base, a.id).is_none() }
    }

    fn instalar_agente(&mut self, a: &'static Agente) {
        if !ocupar(a.id) {
            return;
        }
        manos::sistema::anotar("AJUSTES", &format!("instalando {} ({})", a.herramienta, a.id));
        self.poner_estado(estado::INSTALANDO, "");
        let base = self.rutas.agentes.clone();
        let id = a.id;
        thread::spawn(move || {
            let avance = move |paso: Paso| {
                enviar(move |c| {
                    if c.agente_elegido().id != id {
                        return;
                    }
                    c.poner_estado(estado::INSTALANDO, &detalle_de(&paso));
                });
            };
            let r = crate::agentes::instalar(&base, id, &avance);
            enviar(move |c| {
                soltar();
                olvidar(id);
                match r {
                    Ok(i) => {
                        manos::sistema::anotar("AJUSTES", &format!("{id} {} instalado en {}", i.version, i.programa));
                        // El cerebro se arma de nuevo con el programa ya instalado.
                        if ajustes::origen(&c.config.cerebro) == id {
                            c.cambiar_cerebro();
                        }
                        c.revisar_agente(true);
                    }
                    Err(Fallo::SinNode) => {
                        manos::sistema::anotar("AJUSTES", &format!("{id}: hace falta Node.js"));
                        if c.agente_elegido().id == id {
                            c.poner_estado(estado::SIN_NODE, "");
                        }
                    }
                    Err(Fallo::Otro(e)) => {
                        manos::sistema::anotar("AJUSTES", &format!("{id}: no se pudo instalar: {e}"));
                        if c.agente_elegido().id == id {
                            let corto: String = e.chars().take(160).collect();
                            c.poner_estado(estado::FALLO, &corto);
                        }
                    }
                }
            });
        });
    }

    fn entrar_agente(&mut self, a: &'static Agente) {
        // Claude tiene su propio programa; los demás hablan ACP.
        let claude = (a.id == CLAUDE).then(|| crate::agentes::claude(&self.rutas.agentes, &self.config.cerebro.ejecutable)).flatten();
        let ajustes = match &claude {
            Some(_) => None,
            None => match super::ajustes_de_agente(&self.config, &self.rutas, a.id, false) {
                Ok(x) => Some(x),
                Err(e) => {
                    self.poner_estado(estado::FALLO, &e);
                    return;
                }
            },
        };
        if !ocupar(a.id) {
            return;
        }
        manos::sistema::anotar("AJUSTES", &format!("entrando con tu cuenta de {} ({})", a.empresa, a.id));
        soltar_entrada();
        // Tocaste el botón: flexDive está al frente y le cede el frente al navegador que abrirá el agente. Sin esto,
        // Windows deja la página de entrada detrás de tus ventanas y parece que no se abrió (21-12, con Antigravity).
        plataforma::abrir::ceder_el_frente();
        self.poner_estado(estado::REVISANDO, "");
        let id = a.id;
        let metodo = Some(a.metodo).filter(|m| !m.is_empty());
        thread::spawn(move || {
            let acp = ajustes.map(cerebro::acp::Acp::nuevo);
            let con_codigo = match (&claude, &acp) {
                (Some(programa), _) => cerebro::claude_code::entrar_con_codigo(programa).map(Some),
                (_, Some(acp)) => acp.entrar_con_codigo(),
                _ => Ok(None),
            };
            // Lo primero, entrar con enlace y código dentro de flexDive (no depende de que el navegador muestre la
            // pestaña que abre el agente: el 21-12 nunca apareció). Si el agente no lo ofrece, él abre el navegador.
            match con_codigo {
                Ok(Some(mut entrada)) => {
                    let r = entrada.enlace(DAR_ENLACE);
                    enviar(move |c| {
                        soltar();
                        match r {
                            Ok(enlace) => {
                                manos::sistema::anotar("AJUSTES", &format!("{id}: enlace para entrar listo; espero tu código"));
                                if let Ok(mut e) = ENTRADA.lock() {
                                    *e = Some((id, entrada, enlace.clone()));
                                }
                                vigilar_portapapeles(id, enlace.clone());
                                if c.agente_elegido().id == id {
                                    let p = c.prefs();
                                    p.set_enlace_agente(enlace.into());
                                    p.set_enlace_copiado(false);
                                    p.set_codigo_agente("".into());
                                    c.poner_estado(estado::CODIGO, "");
                                }
                            }
                            Err(e) => {
                                let motivo = format!("{e:#}");
                                manos::sistema::anotar("AJUSTES", &format!("{id}: {motivo}"));
                                if c.agente_elegido().id == id {
                                    let corto: String = motivo.chars().take(160).collect();
                                    c.poner_estado(estado::FALLO, &corto);
                                }
                            }
                        }
                    });
                    return;
                }
                Ok(None) => enviar(move |c| {
                    if c.agente_elegido().id == id {
                        c.poner_estado(estado::ENTRANDO, "");
                    }
                }),
                Err(e) => manos::sistema::anotar("AJUSTES", &format!("{id}: sin entrada con código ({e:#}); pruebo con el navegador")),
            }
            let r = acp.map_or_else(|| Err("no pude arrancar Claude Code".to_string()), |a| a.iniciar_sesion(metodo, ENTRAR).map_err(|e| format!("{e:#}")));
            enviar(move |c| {
                soltar();
                olvidar(id);
                match r {
                    Ok(()) => {
                        manos::sistema::anotar("AJUSTES", &format!("{id}: sesión iniciada"));
                        if ajustes::origen(&c.config.cerebro) == id {
                            c.cambiar_cerebro();
                        }
                        c.revisar_agente(true);
                    }
                    Err(motivo) => {
                        manos::sistema::anotar("AJUSTES", &format!("{id}: no se pudo entrar: {motivo}"));
                        if c.agente_elegido().id == id {
                            let corto: String = motivo.chars().take(160).collect();
                            c.poner_estado(estado::FALLO, &corto);
                        }
                    }
                }
            });
        });
    }

    /// «Abrir la página»: el enlace para entrar, en tu navegador (flexDive está al frente: la página sale delante).
    fn abrir_enlace_agente(&mut self) {
        let enlace = self.prefs().get_enlace_agente().to_string();
        if !enlace.is_empty() {
            manos::sistema::abrir_pagina(&enlace);
        }
    }

    /// «Copiar enlace»: para pegarlo en el navegador que tengas delante.
    fn copiar_enlace_agente(&mut self) {
        let p = self.prefs();
        let enlace = p.get_enlace_agente().to_string();
        p.set_enlace_copiado(!enlace.is_empty() && portapapeles::poner(&enlace));
    }

    /// «Pegar»: lo copiado va al campo y se usa al momento.
    fn pegar_codigo_agente(&mut self) {
        if let Some(t) = portapapeles::texto().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) {
            self.prefs().set_codigo_agente(t.as_str().into());
            self.enviar_codigo_agente(t);
        }
    }

    /// Copiaste algo mientras esperaba tu código: si lo parece (y no es el enlace que te di), entra con él. El código
    /// no va al registro.
    fn codigo_copiado(&mut self, id: &'static str, enlace: &str) {
        if self.agente_elegido().id != id || !esperando(id) {
            return;
        }
        let Some(t) = portapapeles::texto().map(|t| t.trim().to_string()) else { return };
        if t == enlace.trim() || !cerebro::acp_traductor::parece_codigo(&t) {
            return;
        }
        manos::sistema::anotar("AJUSTES", &format!("{id}: copiaste el código; lo uso"));
        self.prefs().set_codigo_agente(t.as_str().into());
        self.enviar_codigo_agente(t);
    }

    /// El código (o la dirección de la página a la que llegaste) va al agente, que termina de entrar.
    fn enviar_codigo_agente(&mut self, codigo: String) {
        let codigo = codigo.trim().to_string();
        if codigo.is_empty() {
            return;
        }
        let id = self.agente_elegido().id;
        let Some((_, entrada, _)) = ENTRADA.lock().ok().and_then(|mut e| e.take_if(|(i, ..)| *i == id)) else { return };
        manos::sistema::anotar("AJUSTES", &format!("{id}: código recibido, entrando"));
        self.poner_estado(estado::REVISANDO, "");
        thread::spawn(move || {
            let r = entrada.terminar(&codigo, CON_CODIGO);
            enviar(move |c| {
                olvidar(id);
                match r {
                    Ok(()) => {
                        manos::sistema::anotar("AJUSTES", &format!("{id}: sesión iniciada"));
                        c.prefs().set_codigo_agente("".into());
                        c.mirar_sesion_de_claude();
                        if ajustes::origen(&c.config.cerebro) == id {
                            c.cambiar_cerebro();
                        }
                        c.revisar_agente(true);
                    }
                    Err(e) => {
                        let motivo = format!("{e:#}");
                        manos::sistema::anotar("AJUSTES", &format!("{id}: no se pudo entrar: {motivo}"));
                        if c.agente_elegido().id == id {
                            c.prefs().set_codigo_agente("".into());
                            if cerebro::acp_traductor::codigo_rechazado(&motivo) {
                                c.poner_estado(estado::CODIGO_MALO, "");
                            } else {
                                let corto: String = motivo.chars().take(160).collect();
                                c.poner_estado(estado::FALLO, &corto);
                            }
                        }
                    }
                }
            });
        });
    }

    fn pagina_agente(&mut self) {
        let a = self.agente_elegido();
        manos::sistema::abrir_pagina(a.pagina);
    }
}
