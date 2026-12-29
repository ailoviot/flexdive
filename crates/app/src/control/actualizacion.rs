//! «Versión» en los ajustes: una vez al día mira si salió una, avisa y se instala con un toque.

use std::thread;
use std::time::{Duration, Instant};

use nucleo::actualizacion::Novedad;
use nucleo::textos::{Clave, con};
use slint::ComponentHandle;

use super::{Controlador, Modo, Quien, con_control, enviar};
use crate::Preferencias;
use crate::actualizador::{self, Lugar, VERSION};

/// Cómo va (ver `estado-version` en `preferencias.slint`).
mod estado {
    pub const NADA: i32 = 0;
    pub const BUSCANDO: i32 = 1;
    pub const AL_DIA: i32 = 2;
    pub const HAY: i32 = 3;
    pub const DESCARGANDO: i32 = 4;
    pub const INSTALANDO: i32 = 5;
    pub const FALLO: i32 = 6;
}

/// Tras arrancar se espera un poco: lo primero es estar lista para oírte.
const AL_ARRANCAR: Duration = Duration::from_secs(20);
const CADA: Duration = Duration::from_secs(24 * 60 * 60);
/// Sin internet se vuelve a mirar antes.
const TRAS_UN_FALLO: Duration = Duration::from_secs(60 * 60);
/// La sección «Versión» de los ajustes.
const PESTANA_VERSION: i32 = 5;

pub(super) struct Actualizacion {
    estado: i32,
    hay: Option<Novedad>,
    proxima: Instant,
}

impl Default for Actualizacion {
    fn default() -> Self {
        Actualizacion { estado: estado::NADA, hay: None, proxima: Instant::now() + AL_ARRANCAR }
    }
}

impl Controlador {
    pub(super) fn conectar_actualizacion(&self) {
        let p = self.ajustes_ui.global::<Preferencias>();
        p.set_version(VERSION.into());
        p.on_accion_version(|| con_control(|c| c.accion_version()));
        p.on_alternar_avisar_versiones(|| con_control(|c| c.alternar_avisar_versiones()));
    }

    fn lugar(&self) -> Option<Lugar> {
        Some(Lugar::de(self.rutas.manos.parent()?, self.rutas.config.parent()?))
    }

    /// Al arrancar: ¿esta es la primera vez con la versión nueva?
    pub(super) fn recien_actualizada(&self) -> Option<String> {
        let v = actualizador::terminar(&self.lugar()?)?;
        manos::sistema::anotar("VERSIÓN", &format!("actualizada a la {v}"));
        Some(con(self.config.idioma, Clave::YaActualizada, &v))
    }

    pub(super) fn mostrar_version(&self) {
        let p = self.ajustes_ui.global::<Preferencias>();
        p.set_avisar_versiones(self.config.avisar_versiones);
        p.set_estado_version(self.actualizacion.estado);
        if let Some(n) = &self.actualizacion.hay {
            p.set_version_nueva(n.version.as_str().into());
            p.set_megas_version(n.megas() as i32);
        }
    }

    /// A qué sección se abren los ajustes: a la que se quedó, salvo si hay una versión por instalar.
    pub(super) fn seccion_por_version(&self, pestana: i32) -> i32 {
        if pestana < 0 && self.actualizacion.estado == estado::HAY { PESTANA_VERSION } else { pestana }
    }

    fn poner_estado_version(&mut self, e: i32) {
        self.actualizacion.estado = e;
        self.mostrar_version();
    }

    /// Cada segundo, desde el vigía: mira si ya toca.
    pub(super) fn revisar_version_a_su_hora(&mut self) {
        // Las copias de prueba no salen a preguntar.
        let de_prueba = !plataforma::instancia::sufijo().is_empty() && std::env::var_os("FLEXDIVE_VERSIONES").is_none();
        if Instant::now() >= self.actualizacion.proxima && self.config.avisar_versiones && self.config.nombre_elegido && !de_prueba {
            self.buscar_version(false);
        }
    }

