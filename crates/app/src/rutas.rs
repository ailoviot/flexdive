//! Dónde vive cada cosa. flexDive es portátil: todo queda en `datos\` junto al programa.

use std::path::PathBuf;

use anyhow::{Context, Result};
use nucleo::Config;
use plataforma::procesos::ejecutable;

pub struct Carga {
    pub config: Config,
    pub error: Option<String>,
    pub primera_vez: bool,
}

#[derive(Clone)]
pub struct Rutas {
    pub config: PathBuf,
    pub cerebro: PathBuf,
    pub registro: PathBuf,
    pub manos: PathBuf,
    /// El motor que pasa tu voz a texto (whisper.cpp) y su modelo.
    pub oido: PathBuf,
    pub modelo_voz: PathBuf,
    /// El detector de voz (Silero): distingue tu voz de los ruidos.
    pub detector_voz: PathBuf,
    /// El oído rápido (sherpa-onnx) y la carpeta de su modelo (Omnilingual ASR, 1600 idiomas).
    pub escucha: PathBuf,
    pub modelo_rapido: PathBuf,
    /// Parakeet v3 (español, inglés, francés, italiano, alemán y portugués): un solo oído, rápido y preciso.
    pub modelo_europeo: PathBuf,
    /// El modelo que distingue quién habla (WeSpeaker CAM++), para `escucha.exe`.
    pub modelo_huella: PathBuf,
    /// La voz natural (Supertonic 3): el programa y la carpeta de su modelo.
    pub boca: PathBuf,
    pub voz_natural: PathBuf,
    /// Los agentes de suscripción instalados por flexDive (Codex, Antigravity…), uno por carpeta.
    pub agentes: PathBuf,
}

impl Rutas {
    pub fn junto_al_programa() -> Result<Rutas> {
        let exe = std::env::current_exe().context("no sé dónde estoy instalado")?;
        Rutas::en(exe.parent().context("carpeta del programa")?.to_path_buf())
    }

    fn en(base: PathBuf) -> Result<Rutas> {
        let datos = base.join("datos");
        std::fs::create_dir_all(&datos)?;
        let config = datos.join("flexdive.toml");
        // La de cuando se llamaba ControDesk: es la misma, con el nombre de ahora.
        let antigua = datos.join("controdesk.toml");
        if !config.exists() && antigua.exists() {
            std::fs::rename(&antigua, &config).context("no pude traer tu configuración")?;
        }
        Ok(Rutas {
            config,
            cerebro: datos.join("cerebro"),
            registro: datos.join("registro-de-acciones.txt"),
            manos: base.join(ejecutable("manos")),
            oido: base.join(ejecutable("oido")),
            modelo_voz: datos.join("voz").join("ggml-small-q5_1.bin"),
            detector_voz: datos.join("voz").join("ggml-silero-v5.1.2.bin"),
            escucha: base.join(ejecutable("escucha")),
            modelo_rapido: datos.join("voz").join("omnilingual"),
            modelo_europeo: datos.join("voz").join("parakeet"),
            modelo_huella: datos.join("voz").join("huella.onnx"),
            boca: base.join(ejecutable("boca")),
            voz_natural: datos.join("voz").join("natural"),
            agentes: datos.join("agentes"),
        })
    }

    /// Lee la configuración; si no existe la crea (primera vez), y si está mal escrita usa la de fábrica y lo dice.
    pub fn cargar_config(&self) -> Carga {
        match std::fs::read_to_string(&self.config) {
            Ok(texto) => match Config::desde_toml(&texto) {
                Ok(config) => Carga { config, error: None, primera_vez: false },
                Err(e) => Carga { config: Config::default(), error: Some(e), primera_vez: false },
            },
            Err(_) => {
                let config = Config::default();
                let _ = std::fs::write(&self.config, config.a_toml());
                Carga { config, error: None, primera_vez: true }
            }
        }
    }

    /// El registro de acciones, creado con una cabecera si aún no existe (para poder abrirlo siempre).
    pub fn registro_listo(&self) -> &PathBuf {
        if !self.registro.exists() {
            let _ = std::fs::write(&self.registro, "Registro de flexDive: cada acción que hacen las manos, con su hora.\r\n\r\n");
        }
        &self.registro
    }

    pub fn guardar_config(&self, c: &Config) {
        let _ = std::fs::write(&self.config, c.a_toml());
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn trae_la_configuracion_de_cuando_se_llamaba_controdesk() {
        let base = std::env::temp_dir().join(format!("flexdive-rutas-{}", std::process::id()));
        let datos = base.join("datos");
        std::fs::create_dir_all(&datos).unwrap();
        std::fs::write(datos.join("controdesk.toml"), "la mía").unwrap();
        let r = Rutas::en(base.clone()).unwrap();
        assert_eq!(std::fs::read_to_string(&r.config).unwrap(), "la mía");
        assert!(!datos.join("controdesk.toml").exists());
        // Si ya hay una nueva, la nueva manda.
        std::fs::write(datos.join("controdesk.toml"), "vieja").unwrap();
        let r = Rutas::en(base.clone()).unwrap();
        assert_eq!(std::fs::read_to_string(&r.config).unwrap(), "la mía");
        std::fs::remove_dir_all(&base).unwrap();
    }
}
