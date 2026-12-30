//! Dónde vive cada cosa. flexDive es portátil: todo queda en `datos\` junto al programa (en Mac, en la biblioteca de la persona).

use std::path::{Path, PathBuf};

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
    /// El oído ligero (TinyASR): el programa. Su modelo, uno por idioma, lo da `ligero_de`.
    pub ligero: PathBuf,
    /// Los modelos de voz que vienen con el programa.
    voz: PathBuf,
    /// Donde se ponen los oídos que se bajan (en Mac no puede ser dentro de la aplicación).
    pub oidos: PathBuf,
    /// El modelo que distingue quién habla (WeSpeaker CAM++), para `escucha.exe`.
    pub modelo_huella: PathBuf,
    /// La voz natural (Supertonic 3): el programa y la carpeta de su modelo.
    pub boca: PathBuf,
    pub voz_natural: PathBuf,
    /// Los agentes de suscripción instalados por flexDive (Codex, Antigravity…), uno por carpeta.
    pub agentes: PathBuf,
}

/// Las tres carpetas de las que sale todo lo demás.
struct Lugares {
    programas: PathBuf,
    voz: PathBuf,
    datos: PathBuf,
}

impl Lugares {
    /// Junto al programa, salvo en una aplicación de Mac (`flexDive.app/Contents/MacOS`): va firmada y no se escribe dentro.
    /// Ahí los modelos están con los recursos, y lo de la persona en su biblioteca, así actualizar no lo borra.
    fn para(carpeta: &Path, casa: Option<&Path>) -> Lugares {
        let programas = carpeta.to_path_buf();
        let contenido = carpeta.parent().filter(|c| carpeta.ends_with("Contents/MacOS") && c.ends_with("Contents"));
        match (contenido, casa) {
            (Some(c), Some(casa)) => {
                Lugares { programas, voz: c.join("Resources/voz"), datos: casa.join("Library/Application Support/flexDive") }
            }
            _ => Lugares { programas, voz: carpeta.join("datos").join("voz"), datos: carpeta.join("datos") },
        }
    }
}

impl Rutas {
    pub fn junto_al_programa() -> Result<Rutas> {
        let exe = std::env::current_exe().context("no sé dónde estoy instalado")?;
        let carpeta = exe.parent().context("carpeta del programa")?;
        Rutas::en(&Lugares::para(carpeta, std::env::home_dir().as_deref()))
    }

    fn en(l: &Lugares) -> Result<Rutas> {
        let Lugares { programas, voz, datos } = l;
        std::fs::create_dir_all(datos)?;
        let config = datos.join("flexdive.toml");
        // La de cuando se llamaba ControDesk: es la misma, con el nombre de ahora.
        let antigua = datos.join("controdesk.toml");
        if !config.exists() && antigua.exists() {
            std::fs::rename(&antigua, &config).context("no pude traer tu configuración")?;
        }
        let oidos = datos.join("voz");
        // El que trae el instalador completo o, si no, el bajado.
        let lugar = |archivo: &str| if voz.join(archivo).is_file() { voz } else { &oidos };
        Ok(Rutas {
            config,
            cerebro: datos.join("cerebro"),
            registro: datos.join("registro-de-acciones.txt"),
            manos: programas.join(ejecutable("manos")),
            oido: programas.join(ejecutable("oido")),
            modelo_voz: lugar("ggml-small-q5_1.bin").join("ggml-small-q5_1.bin"),
            detector_voz: voz.join("ggml-silero-v5.1.2.bin"),
            escucha: programas.join(ejecutable("escucha")),
            modelo_rapido: voz.join("omnilingual"),
            modelo_europeo: lugar("parakeet/encoder.int8.onnx").join("parakeet"),
            ligero: programas.join(ejecutable("ligero")),
            voz: voz.clone(),
            oidos: oidos.clone(),
            modelo_huella: voz.join("huella.onnx"),
            boca: programas.join(ejecutable("boca")),
            voz_natural: voz.join("natural"),
            agentes: datos.join("agentes"),
        })
    }

    /// Un modelo del oído ligero: el que trae el instalador completo o, si no, el bajado.
    pub fn ligero_de(&self, archivo: &str) -> PathBuf {
        let incluido = self.voz.join(archivo);
        if incluido.is_file() { incluido } else { self.oidos.join(archivo) }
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
    fn en_una_aplicacion_de_mac_no_se_escribe_dentro() {
        let app = Path::new("/Applications/flexDive.app/Contents");
        let l = Lugares::para(&app.join("MacOS"), Some(Path::new("/Users/ana")));
        assert_eq!(l.programas, app.join("MacOS"));
        assert_eq!(l.voz, app.join("Resources/voz"));
        assert_eq!(l.datos, Path::new("/Users/ana/Library/Application Support/flexDive"));
        let l = Lugares::para(Path::new("/opt/flexDive"), Some(Path::new("/home/ana")));
        assert_eq!((l.voz, l.datos), (PathBuf::from("/opt/flexDive/datos/voz"), PathBuf::from("/opt/flexDive/datos")));
    }

    #[test]
    fn trae_la_configuracion_de_cuando_se_llamaba_controdesk() {
        let base = std::env::temp_dir().join(format!("flexdive-rutas-{}", std::process::id()));
        let datos = base.join("datos");
        std::fs::create_dir_all(&datos).unwrap();
        std::fs::write(datos.join("controdesk.toml"), "la mía").unwrap();
        let r = Rutas::en(&Lugares::para(&base, None)).unwrap();
        assert_eq!(std::fs::read_to_string(&r.config).unwrap(), "la mía");
        assert!(!datos.join("controdesk.toml").exists());
        // Si ya hay una nueva, la nueva manda.
        std::fs::write(datos.join("controdesk.toml"), "vieja").unwrap();
        let r = Rutas::en(&Lugares::para(&base, None)).unwrap();
        assert_eq!(std::fs::read_to_string(&r.config).unwrap(), "la mía");
        std::fs::remove_dir_all(&base).unwrap();
    }
}
