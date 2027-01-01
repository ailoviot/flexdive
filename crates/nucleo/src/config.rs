//! Configuración de flexDive: un archivo TOML legible, con valores por defecto para todo.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::idioma::Idioma;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Idioma de la interfaz, de la voz y de las respuestas.
    pub idioma: Idioma,
    /// Cómo se llama el asistente (lo eliges tú en la bienvenida; vacío hasta entonces).
    pub asistente: String,
    /// Ya le pusiste nombre en la bienvenida (si no, se abre al arrancar).
    pub nombre_elegido: bool,
    /// Cómo te llama (vacío = sin nombre).
    pub persona: String,
    /// Cómo es su carácter, en tus palabras.
    pub personalidad: String,
    /// Atajo global para llamarlo (abre la barra y empieza a escuchar).
    pub atajo: String,
    /// Mirar una vez al día si salió una versión nueva y avisar. No envía nada tuyo; instalarla la decides tú.
    pub avisar_versiones: bool,
    /// La última versión nueva de la que ya se avisó.
    pub version_avisada: String,
    /// Hacer lo que le pides (enviar, publicar, borrar) sin pedir confirmación. Pagar, y lo que no pediste tú, lo pregunta.
    pub sin_preguntar: bool,
    /// Dónde dejaste la barra: su centro a lo ancho y su borde de arriba, de 0 a 1 sobre la pantalla sin la barra de
    /// tareas. Sin nada, arriba al centro.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lugar: Option<(f32, f32)>,
    pub voz: Voz,
    pub cerebro: Cerebro,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Voz {
    /// Contestar en voz alta.
    pub hablar: bool,
    /// Con qué voz: "natural" (en tu PC, gratis, sin internet), "fish" (Fish Audio: la más humana, por internet y de
    /// pago; la clave va en la variable de usuario FLEXDIVE_FISH_CLAVE) o "windows" (las voces de Windows).
    pub motor: String,
    /// La voz natural: "F1" a "F5" (de mujer) o "M1" a "M5" (de hombre).
    pub natural: String,
    /// Velocidad al hablar (1 = normal; 1.1 = un poco más rápido).
    pub velocidad: f32,
    /// Fish Audio: el id de la voz (vacío = la de Fish por defecto) y el modelo ("s3-pro").
    pub fish_voz: String,
    pub fish_modelo: String,
    /// Parte del nombre de la voz de Windows preferida ("Sabina", "Raul"); vacío = la del idioma.
    pub preferida: String,
    /// Por dónde suena: el nombre de la salida de Windows ("Altavoces (Realtek(R) Audio)"); vacío = la que use
    /// Windows. Si no está conectada, suena por la de Windows.
    pub salida: String,
    /// Escuchar en cuanto se pulsa el atajo (y seguir escuchando: cada frase es una orden más).
    pub escuchar_con_atajo: bool,
    /// Segundos sin oír nada (y sin trabajo en curso) tras los que deja de escuchar.
    pub segundos_escuchando: u32,
    /// Ya configurado, el micrófono queda atento a su nombre desde el arranque: «Luna, abre Paint» sin tocar nada.
    /// Todo en tu PC; lo que no empieza con su nombre ni se anota.
    pub atento_al_nombre: bool,
    /// Escucha abierta: además, cumple lo que suena a orden sin decir su nombre («abre Paint») y deja pasar la charla
    /// (`nucleo::escucha`, en tu PC). Necesita `atento_al_nombre`.
    pub sin_nombre: bool,
    /// Sin decir su nombre, solo atiende a las voces que conoce (`nucleo::quien`): la tele o una visita, no.
    pub solo_conocidas: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cerebro {
    /// Quién piensa: "claude-code" (tu suscripción de Claude), un agente de suscripción por su id del registro de
    /// ACP («codex-acp», «antigravity-acp»…, ver `agentes`), "opencode" (sus modelos gratis y tus cuentas), "api"
    /// (cualquier servicio compatible con OpenAI, con tu clave) o "acp" (otro agente ACP por su comando).
    pub tipo: String,
    /// La suscripción elegida la última vez (Claude, ChatGPT, Gemini…): a ella se vuelve al tocar «Tu suscripción».
    pub suscripcion: String,
    /// El modelo elegido a mano en cada agente de suscripción, por su id; vacío o sin entrada = «Automático» (el que
    /// el agente usa por defecto).
    pub modelos: BTreeMap<String, String>,
    /// Ruta del programa; vacío = buscarlo solo.
    pub ejecutable: String,
    /// Modelo de Claude Code; vacío = «Automático» (el recomendado, Sonnet: el más rápido que sigue acertando, medido).
    pub modelo: String,
    /// Modelo de OpenCode («proveedor/modelo»); vacío = «Automático» (el recomendado de su lista).
    pub opencode_modelo: String,
    /// Dirección del servicio compatible con OpenAI (p. ej. «https://api.groq.com/openai/v1»). La clave no va aquí:
    /// queda en tu usuario de Windows.
    pub api_url: String,
    /// Modelo de ese servicio; vacío = «Automático» (el recomendado de su lista).
    pub api_modelo: String,
    /// Otro agente ACP: el comando con sus argumentos (p. ej. «gemini --experimental-acp») y su modelo.
    pub acp_comando: String,
    pub acp_modelo: String,
    /// Cuánto piensa antes de actuar: vacío o "low" = lo más rápido (lo normal), "medium", "high".
    pub esfuerzo: String,
    /// Minutos en los que una orden nueva continúa la conversación anterior ("eso", "la de antes").
    pub minutos_de_memoria: u32,
    /// «Automático»: el modelo recomendado de cada servicio (el mejor equilibrio entre rapidez, razonamiento y
    /// costo), por origen («claude-code», «opencode», «api https://…»). Se recalcula al traer su lista.
    pub recomendados: BTreeMap<String, String>,
    /// Lo que tardó cada modelo en una respuesta corta (segundos, ya despierto), por origen y modelo.
    pub tiempos: BTreeMap<String, BTreeMap<String, f64>>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            idioma: Idioma::Es,
            asistente: String::new(),
            nombre_elegido: false,
            persona: String::new(),
            personalidad: "Cercano y cálido, breve y con humor suave. Tutea.".into(),
            atajo: "ctrl+alt+espacio".into(),
            avisar_versiones: true,
            version_avisada: String::new(),
            sin_preguntar: false,
            lugar: None,
            voz: Voz::default(),
            cerebro: Cerebro::default(),
        }
    }
}

