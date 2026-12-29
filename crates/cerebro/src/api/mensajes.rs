//! La conversación en el formato de Chat Completions (compatible con OpenAI) y las herramientas de las manos
//! convertidas a `tools` de tipo función. Puro, con pruebas.

use base64::Engine;
use serde_json::{Map, Value, json};

use super::flujo::Llamada;
use crate::Captura;
use crate::mcp_cliente::{Herramienta, Imagen};

/// Prefijo con que se ofrecen las herramientas (el mismo nombre que ve Claude Code: `mcp__manos__abrir`).
pub const PREFIJO: &str = "mcp__manos__";

/// Lo que se antepone a la primera orden tras un freno (como Claude Code; las instrucciones lo mencionan).
pub const INTERRUMPIDO: &str = "[Request interrupted by user]";

/// Imágenes que se conservan en la conversación (las más recientes): menos que subir y que leer en cada vuelta.
pub const MAX_IMAGENES: usize = 2;

/// El nombre de las manos para lo que pidió el modelo (sin `mcp__manos__` ni otros prefijos que se inventan).
pub fn nombre_corto(nombre: &str) -> &str {
    let n = nombre.trim();
    for p in [PREFIJO, "functions.", "manos__", "manos.", "mcp__"] {
        if let Some(r) = n.strip_prefix(p) {
            return nombre_corto(r);
        }
    }
    n
}

pub fn parte_texto(texto: &str) -> Value {
    json!({ "type": "text", "text": texto })
}

pub fn parte_imagen(tipo: &str, base64: &str) -> Value {
    json!({ "type": "image_url", "image_url": { "url": format!("data:{tipo};base64,{base64}") } })
}

/// Las partes del mensaje de una orden: la captura (texto del marco + imagen) y la orden, en ese orden.
/// Sin imágenes (el modelo no las admite) queda solo el texto del marco y la ventana activa.
pub fn partes_de_orden(texto: &str, captura: Option<&Captura>, imagenes: bool, interrumpido: bool) -> Vec<Value> {
    let mut partes = Vec::new();
    if interrumpido {
        partes.push(parte_texto(INTERRUMPIDO));
    }
    if let Some(c) = captura {
        if imagenes {
            partes.push(parte_texto(&format!(
                "Captura de la pantalla de este momento (no hace falta mirarla otra vez para empezar). Marco {}×{} (x a la derecha, y hacia abajo), el mismo de ver_pantalla. Ventana activa: «{}».",
                c.ancho, c.alto, c.ventana_activa
            )));
            partes.push(parte_imagen("image/jpeg", &base64::engine::general_purpose::STANDARD.encode(&c.jpeg)));
        } else {
            partes.push(parte_texto(&format!(
                "Pantalla de este momento: marco {}×{} (x a la derecha, y hacia abajo), el mismo de ver_pantalla. Ventana activa: «{}». No recibes imágenes: para ver los controles usa leer_interfaz.",
                c.ancho, c.alto, c.ventana_activa
            )));
        }
    }
    partes.push(parte_texto(texto));
    partes
}

/// Añade un mensaje del usuario; si el último ya es del usuario, se le suman las partes (hay proveedores que
/// exigen que se alternen). Con solo texto, el contenido va como cadena (lo aceptan todos los servidores).
pub fn agregar_usuario(mensajes: &mut Vec<Value>, partes: Vec<Value>) {
    if partes.is_empty() {
        return;
    }
    if let Some(ultimo) = mensajes.last_mut().filter(|m| m["role"] == "user") {
        let mut todas = match ultimo["content"].take() {
            Value::Array(a) => a,
            Value::String(s) if !s.is_empty() => vec![parte_texto(&s)],
            _ => vec![],
        };
        todas.extend(partes);
        ultimo["content"] = contenido(todas);
        return;
    }
    mensajes.push(json!({ "role": "user", "content": contenido(partes) }));
}

fn contenido(partes: Vec<Value>) -> Value {
    if partes.iter().all(|p| p["type"] == "text") {
        let textos: Vec<&str> = partes.iter().filter_map(|p| p["text"].as_str()).collect();
        Value::String(textos.join("\n\n"))
    } else {
        Value::Array(partes)
    }
}

