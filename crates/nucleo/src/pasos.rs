//! Cada herramienta que usa el cerebro, contada como la contaría una persona.

use serde_json::Value;

use crate::idioma::Idioma;
use crate::textos::{Clave, con, t};

/// Prefijo con el que Claude Code nombra las herramientas de un servidor MCP.
const PREFIJO: &str = "mcp__manos__";

#[derive(Clone, Debug, PartialEq)]
pub struct Paso {
    pub texto: String,
    /// El cerebro está mirando la pantalla (se avisa en el indicador de privacidad).
    pub ve_pantalla: bool,
    /// Pregunta de permiso que hay que mostrar en ámbar.
    pub pregunta: Option<String>,
}

fn paso(texto: String) -> Option<Paso> {
    Some(Paso { texto, ve_pantalla: false, pregunta: None })
}

pub fn nombre_corto(herramienta: &str) -> &str {
    herramienta.strip_prefix(PREFIJO).unwrap_or(herramienta)
}

fn cadena<'a>(entrada: &'a Value, clave: &str) -> Option<&'a str> {
    entrada.get(clave).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
}

pub fn describir(herramienta: &str, entrada: &Value, idioma: Idioma) -> Option<Paso> {
    match nombre_corto(herramienta) {
        "abrir" => paso(describir_apertura(cadena(entrada, "objetivo").unwrap_or(""), idioma)),
        "ver_pantalla" => Some(Paso { texto: t(idioma, Clave::Mirando).into(), ve_pantalla: true, pregunta: None }),
        "leer_interfaz" => paso(t(idioma, Clave::Leyendo).into()),
        "ventanas" => paso(t(idioma, Clave::Ventanas).into()),
        "enfocar" => {
            let quien = cadena(entrada, "titulo").map(|s| recortar(s, 40)).unwrap_or_else(|| t(idioma, Clave::LaVentana).into());
            paso(con(idioma, Clave::Enfocando, &quien))
        }
        "clic" => paso(t(idioma, Clave::Clic).into()),
        "pulsar_control" => paso(con(idioma, Clave::ClicEn, &recortar(cadena(entrada, "nombre").unwrap_or("?"), 40))),
        "poner_video" => paso(con(idioma, Clave::PoniendoEnYouTube, &recortar(cadena(entrada, "consulta").unwrap_or(""), 40))),
        "crear" => paso(recortar(cadena(entrada, "titulo").unwrap_or("…"), 40)),
        "hacer_pasos" => {
            let n = entrada.get("pasos").and_then(Value::as_array).map_or(0, Vec::len);
            paso(con(idioma, Clave::HaciendoPasos, &n.to_string()))
        }
        "escribir" => paso(con(idioma, Clave::Escribiendo, &recortar(cadena(entrada, "texto").unwrap_or(""), 40))),
        "teclas" => paso(con(idioma, Clave::Pulsando, cadena(entrada, "combinacion").unwrap_or("?"))),
        "desplazar" => paso(t(idioma, Clave::Desplazando).into()),
        "arrastrar" | "dibujar" => paso(t(idioma, Clave::Arrastrando).into()),
        "esperar" => paso(t(idioma, Clave::Esperando).into()),
        "medios" => paso(t(idioma, Clave::Medios).into()),
        "controlar_medios" => {
            let clave = match cadena(entrada, "accion").unwrap_or("") {
                "reproducir" => Clave::Reanudando,
                "siguiente" => Clave::PasandoSiguiente,
                "anterior" => Clave::VolviendoAnterior,
                _ => Clave::Pausando,
            };
            paso(t(idioma, clave).into())
        }
        PEDIR_CONFIRMACION => {
            let pregunta = cadena(entrada, "pregunta").unwrap_or("¿?").to_string();
            Some(Paso { texto: pregunta.clone(), ve_pantalla: false, pregunta: Some(pregunta) })
        }
        _ => None,
    }
}

