//! El instalador ligero no trae los oídos: se bajan solos, el de tu idioma. Mientras tanto flexDive
//! habla y se le escribe; en cuanto puede oír, lo dice.

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use nucleo::oidos::{self as catalogo, Oido};
use nucleo::textos::{Clave, con, t};
use plataforma::red::Corte;
use slint::ComponentHandle;

use super::{Controlador, Quien, enviar};
use crate::{Preferencias, actualizador, oidos};

/// Tras un fallo se insiste, cada vez con más calma.
const ESPERAS: [Duration; 4] = [Duration::from_secs(3), Duration::from_secs(10), Duration::from_secs(30), Duration::from_secs(60)];

#[derive(Default)]
pub(super) struct Oidos {
    bajando: Option<(Oido, Arc<Corte>)>,
    porcentaje: i32,
    fallos: usize,
    proxima: Option<Instant>,
    /// Lo que se ve en la cápsula es el avance: se va poniendo al día.
    pub(super) en_la_nota: bool,
    /// Se le dijo a la persona que aún no oye: al terminar se le avisa.
    espera: bool,
}

impl Controlador {
    fn tiene(&self, oido: Oido) -> bool {
        match oido {
            Oido::Europeo => self.rutas.modelo_europeo.join("encoder.int8.onnx").is_file(),
            Oido::Ligero(_) => oido.piezas().iter().all(|p| self.rutas.ligero_de(p.ruta).is_file()),
            Oido::Universal => self.rutas.modelo_voz.is_file(),
        }
    }

    /// ¿Hay con qué oír tu idioma?
    pub(super) fn hay_oido(&self) -> bool {
        catalogo::se_oye(self.config.idioma, |o| self.tiene(o))
    }

    /// Cada segundo, desde el vigía, y al elegir idioma: empieza a bajar lo que falte. Antes de que confirmes el idioma, nada.
    pub(super) fn revisar_oidos(&mut self) {
        let de_prueba = !plataforma::instancia::sufijo().is_empty() && std::env::var_os("FLEXDIVE_VERSIONES").is_none();
        if de_prueba || self.bienvenida_abierta() && self.preferencias().get_paso() == 0 || !self.config.nombre_elegido && !self.bienvenida_abierta() {
            return;
        }
        let Some(falta) = catalogo::pendiente(self.config.idioma, |o| self.tiene(o)) else {
            self.quitar_whisper();
            return;
        };
        if let Some((oido, corte)) = &self.oidos.bajando {
            // Cambiaste de idioma: lo otro puede esperar (lo bajado no se pierde).
            if *oido != falta {
                corte.cortar();
            }
            return;
        }
        if self.oidos.proxima.is_some_and(|p| Instant::now() < p) {
            return;
        }
        let corte = Arc::new(Corte::default());
        self.oidos.bajando = Some((falta, corte.clone()));
        if self.oidos.fallos == 0 {
            self.oidos.porcentaje = 0;
            manos::sistema::anotar("OÍDO", &format!("bajo el {falta:?}: {} MB", falta.bytes() / 1_000_000));
        }
        self.contar_oido();
        let (origen, modelos) = (actualizador::origen(), self.rutas.oidos.clone());
        thread::spawn(move || {
            let dicho = std::cell::Cell::new(-1);
            let avance = |parte: f64| {
                let n = (parte * 100.0) as i32;
                if dicho.replace(n) != n {
                    enviar(move |c| c.avance_oido(n));
                }
            };
            let r = oidos::bajar(&origen, &modelos, falta, &corte, &avance);
            let cortado = corte.cortado();
            enviar(move |c| c.oido_bajado(falta, r, cortado));
        });
    }

    /// El oído de antes (190 MB) ya no hace falta cuando está el del idioma: no se queda ocupando sitio.
    fn quitar_whisper(&self) {
        for archivo in ["ggml-small-q5_1.bin", "ggml-small-q5_1.bin.parte"] {
            let ruta = self.rutas.oidos.join(archivo);
            if ruta.is_file() && std::fs::remove_file(&ruta).is_ok() {
                manos::sistema::anotar("OÍDO", &format!("borré {archivo}: ya no se usa"));
            }
        }
    }