/// El mensaje del asistente con su texto y sus llamadas (los argumentos que no son JSON van como `{}`: hay
/// proveedores que los rechazan en el historial).
pub fn mensaje_asistente(texto: &str, llamadas: &[Llamada], razonamiento: &str) -> Value {
    let mut m = Map::new();
    m.insert("role".into(), json!("assistant"));
    let texto = texto.trim();
    if llamadas.is_empty() {
        // Un asistente sin nada que decir sigue necesitando contenido.
        m.insert("content".into(), json!(if texto.is_empty() { "…" } else { texto }));
    } else {
        m.insert("content".into(), if texto.is_empty() { Value::Null } else { json!(texto) });
        let lista: Vec<Value> = llamadas
            .iter()
            .map(|l| {
                let args = match serde_json::from_str::<Value>(&l.argumentos) {
                    Ok(v) if v.is_object() => l.argumentos.clone(),
                    _ => "{}".to_string(),
                };
                let mut o = l.extra.clone();
                o.insert("id".into(), json!(l.id));
                o.insert("type".into(), json!("function"));
                o.insert("function".into(), json!({ "name": l.nombre, "arguments": args }));
                Value::Object(o)
            })
            .collect();
        m.insert("tool_calls".into(), Value::Array(lista));
        if !razonamiento.trim().is_empty() {
            m.insert("reasoning_content".into(), json!(razonamiento));
        }
    }
    Value::Object(m)
}

pub fn mensaje_herramienta(id: &str, texto: &str) -> Value {
    json!({ "role": "tool", "tool_call_id": id, "content": if texto.trim().is_empty() { "(sin texto)" } else { texto } })
}

/// Las imágenes que devolvieron las herramientas van en un mensaje del usuario aparte: muchos proveedores no
/// aceptan imágenes dentro de un mensaje `tool`.
pub fn partes_de_imagenes(imagenes: &[(String, Imagen)]) -> Vec<Value> {
    let mut partes = Vec::new();
    for (herramienta, img) in imagenes {
        partes.push(parte_texto(&format!("Captura que devolvió {herramienta}:")));
        partes.push(parte_imagen(&img.tipo, &img.datos));
    }
    partes
}

/// Cuántas imágenes hay en la conversación.
pub fn contar_imagenes(mensajes: &[Value]) -> usize {
    mensajes
        .iter()
        .filter_map(|m| m["content"].as_array())
        .flatten()
        .filter(|p| p["type"] == "image_url")
        .count()
}

/// Deja solo las `max` imágenes más recientes; las demás se cambian por un texto.
pub fn podar_imagenes(mensajes: &mut [Value], max: usize) {
    let mut vistas = 0;
    for m in mensajes.iter_mut().rev() {
        let Some(partes) = m["content"].as_array_mut() else { continue };
        for p in partes.iter_mut().rev() {
            if p["type"] == "image_url" {
                vistas += 1;
                if vistas > max {
                    *p = parte_texto("[captura anterior omitida]");
                }
            }
        }
    }
}

/// Quita todas las imágenes (el modelo no las admite) y cambia los textos que las anuncian.
pub fn quitar_imagenes(mensajes: &mut [Value]) {
    for m in mensajes.iter_mut() {
        let Some(partes) = m["content"].as_array_mut() else { continue };
        partes.retain(|p| p["type"] != "image_url");
        for p in partes.iter_mut() {
            if let Some(t) = p["text"].as_str() {
                if let Some(resto) = t.strip_prefix("Captura de la pantalla de este momento (no hace falta mirarla otra vez para empezar). ") {
                    *p = parte_texto(&format!("Pantalla de este momento: {resto} No recibes imágenes: para ver los controles usa leer_interfaz."));
                } else if t.starts_with("Captura que devolvió ") {
                    *p = parte_texto("[captura omitida: este modelo no recibe imágenes]");
                }
            }
        }
        if partes.is_empty() {
            m["content"] = json!("[captura omitida]");
        } else if partes.iter().all(|p| p["type"] == "text") {
            let c = contenido(std::mem::take(partes));
            m["content"] = c;
        }
    }
}

/// El razonamiento solo se devuelve dentro de la misma orden: al empezar otra, se quita de lo anterior.
pub fn quitar_razonamiento(mensajes: &mut [Value]) {
    for m in mensajes.iter_mut() {
        if let Some(o) = m.as_object_mut() {
            o.remove("reasoning_content");
        }
    }
}

/// ¿El error del servidor se debe a que el modelo no admite imágenes?
pub fn error_de_imagenes(codigo: u32, cuerpo: &str) -> bool {
    if matches!(codigo, 401 | 402 | 403 | 429) {
        return false;
    }
    let c = cuerpo.to_lowercase();
    ["image", "imagen", "vision", "multimodal", "mmproj", "multi-modal"].iter().any(|p| c.contains(p))
}