const PEDIR_CONFIRMACION: &str = "pedir_confirmacion";
/// El motivo que no necesita pregunta con «Hacer sin preguntar»: la persona pidió justo eso y no cuesta dinero.
pub const PEDIDO: &str = "pedido";

/// ¿Es una pregunta que la persona dio por contestada con «Hacer sin preguntar»? Sin motivo, se pregunta.
pub fn no_hace_falta_preguntar(sin_preguntar: bool, motivo: Option<&str>) -> bool {
    sin_preguntar && motivo.is_some_and(|m| m.trim().eq_ignore_ascii_case(PEDIDO))
}

/// Lo mismo, con la llamada entera.
pub fn pregunta_ya_contestada(sin_preguntar: bool, herramienta: &str, entrada: &Value) -> bool {
    nombre_corto(herramienta) == PEDIR_CONFIRMACION && no_hace_falta_preguntar(sin_preguntar, cadena(entrada, "motivo"))
}

/// Lo que se ve tras un clic por número: "Clic en [3] Button «Reproducir»." → "Clic en «Reproducir»".
pub fn describir_resultado(herramienta: &str, texto: &str, idioma: Idioma) -> Option<String> {
    if nombre_corto(herramienta) != "clic" {
        return None;
    }
    let inicio = texto.find('«')? + '«'.len_utf8();
    let fin = inicio + texto[inicio..].find('»')?;
    let nombre = texto[inicio..fin].trim();
    (!nombre.is_empty()).then(|| con(idioma, Clave::ClicEn, &recortar(nombre, 60)))
}

fn describir_apertura(objetivo: &str, idioma: Idioma) -> String {
    let minus = objetivo.to_lowercase();
    let busquedas = [
        ("youtube.com/results", "search_query", "YouTube"),
        ("google.com/search", "q", "Google"),
        ("bing.com/search", "q", "Bing"),
        ("open.spotify.com/search/", "", "Spotify"),
    ];
    for (ruta, parametro, sitio) in busquedas {
        if !minus.contains(ruta) {
            continue;
        }
        let consulta = if parametro.is_empty() {
            objetivo.rsplit('/').next().map(decodificar)
        } else {
            parametro_de(objetivo, parametro)
        };
        if let Some(q) = consulta.filter(|q| !q.trim().is_empty()) {
            return t(idioma, Clave::Buscando).replace("{x}", &recortar(&q, 50)).replace("{y}", sitio);
        }
    }
    let nombre = if minus.starts_with("http://") || minus.starts_with("https://") || minus.starts_with("www.") {
        host_legible(objetivo)
    } else {
        recortar(objetivo, 50)
    };
    con(idioma, Clave::Abriendo, &nombre)
}

fn host_legible(url: &str) -> String {
    let sin_esquema = url.split_once("://").map_or(url, |(_, r)| r);
    let host = sin_esquema.split(['/', '?', '#']).next().unwrap_or(sin_esquema);
    let host = host.strip_prefix("www.").unwrap_or(host);
    let conocido = [("youtube.com", "YouTube"), ("google.com", "Google"), ("spotify.com", "Spotify"), ("canva.com", "Canva")];
    conocido.iter().find(|(d, _)| host.ends_with(d)).map_or_else(|| host.to_string(), |(_, n)| n.to_string())
}

fn parametro_de(url: &str, nombre: &str) -> Option<String> {
    let consulta = url.split_once('?')?.1.split('#').next()?;
    consulta.split('&').find_map(|par| {
        let (k, v) = par.split_once('=')?;
        (k == nombre).then(|| decodificar(v))
    })
}

/// Decodifica %XX y '+' de una dirección web (UTF-8).
pub fn decodificar(texto: &str) -> String {
    fn hex(c: u8) -> Option<u8> {
        (c as char).to_digit(16).map(|d| d as u8)
    }
    let b = texto.as_bytes();
    let mut salida = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => salida.push(b' '),
            b'%' if i + 2 < b.len() => match (hex(b[i + 1]), hex(b[i + 2])) {
                (Some(a), Some(c)) => {
                    salida.push(a * 16 + c);
                    i += 2;
                }
                _ => salida.push(b'%'),
            },
            otro => salida.push(otro),
        }
        i += 1;
    }
    String::from_utf8_lossy(&salida).into_owned()
}