    /// El botón de la fila: buscar, instalar o reintentar, según cómo vaya.
    fn accion_version(&mut self) {
        if self.actualizacion.hay.is_some() { self.instalar_version() } else { self.buscar_version(true) }
    }

    /// `pedida`: tocaste el botón; si falla, se dice (la revisión del día calla).
    fn buscar_version(&mut self, pedida: bool) {
        self.actualizacion.proxima = Instant::now() + CADA;
        if [estado::BUSCANDO, estado::DESCARGANDO, estado::INSTALANDO].contains(&self.actualizacion.estado) {
            return;
        }
        self.poner_estado_version(estado::BUSCANDO);
        thread::spawn(move || {
            let r = actualizador::buscar();
            enviar(move |c| c.version_buscada(r, pedida));
        });
    }

    fn version_buscada(&mut self, r: Result<Option<Novedad>, String>, pedida: bool) {
        match r {
            Ok(Some(n)) => {
                manos::sistema::anotar("VERSIÓN", &format!("hay una nueva: {}", n.version));
                let version = n.version.clone();
                self.actualizacion.hay = Some(n);
                self.poner_estado_version(estado::HAY);
                // Para probarlo entero sin nadie delante del botón.
                if std::env::var_os("FLEXDIVE_ACTUALIZAR").is_some() {
                    self.instalar_version();
                    return;
                }
                // Se dice una sola vez por versión, y nunca encima de lo que estés haciendo.
                if self.config.version_avisada != version && self.modo == Modo::Punto && !self.ajustes_abiertos() && !self.bienvenida_abierta() {
                    self.config.version_avisada = version.clone();
                    self.guardar_config();
                    self.avisar(Quien::Asistente, con(self.config.idioma, Clave::HayVersion, &version));
                }
            }
            Ok(None) => {
                self.actualizacion.hay = None;
                self.poner_estado_version(estado::AL_DIA);
            }
            Err(e) => {
                self.actualizacion.proxima = Instant::now() + TRAS_UN_FALLO;
                self.fallo_la_version(&e);
                if !pedida {
                    self.poner_estado_version(estado::NADA);
                }
            }
        }
    }

    fn fallo_la_version(&mut self, motivo: &str) {
        manos::sistema::anotar("VERSIÓN", motivo);
        self.poner_estado_version(estado::FALLO);
    }

    fn instalar_version(&mut self) {
        let (Some(n), Some(lugar)) = (self.actualizacion.hay.clone(), self.lugar()) else { return };
        if [estado::DESCARGANDO, estado::INSTALANDO].contains(&self.actualizacion.estado) {
            return;
        }
        self.avance_version(0);
        self.poner_estado_version(estado::DESCARGANDO);
        thread::spawn(move || {
            let avance = |parte: f64| enviar(move |c| c.avance_version((parte * 100.0) as i32));
            let r = actualizador::preparar(&lugar, &n, &avance);
            enviar(move |c| match r {
                Ok(()) => c.poner_version(lugar, n),
                Err(e) => c.fallo_la_version(&e),
            });
        });
    }

    fn avance_version(&self, porcentaje: i32) {
        self.ajustes_ui.global::<Preferencias>().set_avance_version(porcentaje);
    }

    /// Todo comprobado: se cambia y se vuelve a abrir. Lo escrito en los ajustes se guarda al salir.
    fn poner_version(&mut self, lugar: Lugar, n: Novedad) {
        self.poner_estado_version(estado::INSTALANDO);
        thread::spawn(move || {
            let r = actualizador::poner(&lugar, &n.version).and_then(|()| actualizador::reabrir(&lugar));
            enviar(move |c| match r {
                Ok(()) => c.salir(&format!("se abre la versión {}", n.version)),
                Err(e) => c.fallo_la_version(&e),
            });
        });
    }

    fn alternar_avisar_versiones(&mut self) {
        self.config.avisar_versiones = !self.config.avisar_versiones;
        self.guardar_config();
        self.mostrar_version();
    }
}