/// Las herramientas de las manos como `tools` de tipo función, con el esquema simplificado para que lo acepten
/// todos (Gemini y algunos servidores locales no entienden `$ref`, tipos en lista, `format` raros…).
pub fn herramientas_api(lista: &[Herramienta]) -> Vec<Value> {
    lista
        .iter()
        .map(|h| {
            let mut esquema = simplificar_esquema(&h.esquema);
            if esquema.get("type").is_none() {
                esquema["type"] = json!("object");
            }
            if esquema.get("properties").is_none() {
                esquema["properties"] = json!({});
            }
            json!({
                "type": "function",
                "function": { "name": format!("{PREFIJO}{}", h.nombre), "description": h.descripcion, "parameters": esquema },
            })
        })
        .collect()
}

/// Esquema JSON sin referencias ni adornos: `$ref` resueltos, `type: [X, "null"]` → `X`, `anyOf` con `null` → la
/// otra opción; fuera `$schema`, `$defs`, `title`, `format`, `default`, `additionalProperties` y `examples`.
pub fn simplificar_esquema(esquema: &Value) -> Value {
    let defs = esquema.get("$defs").or_else(|| esquema.get("definitions")).cloned().unwrap_or_default();
    simplificar(esquema, &defs, 0)
}

fn simplificar(v: &Value, defs: &Value, hondura: usize) -> Value {
    if hondura > 24 {
        return json!({});
    }
    let Value::Object(o) = v else { return v.clone() };
    if let Some(r) = o.get("$ref").and_then(Value::as_str) {
        let nombre = r.rsplit('/').next().unwrap_or("");
        let destino = defs.get(nombre).cloned().unwrap_or_else(|| json!({}));
        let mut base = simplificar(&destino, defs, hondura + 1);
        // Lo que acompaña al `$ref` (una descripción) se conserva.
        if let (Value::Object(b), Some(d)) = (&mut base, o.get("description")) {
            b.insert("description".into(), d.clone());
        }
        return base;
    }
    for clave in ["anyOf", "oneOf"] {
        if let Some(opciones) = o.get(clave).and_then(Value::as_array) {
            let no_nulas: Vec<&Value> = opciones.iter().filter(|x| x.get("type").and_then(Value::as_str) != Some("null")).collect();
            if no_nulas.len() == 1 {
                let mut base = simplificar(no_nulas[0], defs, hondura + 1);
                if let (Value::Object(b), Some(d)) = (&mut base, o.get("description")) {
                    b.insert("description".into(), d.clone());
                }
                return base;
            }
        }
    }
    let mut salida = Map::new();
    for (k, val) in o {
        match k.as_str() {
            "$schema" | "$defs" | "definitions" | "title" | "format" | "default" | "additionalProperties" | "examples" | "$id" => {}
            "type" => {
                let t = match val {
                    Value::Array(tipos) => {
                        let no_nulos: Vec<&Value> = tipos.iter().filter(|t| t.as_str() != Some("null")).collect();
                        no_nulos.first().map(|t| (*t).clone()).unwrap_or(json!("string"))
                    }
                    otro => otro.clone(),
                };
                salida.insert(k.clone(), t);
            }
            "properties" => {
                let props: Map<String, Value> = val
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(n, p)| (n.clone(), simplificar(p, defs, hondura + 1)))
                    .collect();
                salida.insert(k.clone(), Value::Object(props));
            }
            "items" => {
                let items = match val {
                    // Una tupla (`[i32; 2]` en algunos generadores): todos del tipo del primero.
                    Value::Array(lista) => lista.first().map(|x| simplificar(x, defs, hondura + 1)).unwrap_or(json!({})),
                    otro => simplificar(otro, defs, hondura + 1),
                };
                salida.insert(k.clone(), items);
            }
            "prefixItems" => {
                if !o.contains_key("items") {
                    if let Some(x) = val.as_array().and_then(|l| l.first()) {
                        salida.insert("items".into(), simplificar(x, defs, hondura + 1));
                    }
                }
            }
            "anyOf" | "oneOf" | "allOf" => {
                let l: Vec<Value> = val.as_array().into_iter().flatten().map(|x| simplificar(x, defs, hondura + 1)).collect();
                salida.insert(k.clone(), Value::Array(l));
            }
            _ => {
                salida.insert(k.clone(), val.clone());
            }
        }
    }
    Value::Object(salida)
}