pub fn recortar(texto: &str, max: usize) -> String {
    let limpio = texto.split_whitespace().collect::<Vec<_>>().join(" ");
    if limpio.chars().count() <= max {
        limpio
    } else {
        format!("{}…", limpio.chars().take(max).collect::<String>().trim_end())
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use serde_json::json;

    fn texto(h: &str, e: Value) -> String {
        describir(h, &e, Idioma::Es).unwrap().texto
    }

    #[test]
    fn busquedas_en_youtube_y_google() {
        let yt = json!({"objetivo": "https://www.youtube.com/results?search_query=canciones+de+diciembre+villancicos"});
        assert_eq!(texto("mcp__manos__abrir", yt), "Buscando «canciones de diciembre villancicos» en YouTube");
        let g = json!({"objetivo": "https://www.google.com/search?q=clima%20en%20Medell%C3%ADn&hl=es"});
        assert_eq!(texto("abrir", g), "Buscando «clima en Medellín» en Google");
    }

    #[test]
    fn aperturas_de_webs_y_programas() {
        assert_eq!(texto("abrir", json!({"objetivo": "https://www.canva.com/"})), "Abriendo Canva");
        assert_eq!(texto("abrir", json!({"objetivo": "https://github.com/x"})), "Abriendo github.com");
        assert_eq!(texto("abrir", json!({"objetivo": "Spotify"})), "Abriendo Spotify");
    }

    #[test]
    fn la_pantalla_se_marca_y_las_preguntas_se_separan() {
        let ver = describir("mcp__manos__ver_pantalla", &json!({}), Idioma::Es).unwrap();
        assert!(ver.ve_pantalla);
        let p = describir("pedir_confirmacion", &json!({"pregunta": "¿Envío el correo a Juan?"}), Idioma::Es).unwrap();
        assert_eq!(p.pregunta.as_deref(), Some("¿Envío el correo a Juan?"));
        assert!(describir("Bash", &json!({}), Idioma::Es).is_none());
    }

    #[test]
    fn escribir_y_teclas_en_otro_idioma() {
        let e = describir("escribir", &json!({"texto": "hola mundo"}), Idioma::En).unwrap();
        assert_eq!(e.texto, "Typing “hola mundo”");
        assert_eq!(texto("teclas", json!({"combinacion": "ctrl+l"})), "Pulsando ctrl+l");
        assert_eq!(texto("controlar_medios", json!({"accion": "pausar"})), "Pausando lo que suena");
    }

    #[test]
    fn resultado_de_clic_con_nombre() {
        let r = describir_resultado("mcp__manos__clic", "Clic en [3] Hyperlink «Los Villancicos Tradicionales».", Idioma::Es);
        assert_eq!(r.as_deref(), Some("Clic en «Los Villancicos Tradicionales»"));
        assert_eq!(describir_resultado("mcp__manos__clic", "Clic en (10, 20).", Idioma::Es), None);
    }

    #[test]
    fn planes_y_controles_por_nombre() {
        let plan = json!({"pasos": [{"accion": "abrir", "valor": "notepad"}, {"accion": "escribir", "valor": "hola"}]});
        assert_eq!(texto("mcp__manos__hacer_pasos", plan), "Haciendo 2 pasos de una vez");
        assert_eq!(texto("mcp__manos__pulsar_control", json!({"nombre": "Guardar"})), "Clic en «Guardar»");
        assert_eq!(texto("poner_video", json!({"consulta": "reguetón"})), "Poniendo «reguetón» en YouTube");
    }

    #[test]
    fn decodifica_direcciones() {
        assert_eq!(decodificar("a+b%C3%B1%2"), "a bñ%2");
        assert_eq!(decodificar("100%"), "100%");
    }
}
