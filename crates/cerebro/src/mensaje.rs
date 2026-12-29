//! Cada orden como una línea JSON para `claude -p --input-format stream-json`.

use base64::Engine;
use serde_json::json;

use crate::Pedido;

/// `id`: el identificador del mensaje; Claude Code lo repite al consumirlo (`--replay-user-messages`).
pub fn linea(pedido: &Pedido, id: &str) -> String {
    let mut contenido = Vec::new();
    if let Some(c) = &pedido.captura {
        contenido.push(json!({
            "type": "text",
            "text": format!(
                "Captura de la pantalla de este momento (no hace falta mirarla otra vez para empezar). Marco {}×{} (x a la derecha, y hacia abajo), el mismo de ver_pantalla. Ventana activa: «{}».",
                c.ancho, c.alto, c.ventana_activa
            ),
        }));
        contenido.push(json!({
            "type": "image",
            "source": {
                "type": "base64",
                "media_type": "image/jpeg",
                "data": base64::engine::general_purpose::STANDARD.encode(&c.jpeg),
            },
        }));
    }
    contenido.push(json!({ "type": "text", "text": pedido.texto }));
    let mensaje = json!({ "type": "user", "uuid": id, "message": { "role": "user", "content": contenido } });
    let mut s = mensaje.to_string();
    s.push('\n');
    s
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::Captura;
    use serde_json::Value;

    #[test]
    fn solo_texto() {
        let l = linea(&Pedido { texto: "abre YouTube".into(), captura: None }, "u-1");
        assert!(l.ends_with('\n'));
        let v: Value = serde_json::from_str(l.trim()).unwrap();
        assert_eq!(v["type"], "user");
        assert_eq!(v["uuid"], "u-1");
        assert_eq!(v["message"]["content"][0]["text"], "abre YouTube");
    }

    #[test]
    fn con_captura_la_orden_va_al_final() {
        let c = Captura { jpeg: vec![0xFF, 0xD8, 0xFF], ancho: 1366, alto: 768, ventana_activa: "Chrome".into() };
        let l = linea(&Pedido { texto: "pon música".into(), captura: Some(c) }, "u-2");
        let v: Value = serde_json::from_str(l.trim()).unwrap();
        let partes = v["message"]["content"].as_array().unwrap();
        assert_eq!(partes.len(), 3);
        assert!(partes[0]["text"].as_str().unwrap().contains("Marco 1366×768"));
        assert_eq!(partes[1]["source"]["data"], "/9j/");
        assert_eq!(partes[2]["text"], "pon música");
    }
}
