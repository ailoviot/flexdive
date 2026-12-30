//! Salida de `claude -p --output-format stream-json --verbose` → eventos del núcleo.

use nucleo::EventoCerebro;
use serde_json::Value;

pub fn traducir(linea: &str) -> Vec<EventoCerebro> {
    let Ok(v) = serde_json::from_str::<Value>(linea.trim()) else { return vec![] };
    let tipo = v.get("type").and_then(Value::as_str).unwrap_or("");
    match tipo {
        "system" if v.get("subtype").and_then(Value::as_str) == Some("init") => {
            let manos = v
                .get("mcp_servers")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .any(|s| s.get("name").and_then(Value::as_str) == Some("manos") && s.get("status").and_then(Value::as_str) == Some("connected"));
            vec![EventoCerebro::Listo {
                sesion: texto_de(&v, "session_id"),
                modelo: texto_de(&v, "model"),
                manos,
            }]
        }
        "assistant" => bloques(&v)
            .filter_map(|b| match b.get("type").and_then(Value::as_str) {
                Some("text") => {
                    let t = texto_de(b, "text");
                    (!t.trim().is_empty()).then_some(EventoCerebro::Dice(t))
                }
                Some("tool_use") => Some(EventoCerebro::Usa {
                    herramienta: texto_de(b, "name"),
                    entrada: b.get("input").cloned().unwrap_or(Value::Null),
                }),
                _ => None,
            })
            .collect(),
        // Llega a trozos mientras escribe (una página entera tarda medio minuto): es su señal de vida.
        "stream_event" => vec![EventoCerebro::Piensa],
        "user" => bloques(&v)
            .filter(|b| b.get("type").and_then(Value::as_str) == Some("tool_result"))
            .map(|b| EventoCerebro::Resultado {
                error: b.get("is_error").and_then(Value::as_bool).unwrap_or(false),
                texto: contenido_texto(b.get("content")),
            })
            .collect(),
        "result" => vec![EventoCerebro::Termino {
            respuesta: texto_de(&v, "result"),
            error: v.get("is_error").and_then(Value::as_bool).unwrap_or(false)
                || v.get("subtype").and_then(Value::as_str).is_some_and(|s| s != "success"),
            segundos: v.get("duration_ms").and_then(Value::as_f64).unwrap_or(0.0) / 1000.0,
            turnos: v.get("num_turns").and_then(Value::as_u64).unwrap_or(0) as u32,
        }],
        _ => vec![],
    }
}

/// Si la línea es un mensaje tuyo que Claude Code repite al consumirlo, su identificador.
pub fn repeticion(linea: &str) -> Option<String> {
    let v = serde_json::from_str::<Value>(linea.trim()).ok()?;
    let es = v.get("type").and_then(Value::as_str) == Some("user") && v.get("isReplay").and_then(Value::as_bool) == Some(true);
    es.then(|| texto_de(&v, "uuid")).filter(|u| !u.is_empty())
}

fn texto_de(v: &Value, clave: &str) -> String {
    v.get(clave).and_then(Value::as_str).unwrap_or("").to_string()
}

fn bloques(v: &Value) -> impl Iterator<Item = &Value> {
    v.get("message").and_then(|m| m.get("content")).and_then(Value::as_array).into_iter().flatten()
}

fn contenido_texto(c: Option<&Value>) -> String {
    match c {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(partes)) => partes
            .iter()
            .filter(|p| p.get("type").and_then(Value::as_str) == Some("text"))
            .map(|p| texto_de(p, "text"))
            .collect::<Vec<_>>()
            .join(" "),
        _ => String::new(),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use serde_json::json;

    #[test]
    fn inicio_con_manos() {
        let l = r#"{"type":"system","subtype":"init","session_id":"s1","model":"opus","mcp_servers":[{"name":"manos","status":"connected"}]}"#;
        assert_eq!(traducir(l), vec![EventoCerebro::Listo { sesion: "s1".into(), modelo: "opus".into(), manos: true }]);
        let sin = r#"{"type":"system","subtype":"init","session_id":"s1","model":"opus","mcp_servers":[{"name":"manos","status":"failed"}]}"#;
        assert!(matches!(traducir(sin)[0], EventoCerebro::Listo { manos: false, .. }));
    }

    #[test]
    fn texto_y_herramienta_en_un_mensaje() {
        let l = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Voy a abrir YouTube."},{"type":"tool_use","id":"t1","name":"mcp__manos__abrir","input":{"objetivo":"youtube.com"}}]}}"#;
        assert_eq!(
            traducir(l),
            vec![
                EventoCerebro::Dice("Voy a abrir YouTube.".into()),
                EventoCerebro::Usa { herramienta: "mcp__manos__abrir".into(), entrada: json!({"objetivo": "youtube.com"}) },
            ]
        );
    }

    #[test]
    fn resultados_con_texto_e_imagen() {
        let l = r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":[{"type":"text","text":"Marco 1366×768"},{"type":"image","source":{}}]}]}}"#;
        assert_eq!(traducir(l), vec![EventoCerebro::Resultado { error: false, texto: "Marco 1366×768".into() }]);
        let e = r#"{"type":"user","message":{"content":[{"type":"tool_result","is_error":true,"content":"No se pudo"}]}}"#;
        assert_eq!(traducir(e), vec![EventoCerebro::Resultado { error: true, texto: "No se pudo".into() }]);
    }

    #[test]
    fn final_bien_y_mal() {
        let ok = r#"{"type":"result","subtype":"success","is_error":false,"result":"Listo","duration_ms":33000,"num_turns":11}"#;
        assert_eq!(traducir(ok), vec![EventoCerebro::Termino { respuesta: "Listo".into(), error: false, segundos: 33.0, turnos: 11 }]);
        let mal = r#"{"type":"result","subtype":"error_max_turns","is_error":false,"num_turns":50}"#;
        assert!(matches!(traducir(mal)[0], EventoCerebro::Termino { error: true, .. }));
    }

    #[test]
    fn escribir_algo_largo_es_senal_de_vida() {
        let l = r#"{"type":"stream_event","event":{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"<canvas>"}}}"#;
        assert_eq!(traducir(l), vec![EventoCerebro::Piensa]);
    }

    #[test]
    fn lo_desconocido_se_ignora() {
        assert!(traducir("no es json").is_empty());
        assert!(traducir(r#"{"type":"rate_limit_event"}"#).is_empty());
    }
}