/// El cuerpo del pedido a `/chat/completions`.
pub fn cuerpo(modelo: &str, sistema: &str, mensajes: &[Value], herramientas: &[Value], esfuerzo: Option<&str>) -> Value {
    let mut todos = Vec::with_capacity(mensajes.len() + 1);
    if !sistema.trim().is_empty() {
        todos.push(json!({ "role": "system", "content": sistema }));
    }
    todos.extend_from_slice(mensajes);
    let mut c = json!({ "model": modelo, "messages": todos, "stream": true });
    if !herramientas.is_empty() {
        c["tools"] = Value::Array(herramientas.to_vec());
    }
    if let Some(e) = esfuerzo.map(str::trim).filter(|e| !e.is_empty()) {
        c["reasoning_effort"] = json!(e);
    }
    c
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn nombres_cortos() {
        assert_eq!(nombre_corto("mcp__manos__hacer_pasos"), "hacer_pasos");
        assert_eq!(nombre_corto("functions.ver_pantalla"), "ver_pantalla");
        assert_eq!(nombre_corto(" abrir "), "abrir");
    }

    #[test]
    fn la_orden_con_captura_y_sin_imagenes() {
        let c = Captura { jpeg: vec![0xFF, 0xD8, 0xFF], ancho: 1366, alto: 768, ventana_activa: "Chrome".into() };
        let p = partes_de_orden("pon música", Some(&c), true, false);
        assert_eq!(p.len(), 3);
        assert!(p[0]["text"].as_str().unwrap().contains("Marco 1366×768"));
        assert_eq!(p[1]["image_url"]["url"], "data:image/jpeg;base64,/9j/");
        assert_eq!(p[2]["text"], "pon música");
        let sin = partes_de_orden("pon música", Some(&c), false, true);
        assert_eq!(sin.len(), 3);
        assert_eq!(sin[0]["text"], INTERRUMPIDO);
        assert!(sin[1]["text"].as_str().unwrap().contains("Ventana activa: «Chrome»"));
        assert!(sin.iter().all(|x| x["type"] == "text"));
    }

    #[test]
    fn los_mensajes_del_usuario_se_juntan() {
        let mut m = vec![json!({"role":"tool","tool_call_id":"a","content":"ok"})];
        agregar_usuario(&mut m, vec![parte_texto("hola")]);
        assert_eq!(m[1], json!({"role":"user","content":"hola"}));
        agregar_usuario(&mut m, vec![parte_texto("y azul")]);
        assert_eq!(m.len(), 2);
        assert_eq!(m[1]["content"], "hola\n\ny azul");
        agregar_usuario(&mut m, partes_de_imagenes(&[("ver_pantalla".into(), Imagen { tipo: "image/png".into(), datos: "AA".into() })]));
        let partes = m[1]["content"].as_array().unwrap();
        assert_eq!(partes.len(), 3);
        assert_eq!(partes[0]["text"], "hola\n\ny azul");
        assert_eq!(partes[2]["image_url"]["url"], "data:image/png;base64,AA");
    }

    #[test]
    fn asistente_con_llamadas_y_herramienta() {
        let mut extra = Map::new();
        extra.insert("extra_content".into(), json!({"google":{"thought_signature":"s"}}));
        let ll = vec![
            Llamada { id: "c1".into(), nombre: "mcp__manos__abrir".into(), argumentos: "{\"objetivo\":\"Paint\"}".into(), extra },
            Llamada { id: "c2".into(), nombre: "mcp__manos__ver_pantalla".into(), argumentos: "".into(), extra: Map::new() },
        ];
        let a = mensaje_asistente("", &ll, "pensé");
        assert_eq!(a["content"], Value::Null);
        assert_eq!(a["tool_calls"][0]["function"]["arguments"], "{\"objetivo\":\"Paint\"}");
        assert_eq!(a["tool_calls"][0]["extra_content"]["google"]["thought_signature"], "s");
        assert_eq!(a["tool_calls"][1]["function"]["arguments"], "{}");
        assert_eq!(a["reasoning_content"], "pensé");
        assert_eq!(mensaje_asistente(" Listo. ", &[], "x"), json!({"role":"assistant","content":"Listo."}));
        assert_eq!(mensaje_herramienta("c1", "Abierto"), json!({"role":"tool","tool_call_id":"c1","content":"Abierto"}));
        let mut m = vec![a];
        quitar_razonamiento(&mut m);
        assert!(m[0].get("reasoning_content").is_none());
    }

    #[test]
    fn imagenes_podadas_y_quitadas() {
        let img = |n: &str| json!({"role":"user","content":[parte_texto(n), parte_imagen("image/jpeg", n)]});
        let mut m = vec![img("a"), img("b"), img("c")];
        assert_eq!(contar_imagenes(&m), 3);
        podar_imagenes(&mut m, 2);
        assert_eq!(contar_imagenes(&m), 2);
        assert_eq!(m[0]["content"][1]["text"], "[captura anterior omitida]");
        assert_eq!(m[2]["content"][1]["image_url"]["url"], "data:image/jpeg;base64,c");
        let c = Captura { jpeg: vec![1], ancho: 10, alto: 5, ventana_activa: "P".into() };
        let mut m = vec![json!({"role":"user","content": partes_de_orden("hola", Some(&c), true, false)})];
        agregar_usuario(&mut m, partes_de_imagenes(&[("ver_pantalla".into(), Imagen { tipo: "image/jpeg".into(), datos: "X".into() })]));
        quitar_imagenes(&mut m);
        assert_eq!(contar_imagenes(&m), 0);
        let t = m[0]["content"].as_str().unwrap();
        assert!(t.starts_with("Pantalla de este momento: Marco 10×5"), "{t}");
        assert!(t.contains("No recibes imágenes") && t.contains("hola") && t.contains("[captura omitida"), "{t}");
        assert!(error_de_imagenes(400, r#"{"error":{"message":"This model does not support image_url content"}}"#));
        assert!(error_de_imagenes(500, "image input is not supported - hint: you may need to provide the mmproj"));
        assert!(!error_de_imagenes(401, "invalid key for vision"));
        assert!(!error_de_imagenes(400, "context length exceeded"));
    }

    #[test]
    fn esquemas_simples_para_todos() {
        let e = json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "title": "HacerPasos",
            "type": "object",
            "properties": {
                "pasos": { "type": "array", "items": { "$ref": "#/$defs/PasoPedido" }, "description": "Los pasos" },
                "ver_al_final": { "type": ["boolean", "null"] },
                "punto": { "anyOf": [{ "$ref": "#/$defs/Punto" }, { "type": "null" }], "description": "Dónde" },
                "puntos": { "type": "array", "items": { "type": "array", "items": { "type": "integer", "format": "int32" }, "minItems": 2, "maxItems": 2 } },
                "tupla": { "type": "array", "prefixItems": [{ "type": "number", "format": "double" }, { "type": "number" }] }
            },
            "required": ["pasos"],
            "$defs": {
                "PasoPedido": { "type": "object", "properties": { "accion": { "type": "string" }, "x": { "type": ["integer", "null"], "format": "int32" } }, "required": ["accion"], "additionalProperties": false },
                "Punto": { "type": "object", "properties": { "x": { "type": "integer" } } }
            }
        });
        let s = simplificar_esquema(&e);
        assert_eq!(
            s,
            json!({
                "type": "object",
                "properties": {
                    "pasos": { "type": "array", "items": { "type": "object", "properties": { "accion": { "type": "string" }, "x": { "type": "integer" } }, "required": ["accion"] }, "description": "Los pasos" },
                    "ver_al_final": { "type": "boolean" },
                    "punto": { "type": "object", "properties": { "x": { "type": "integer" } }, "description": "Dónde" },
                    "puntos": { "type": "array", "items": { "type": "array", "items": { "type": "integer" }, "minItems": 2, "maxItems": 2 } },
                    "tupla": { "type": "array", "items": { "type": "number" } }
                },
                "required": ["pasos"]
            })
        );
        let h = herramientas_api(&[Herramienta { nombre: "ver_pantalla".into(), descripcion: "Captura".into(), esquema: json!({}) }]);
        assert_eq!(h[0]["function"]["name"], "mcp__manos__ver_pantalla");
        assert_eq!(h[0]["function"]["parameters"], json!({"type":"object","properties":{}}));
    }

    #[test]
    fn cuerpo_del_pedido() {
        let c = cuerpo("gpt", "Eres", &[json!({"role":"user","content":"hola"})], &[], Some(" low "));
        assert_eq!(c["messages"][0], json!({"role":"system","content":"Eres"}));
        assert_eq!(c["messages"][1]["content"], "hola");
        assert_eq!(c["stream"], true);
        assert_eq!(c["reasoning_effort"], "low");
        assert!(c.get("tools").is_none());
        assert!(cuerpo("m", "", &[], &[json!({})], None).get("reasoning_effort").is_none());
    }
}