    fn avance_oido(&mut self, porcentaje: i32) {
        // Avanza: la conexión sirve.
        if porcentaje > self.oidos.porcentaje {
            self.oidos.fallos = 0;
        }
        self.oidos.porcentaje = porcentaje;
        self.contar_oido();
    }

    fn oido_bajado(&mut self, oido: Oido, r: Result<(), String>, cortado: bool) {
        self.oidos.bajando = None;
        match r {
            Ok(()) => {
                manos::sistema::anotar("OÍDO", &format!("listo el {oido:?}"));
                self.oidos.fallos = 0;
                self.oidos.proxima = None;
            }
            Err(_) if cortado => self.oidos.fallos = 0,
            Err(e) => {
                let espera = ESPERAS[self.oidos.fallos.min(ESPERAS.len() - 1)];
                if self.oidos.fallos < ESPERAS.len() {
                    manos::sistema::anotar("OÍDO", &format!("{e}; sigo en {} s", espera.as_secs()));
                }
                self.oidos.fallos += 1;
                self.oidos.proxima = Some(Instant::now() + espera);
            }
        }
        self.contar_oido();
        if self.hay_oido() && std::mem::take(&mut self.oidos.espera) {
            self.ya_oye();
        } else if oido == Oido::de(self.config.idioma) && self.tiene(oido) && self.atento && !self.conversando {
            // Oía con el de antes: pasa al suyo.
            self.oido.cerrar();
            self.revisar_atento();
        }
        self.revisar_oidos();
    }

    /// Lo que se cuenta mientras no puede oír; vacío si ya puede.
    fn aviso_de_descarga(&self) -> String {
        let idioma = self.config.idioma;
        if self.hay_oido() || self.oidos.bajando.is_none() && self.oidos.fallos == 0 {
            String::new()
        } else if self.oidos.fallos > 0 {
            t(idioma, Clave::OidoSinInternet).to_string()
        } else {
            con(idioma, Clave::BajandoOido, &self.oidos.porcentaje.to_string())
        }
    }

    /// Pone al día el avance donde se esté viendo.
    pub(super) fn contar_oido(&mut self) {
        let aviso = self.aviso_de_descarga();
        self.ajustes_ui.global::<Preferencias>().set_aviso_oido(aviso.as_str().into());
        if aviso.is_empty() || !std::mem::take(&mut self.oidos.en_la_nota) {
            return;
        }
        // Solo si sigue ahí: otra nota (una respuesta, un aviso) no se pisa.
        if self.nota.as_ref().is_some_and(|(q, _)| *q == Quien::Asistente) {
            self.oidos.en_la_nota = true;
            if self.nota.as_ref().is_some_and(|(_, n)| *n != aviso) {
                self.nota = Some((Quien::Asistente, aviso));
                self.pintar();
            }
        }
    }

    /// Cuánto falta para que oiga y que mientras tanto le escribas. Al terminar, avisa.
    pub(super) fn por_que_no_oye(&mut self) -> String {
        self.revisar_oidos();
        self.oidos.espera = true;
        let aviso = self.aviso_de_descarga();
        if aviso.is_empty() { t(self.config.idioma, Clave::SinOido).to_string() } else { aviso }
    }

    /// Quieres hablarle y aún no oye: te lo dice.
    pub(super) fn explicar_que_no_oye(&mut self) {
        let aviso = self.por_que_no_oye();
        self.nota = Some((Quien::Asistente, aviso));
        self.oidos.en_la_nota = true;
        self.pintar();
    }

    fn ya_oye(&mut self) {
        self.oidos.en_la_nota = false;
        if self.bienvenida_abierta() {
            return;
        }
        if !self.sesion.ocupada() {
            let dicho = con(self.config.idioma, Clave::YaTeOigo, &self.config.asistente);
            self.decir(&dicho);
            self.avisar(Quien::Asistente, dicho);
        }
        if self.modo == super::Modo::Entrada && self.config.voz.escuchar_con_atajo { self.empezar_conversacion() } else { self.revisar_atento() }
    }
}
