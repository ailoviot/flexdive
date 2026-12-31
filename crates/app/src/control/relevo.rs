//! Si el modelo se queda sin cupo o mudo a mitad de una orden, otro de los que ya tienes la termina (quién, lo decide
//! `nucleo::relevo`; aquí solo se arma, se le pasa la orden y se anota).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Instant;

use cerebro::Cerebro;

use nucleo::config::Cerebro as Eleccion;
use nucleo::relevo::{self, Relevo};
use nucleo::{EventoCerebro, Entrada, agentes, pasos};

use super::{Controlador, Tarea, armar_cerebro, ventana};

/// Herramientas que solo miran: no hace falta contarle al que sigue que se usaron.
const SOLO_MIRAN: &[&str] = &["ver_pantalla", "leer_interfaz", "ventanas", "esperar", "medios", "read"];

/// La orden en curso, lo justo para que otro la termine.
#[derive(Default)]
pub(super) struct Relevador {
    relevo: Relevo,
    /// Quién piensa ahora (el tuyo, o el que lo releva).
    actual: Eleccion,
    orden: String,
    mirar: bool,
    hechas: Vec<String>,
    /// Ya dijo o hizo algo en esta orden.
    empezada: bool,
    /// Quien seguiría si el de ahora falla, ya encendido: cambiar no espera su arranque (Gemini tardó 12 s el 26-12).
    reserva: Option<(Eleccion, Arc<dyn Cerebro>)>,
    /// Claude está en este PC pero su sesión venció: no se le pasa nada hasta que entres.
    claude_sin_sesion: Arc<AtomicBool>,
}

impl Relevador {
    /// Se armó el cerebro que elegiste: nadie releva a nadie.
    pub(super) fn reiniciar(&mut self, elegido: &Eleccion) {
        self.soltar_reserva();
        let claude_sin_sesion = self.claude_sin_sesion.clone();
        *self = Relevador { actual: elegido.clone(), claude_sin_sesion, ..Relevador::default() };
    }

    /// Quién piensa ahora.
    pub(super) fn actual(&self) -> &Eleccion {
        &self.actual
    }

    /// Ni dijo ni usó nada en esta orden.
    pub(super) fn no_hizo_nada(&self) -> bool {
        !self.empezada
    }

    /// Apaga al de reserva (en su hilo: cerrar un programa puede tardar).
    pub(super) fn soltar_reserva(&mut self) {
        if let Some((_, c)) = self.reserva.take() {
            thread::spawn(move || c.descansar());
        }
    }

    pub(super) fn empieza(&mut self, orden: &str, mirar: bool) {
        self.orden = orden.to_string();
        self.mirar = mirar;
        self.hechas.clear();
        self.empezada = false;
    }

    /// Lo que dices a mitad de la tarea también es parte de la orden.
    pub(super) fn agrega(&mut self, texto: &str) {
        self.orden.push('\n');
        self.orden.push_str(texto);
    }

    /// Apunta lo que se va haciendo.
    pub(super) fn anota(&mut self, e: &EventoCerebro) {
        self.empezada |= matches!(e, EventoCerebro::Dice(_) | EventoCerebro::Usa { .. } | EventoCerebro::Resultado { .. });
        match e {
            EventoCerebro::Usa { herramienta, entrada } => {
                let corto = pasos::nombre_corto(herramienta);
                if !SOLO_MIRAN.contains(&corto) {
                    self.hechas.push(format!("{corto} {}", pasos::recortar(&entrada.to_string(), 200)));
                }
            }
            EventoCerebro::Resultado { error: true, texto } => {
                if let Some(h) = self.hechas.last_mut() {
                    h.push_str(&format!(" (falló: {})", pasos::recortar(texto, 120)));
                }
            }
            _ => {}
        }
    }
}

/// Lo que se puede usar sin pagar por uso y ya está en este PC.
fn disponibles(c: &Controlador) -> Vec<&'static str> {
    let mut v: Vec<&'static str> = agentes::AGENTES
        .iter()
        .map(|a| a.id)
        .filter(|id| match *id {
            agentes::CLAUDE => !c.relevador.claude_sin_sesion.load(Ordering::SeqCst) && crate::agentes::claude(&c.rutas.agentes, &c.config.cerebro.ejecutable).is_some(),
            id => crate::agentes::instalado(&c.rutas.agentes, id).is_some(),
        })
        .collect();
    if crate::agentes::opencode(&c.rutas.agentes).is_some() {
        v.push("opencode");
    }
    v
}