impl Default for Voz {
    fn default() -> Self {
        Voz {
            hablar: true,
            motor: "natural".into(),
            natural: "F1".into(),
            velocidad: 1.0,
            fish_voz: String::new(),
            fish_modelo: "s3-pro".into(),
            preferida: String::new(),
            salida: String::new(),
            escuchar_con_atajo: true,
            segundos_escuchando: 30,
            atento_al_nombre: true,
            sin_nombre: true,
            solo_conocidas: true,
        }
    }
}

impl Default for Cerebro {
    fn default() -> Self {
        Cerebro {
            tipo: "claude-code".into(),
            suscripcion: "claude-code".into(),
            modelos: BTreeMap::new(),
            ejecutable: String::new(),
            modelo: String::new(),
            opencode_modelo: String::new(),
            api_url: String::new(),
            api_modelo: String::new(),
            acp_comando: String::new(),
            acp_modelo: String::new(),
            esfuerzo: String::new(),
            minutos_de_memoria: 10,
            recomendados: BTreeMap::new(),
            tiempos: BTreeMap::new(),
        }
    }
}

impl Config {
    pub fn desde_toml(texto: &str) -> Result<Config, String> {
        toml::from_str(texto).map_err(|e| format!("configuración mal escrita: {e}"))
    }

    pub fn a_toml(&self) -> String {
        let cuerpo = toml::to_string_pretty(self).unwrap_or_default();
        format!(
            "# Configuración de flexDive. Se puede editar a mano; los cambios se aplican al reiniciar.\n\
             # idioma: su código (es, en, fr, pt, ru, pl…) · atajo: por ejemplo \"ctrl+alt+espacio\"\n\n{cuerpo}"
        )
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn ida_y_vuelta() {
        let c = Config::default();
        assert_eq!(Config::desde_toml(&c.a_toml()).unwrap(), c);
        let movida = Config { lugar: Some((0.25, 0.5)), ..c };
        assert_eq!(Config::desde_toml(&movida.a_toml()).unwrap(), movida);
    }

    #[test]
    fn lo_que_falta_toma_el_valor_por_defecto() {
        let c = Config::desde_toml("idioma = \"en\"\n[voz]\nhablar = false\n").unwrap();
        assert_eq!(c.idioma, Idioma::En);
        assert!(!c.voz.hablar);
        assert!(c.voz.escuchar_con_atajo);
        assert_eq!(c.voz.segundos_escuchando, 30);
        assert_eq!(c.asistente, "");
        assert!(!c.nombre_elegido);
        assert_eq!(c.cerebro.minutos_de_memoria, 10);
    }

    #[test]
    fn un_error_se_explica() {
        assert!(Config::desde_toml("idioma = \"klingon\"").unwrap_err().contains("configuración"));
    }
}
