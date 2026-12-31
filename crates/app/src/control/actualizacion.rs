//! Las versiones nuevas: una vez al día mira si salió una y, cuando no estorba, lo dice en la cápsula con el botón para
//! ponerla. También está en «Versión», en los ajustes.

use std::thread;
use std::time::{Duration, Instant};

use nucleo::actualizacion::Novedad;
use nucleo::textos::{Clave, con};
use slint::ComponentHandle;

use super::{Controlador, Modo, con_control, enviar};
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
/// Cuánto se queda el aviso si no lo tocas. Después sigue la señal en la rayita.
const AVISO_A_LA_VISTA: Duration = Duration::from_secs(25);
/// La sección «Versión» de los ajustes.
const PESTANA_VERSION: i32 = 5;

pub(super) struct Actualizacion {
    estado: i32,
    hay: Option<Novedad>,
    proxima: Instant,
    /// Hay algo que decir y espera un buen momento.
    por_avisar: bool,
    a_la_vista: bool,
    /// Bajada y comprobada, a la espera de que termine lo que está haciendo.
    lista: Option<(Lugar, Novedad)>,
}

impl Default for Actualizacion {
    fn default() -> Self {
        Actualizacion { estado: estado::NADA, hay: None, proxima: Instant::now() + AL_ARRANCAR, por_avisar: false, a_la_vista: false, lista: None }
    }
}

impl Controlador {
    pub(super) fn conectar_actualizacion(&self) {
        let p = self.ajustes_ui.global::<Preferencias>();
        p.set_version(VERSION.into());
        p.on_accion_version(|| con_control(|c| c.accion_version()));
        self.ui.on_actualizar(|| con_control(|c| c.actualizar_desde_la_capsula()));
        self.ui.on_posponer_version(|| con_control(|c| c.quitar_aviso_de_version()));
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
        self.ui.set_estado_version(self.actualizacion.estado);
        if let Some(n) = &self.actualizacion.hay {
            p.set_version_nueva(n.version.as_str().into());
            p.set_megas_version(n.megas() as i32);
            self.ui.set_version_nueva(n.version.as_str().into());
            self.ui.set_megas_version(n.megas() as i32);
        }
    }

    // ───────────── el aviso en la cápsula ─────────────

    /// Al pintar: el aviso cede en cuanto pasa cualquier otra cosa. Dice si sigue a la vista.
    pub(super) fn pintar_aviso_de_version(&mut self, en_reposo: bool) -> bool {
        self.actualizacion.a_la_vista &= en_reposo && self.modo == Modo::Estado && !self.conversando;
        self.ui.set_aviso_version(self.actualizacion.a_la_vista);
        self.actualizacion.a_la_vista
    }

    /// Cuánto se queda; `None`, hasta que termine (está bajando o poniéndose).
    pub(super) fn duracion_del_aviso(&self) -> Option<Duration> {
        (![estado::DESCARGANDO, estado::INSTALANDO].contains(&self.actualizacion.estado)).then_some(AVISO_A_LA_VISTA)
    }

    /// Nunca encima de lo que estés haciendo: ni con ella trabajando o hablando, ni con un vídeo a pantalla completa.
    fn buen_momento(&self) -> bool {
        self.modo == Modo::Punto
            && !self.escondida
            && !self.conversando
            && !self.oyendo
            && self.nota.is_none()
            && self.en_reposo()
            && !self.ajustes_abiertos()
            && !self.bienvenida_abierta()
            && !crate::ventana::pantalla_completa()
    }

    fn mostrar_aviso_de_version(&mut self) {
        self.poner_modo(Modo::Estado);
        self.actualizacion.a_la_vista = true;
        self.pintar();
    }

    fn quitar_aviso_de_version(&mut self) {
        self.actualizacion.a_la_vista = false;
        self.poner_modo(Modo::Punto);
        self.pintar();
    }

    /// «Actualizar» en el aviso o en la tarjeta rápida: se ve cómo va en la misma línea.
    fn actualizar_desde_la_capsula(&mut self) {
        if self.modo == Modo::Entrada {
            self.cerrar(true);
        }
        self.accion_version();
        if self.en_reposo() {
            self.mostrar_aviso_de_version();
        }
    }

    /// A qué sección se abren los ajustes: a la que se quedó, salvo si hay una versión por instalar.
    pub(super) fn seccion_por_version(&self, pestana: i32) -> i32 {
        if pestana < 0 && self.actualizacion.estado == estado::HAY { PESTANA_VERSION } else { pestana }
    }

    fn poner_estado_version(&mut self, e: i32) {
        self.actualizacion.estado = e;
        self.mostrar_version();
        // Cambian su texto, sus botones y lo que se queda.
        if self.actualizacion.a_la_vista {
            self.pintar();
        }
    }

    /// Cada segundo, desde el vigía: mira si ya toca buscar, decirlo o ponerla.
    pub(super) fn revisar_version_a_su_hora(&mut self) {
        if self.actualizacion.lista.is_some() && self.en_reposo() {
            self.poner_la_lista();
        }
        if self.actualizacion.por_avisar && self.actualizacion.estado == estado::HAY && self.buen_momento() {
            self.actualizacion.por_avisar = false;
            if let Some(n) = &self.actualizacion.hay {
                self.config.version_avisada = n.version.clone();
                self.guardar_config();
                manos::sistema::anotar("VERSIÓN", "te aviso");
                self.mostrar_aviso_de_version();
            }
        }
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
                // Se dice una sola vez por versión, cuando no estorbe. Si la buscaste tú, ya lo estás viendo.
                self.actualizacion.por_avisar = !pedida && self.config.version_avisada != version;
            }
            Ok(None) => {
                self.actualizacion.hay = None;
                self.poner_estado_version(estado::AL_DIA);
            }
            Err(e) => {
                self.actualizacion.proxima = Instant::now() + TRAS_UN_FALLO;
                self.fallo_la_version(&e);
                if !pedida {
                    // Sin internet, la que ya se sabía sigue pendiente.
                    self.poner_estado_version(if self.actualizacion.hay.is_some() { estado::HAY } else { estado::NADA });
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
                Ok(()) => {
                    c.actualizacion.lista = Some((lugar, n));
                    c.revisar_version_a_su_hora();
                }
                Err(e) => c.fallo_la_version(&e),
            });
        });
    }

    fn avance_version(&self, porcentaje: i32) {
        self.ajustes_ui.global::<Preferencias>().set_avance_version(porcentaje);
        self.ui.set_avance_version(porcentaje);
    }

    /// Todo comprobado: se cambia y se vuelve a abrir. Lo escrito en los ajustes se guarda al salir.
    /// Si está con una tarea o hablando, primero termina.
    fn poner_la_lista(&mut self) {
        let Some((lugar, n)) = self.actualizacion.lista.take() else { return };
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