impl Controlador {
    /// Mira, sin esperar, si Claude tiene la sesión abierta (ver `claude_sin_sesion`).
    pub(super) fn mirar_sesion_de_claude(&self) {
        let Some(programa) = crate::agentes::claude(&self.rutas.agentes, &self.config.cerebro.ejecutable) else { return };
        let sin_sesion = self.relevador.claude_sin_sesion.clone();
        thread::spawn(move || {
            let vencida = cerebro::claude_code::sesion_iniciada(&programa) == Some(false);
            sin_sesion.store(vencida, Ordering::SeqCst);
            if vencida {
                super::enviar(Controlador::cambiar_reserva_sin_sesion);
            }
        });
    }

    /// La reserva se enciende al arrancar, antes de saber si Claude tiene sesión: si era él y no la tiene, el siguiente.
    fn cambiar_reserva_sin_sesion(&mut self) {
        if self.relevador.reserva.as_ref().is_some_and(|(q, _)| q.tipo == agentes::CLAUDE) {
            self.relevador.soltar_reserva();
            self.preparar_reserva();
        }
    }

    /// Con un modelo gratis, que es el que más falla, enciende de una vez al que seguiría. No le pide nada: no gasta cupo.
    pub(super) fn preparar_reserva(&mut self) {
        let r = &self.relevador;
        if r.reserva.is_some() || r.actual != self.config.cerebro || r.actual.tipo.trim() != "opencode" {
            return;
        }
        let ahora = self.ahora();
        let mut sin_el = r.relevo.clone();
        sin_el.agotar(&r.actual, ahora);
        let Some(quien) = sin_el.vigente(&self.config.cerebro, &disponibles(self), ahora) else { return };
        let mut config = self.config.clone();
        config.cerebro = quien.clone();
        if let Ok(c) = armar_cerebro(&config, &self.rutas) {
            let nombre = relevo::nombre(&quien);
            self.relevador.reserva = Some((quien, c.clone()));
            thread::spawn(move || {
                let t = Instant::now();
                c.preparar();
                manos::sistema::anotar("RESERVA", &format!("{nombre} encendido por si hace falta ({:.1} s)", t.elapsed().as_secs_f32()));
            });
        }
    }

    /// Antes de cada orden: el tuyo si ya descansó; si no, quien lo releva.
    pub(super) fn poner_al_vigente(&mut self) {
        let ahora = self.ahora();
        let elegido = &self.config.cerebro;
        // Lo normal: está el tuyo y puede.
        if self.relevador.actual == *elegido && !self.relevador.relevo.descansa(elegido, ahora) {
            return;
        }
        if let Some(v) = self.relevador.relevo.vigente(elegido, &disponibles(self), ahora) {
            self.poner_relevo(v);
        }
    }

    /// Cambia quién piensa (sin tocar tu configuración). `false`: no se pudo armar.
    fn poner_relevo(&mut self, quien: Eleccion) -> bool {
        if quien == self.relevador.actual {
            return true;
        }
        let mut config = self.config.clone();
        config.cerebro = quien.clone();
        let listo = self.relevador.reserva.take_if(|(q, _)| *q == quien).map(|(_, c)| c);
        match listo.map_or_else(|| armar_cerebro(&config, &self.rutas), Ok) {
            Ok(nuevo) => {
                manos::sistema::anotar(
                    "RELEVO",
                    &format!("{} → {} ({})", relevo::nombre(&self.relevador.actual), relevo::nombre(&quien), nucleo::ajustes::modelo_vigente(&quien)),
                );
                let viejo = std::mem::replace(&mut self.cerebro, Ok(nuevo));
                if let Ok(v) = viejo {
                    let _ = self.tareas.send(Tarea::Descansar(v));
                }
                self.relevador.actual = quien;
                self.conversacion_viva = false;
                true
            }
            Err(e) => {
                manos::sistema::anotar("RELEVO", &format!("no pude armar {}: {e}", relevo::nombre(&quien)));
                false
            }
        }
    }

    /// El cerebro falló con `motivo`. `true`: otro sigue con la orden y ese fallo no se cuenta.
    pub(super) fn relevar(&mut self, motivo: &str) -> bool {
        let sin_cupo = relevo::es_cupo_agotado(motivo);
        let sin_sesion = !sin_cupo && cerebro::acp_traductor::falta_sesion(motivo);
        // Quien releva puede no servir (sin sesión iniciada, sin instalar bien): si falla sin haber hecho nada, el siguiente.
        let no_sirve = self.relevador.actual != self.config.cerebro && self.relevador.hechas.is_empty();
        if !sin_cupo && !sin_sesion && !no_sirve {
            return false;
        }
        manos::sistema::anotar(if sin_sesion { "SIN SESIÓN" } else { "SIN CUPO" }, &format!("{}: {}", relevo::nombre(&self.relevador.actual), pasos::recortar(motivo, 160)));
        if sin_sesion && self.relevador.actual.tipo == agentes::CLAUDE {
            self.relevador.claude_sin_sesion.store(true, Ordering::SeqCst);
        }
        let sigue = self.pasar_a_otro(sin_cupo);
        if !sigue && sin_sesion {
            // Nadie más puede: la sección IA de los ajustes, con el botón para entrar con tu cuenta.
            super::enviar(|c| c.abrir_ajustes_en(super::PESTANA_IA));
        }
        sigue
    }

