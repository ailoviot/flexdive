//! OpenCode en la pestaña IA: si este equipo no tiene su programa, un botón lo baja del registro oficial de ACP a
//! `datos\\agentes`, sin terminal. La aplicación de escritorio de OpenCode no lo trae (31-12).

use std::thread;

use nucleo::agentes::OPENCODE;
use slint::ComponentHandle;

use super::suscripcion::{detalle_de, ocupado, ocupar, soltar};
use super::{Controlador, con_control, enviar};
use crate::Preferencias;
use crate::agentes::{Fallo, Paso};

/// Ver `estado-opencode` en `preferencias.slint`.
mod estado {
    pub const LISTO: i32 = 0;
    pub const FALTA: i32 = 1;
    pub const INSTALANDO: i32 = 2;
    pub const FALLO: i32 = 3;
}

impl Controlador {
    pub(super) fn conectar_opencode(&self) {
        self.ajustes_ui.global::<Preferencias>().on_instalar_opencode(|| con_control(|c| c.instalar_opencode()));
    }

    /// ¿Está su programa? (si se está bajando, la pestaña ya lo cuenta).
    pub(super) fn llenar_opencode(&self) {
        if ocupado() == Some(OPENCODE) {
            return;
        }
        let hay = crate::agentes::opencode(&self.rutas.agentes).is_some();
        self.poner_opencode(if hay { estado::LISTO } else { estado::FALTA }, "");
    }

    fn poner_opencode(&self, estado: i32, detalle: &str) {
        let p = self.prefs();
        p.set_estado_opencode(estado);
        p.set_detalle_opencode(detalle.into());
    }

    fn instalar_opencode(&mut self) {
        if !ocupar(OPENCODE) {
            return;
        }
        manos::sistema::anotar("AJUSTES", "instalando OpenCode");
        self.poner_opencode(estado::INSTALANDO, "");
        let base = self.rutas.agentes.clone();
        thread::spawn(move || {
            let avance = |paso: Paso| {
                let detalle = detalle_de(&paso);
                enviar(move |c| c.poner_opencode(estado::INSTALANDO, &detalle));
            };
            let r = crate::agentes::instalar(&base, OPENCODE, &avance);
            enviar(move |c| {
                soltar();
                match r {
                    Ok(i) => {
                        manos::sistema::anotar("AJUSTES", &format!("OpenCode {} instalado en {}", i.version, i.programa));
                        c.poner_opencode(estado::LISTO, "");
                        // El cerebro se arma con el programa recién puesto, y ya se pueden traer sus modelos.
                        if c.config.cerebro.tipo.trim() == OPENCODE {
                            c.cambiar_cerebro();
                            c.llenar_ia();
                        }
                    }
                    Err(e) => {
                        manos::sistema::anotar("AJUSTES", &format!("OpenCode: no se pudo instalar: {e}"));
                        let corto: String = match e {
                            Fallo::SinNode => e.to_string(),
                            Fallo::Otro(m) => m.chars().take(160).collect(),
                        };
                        c.poner_opencode(estado::FALLO, &corto);
                    }
                }
            });
        });
    }
}
