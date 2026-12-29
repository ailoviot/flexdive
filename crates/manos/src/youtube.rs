//! Poner un vídeo de YouTube sin la IA: se pide la página de resultados (solo vídeos), se toma el primero
//! y se abre directamente (empieza a sonar solo). Un segundo, en vez de los 8-11 s que tardaba el cerebro en
//! mirar la lista y hacer clic.

use anyhow::Result;
use plataforma::red::{Cliente, Corte, Opciones, Tiempos};

/// Filtro de YouTube «Tipo: vídeo» (sin cortos, listas ni canales).
const SOLO_VIDEOS: &str = "&sp=EgIQAQ%253D%253D";

/// La dirección del primer vídeo para `consulta`, o `None` si YouTube no devolvió ninguno.
pub fn primer_video(consulta: &str) -> Result<Option<String>> {
    let ruta = format!("/results?search_query={}{SOLO_VIDEOS}", codificar(consulta));
    let pagina = pedir("https://www.youtube.com", &ruta)?;
    Ok(primer_id(&pagina).map(|id| format!("https://www.youtube.com/watch?v={id}")))
}

/// El primer `videoId` de un resultado de vídeo (los anuncios usan otras claves y se saltan).
pub fn primer_id(pagina: &str) -> Option<String> {
    let marca = "\"videoRenderer\":{\"videoId\":\"";
    let desde = pagina.find(marca)? + marca.len();
    let id: String = pagina[desde..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    (id.len() == 11).then_some(id)
}

fn codificar(consulta: &str) -> String {
    consulta
        .trim()
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            b' ' => "+".to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// La página, hasta donde ya se ve el primer resultado.
fn pedir(servidor: &str, ruta: &str) -> Result<String> {
    let cliente = Cliente::con(
        servidor,
        Opciones {
            agente: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36",
            // Si YouTube no responde rápido, mejor que lo haga el cerebro.
            tiempos: Tiempos { resolver: 2_000, conectar: 2_000, enviar: 2_000, recibir: 3_000 },
            muchos: false,
        },
    )?;
    let cuerpo = cliente.get_hasta(ruta, "Accept-Language: es-419,es;q=0.9,en;q=0.5\r\n", &Corte::default(), None, |c| {
        // El primer resultado está al principio: no hace falta la página entera.
        c.len() > 4 << 20 || (c.len() > 64 * 1024 && primer_id(&String::from_utf8_lossy(c)).is_some())
    })?;
    Ok(String::from_utf8_lossy(&cuerpo).into_owned())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn toma_el_primer_video_y_salta_lo_demas() {
        let pagina = r#"{"adSlotRenderer":{"x":1},"videoRenderer":{"videoId":"w-EvOlwcsj8","thumbnail":{}},"videoRenderer":{"videoId":"AAAAAAAAAAA"}"#;
        assert_eq!(primer_id(pagina).as_deref(), Some("w-EvOlwcsj8"));
        assert_eq!(primer_id("sin resultados"), None);
        assert_eq!(primer_id(r#""videoRenderer":{"videoId":"corto""#), None);
    }

    #[test]
    fn la_consulta_va_codificada() {
        assert_eq!(codificar("podcast paranormal ñ"), "podcast+paranormal+%C3%B1");
    }
}