    /// Sin cupo o sin sesión, y todavía sin nada hecho: pone a otro, que quien llama le dé la orden. `false`: no era eso o
    /// no hay otro.
    pub(super) fn cambiar_de_cerebro(&mut self, motivo: &str) -> bool {
        let sin_cupo = relevo::es_cupo_agotado(motivo);
        if !sin_cupo && !cerebro::acp_traductor::falta_sesion(motivo) {
            return false;
        }
        let ahora = self.ahora();
        let de = relevo::nombre(&self.relevador.actual);
        manos::sistema::anotar(if sin_cupo { "SIN CUPO" } else { "SIN SESIÓN" }, &format!("{de}: {}", pasos::recortar(motivo, 160)));
        self.relevador.relevo.agotar(&self.relevador.actual, ahora);
        let hay = disponibles(self);
        while let Some(quien) = self.relevador.relevo.vigente(&self.config.cerebro, &hay, ahora) {
            if self.poner_relevo(quien.clone()) {
                super::enviar(move |c| c.aplicar(Entrada::Relevo { de, a: relevo::nombre(&quien), sin_cupo }));
                return true;
            }
            self.relevador.relevo.agotar(&quien, ahora);
        }
        false
    }

    /// Lleva demasiado callado: si hay otro que pueda, la orden pasa a él ya; si no, se le sigue esperando. `callado` es
    /// desde su última señal.
    pub(super) fn relevar_al_mudo(&mut self, callado: std::time::Duration) -> bool {
        let r = &self.relevador;
        if callado.as_millis() < relevo::paciencia_ms(&r.actual, r.empezada) as u128 || self.sesion.ya_respondio() {
            return false;
        }
        let ahora = self.ahora();
        let mut prueba = r.relevo.clone();
        prueba.agotar(&r.actual, ahora);
        if prueba.vigente(&self.config.cerebro, &disponibles(self), ahora).is_none() {
            return false;
        }
        manos::sistema::anotar("MUDO", &format!("{} lleva {} s sin contestar: sigue otro", relevo::nombre(&self.relevador.actual), callado.as_secs()));
        // Lo que aún conteste ya no cuenta, y su proceso se frena antes de que siga el otro.
        self.corrida.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if let Ok(c) = &self.cerebro {
            let _ = self.tareas.send(Tarea::Detener(c.clone()));
        }
        self.relevar_y_descansar(false, relevo::DESCANSO_MUDO_MS)
    }

    /// El de ahora descansa y el siguiente termina la orden. `false`: no quedó ninguno.
    fn pasar_a_otro(&mut self, sin_cupo: bool) -> bool {
        self.relevar_y_descansar(sin_cupo, relevo::DESCANSO_MS)
    }

    fn relevar_y_descansar(&mut self, sin_cupo: bool, descanso_ms: u64) -> bool {
        let ahora = self.ahora();
        let de = relevo::nombre(&self.relevador.actual);
        self.relevador.relevo.descansar(&self.relevador.actual, ahora, descanso_ms);
        // La orden ya se cumplió y se contestó: solo queda cambiar para la próxima.
        if self.sesion.ya_respondio() {
            return false;
        }
        let hay = disponibles(self);
        while let Some(quien) = self.relevador.relevo.vigente(&self.config.cerebro, &hay, ahora) {
            if !self.poner_relevo(quien.clone()) {
                self.relevador.relevo.agotar(&quien, ahora);
                continue;
            }
            let Ok(cerebro) = self.cerebro.clone() else { return false };
            let texto = relevo::retomar(&self.relevador.orden, &self.relevador.hechas);
            // Con algo ya hecho, lo primero es ver cómo quedó.
            let mirar = self.relevador.mirar || !self.relevador.hechas.is_empty();
            self.relevador.empezada = false;
            let id = self.corrida.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
            self.cerebro_ocupado = true;
            self.conversacion_viva = true;
            self.ultima_senal = Some((Instant::now(), false));
            self.descanso.stop();
            ventana::oculta_en_capturas(&self.ui, true);
            let _ = self.tareas.send(Tarea::Pedir { cerebro, id, texto, mirar });
            self.aplicar(Entrada::Relevo { de, a: relevo::nombre(&quien), sin_cupo });
            return true;
        }
        false
    }
}
