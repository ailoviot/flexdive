//! La lista de modelos de un servidor compatible con OpenAI (`GET /models`) con lo que diga de cada uno: herramientas,
//! imágenes, razonamiento, precio, contexto y fecha. Entiende las formas habituales: OpenAI, OpenRouter, Mistral, Groq,
//! Gemini (compatible y propia), Anthropic, Together, DeepInfra, Ollama y LM Studio. Lo que no venga queda en `None`;
//! si la lista no dice qué entra, «ve imágenes» sale del nombre (`nucleo::modelos::imagenes_por_nombre`). Puro.

use nucleo::modelos::{Modelo, beta_por_nombre, imagenes_por_nombre};
use serde_json::Value;

/// Tipos que no son de chat (Together, LM Studio…).
const TIPOS_SIN_CHAT: &[&str] = &["embedding", "embeddings", "image", "audio", "moderation", "rerank", "transcribe", "tts", "stt"];
/// Estados que restan como beta (obsoleto incluido).
const ESTADOS_BETA: &[&str] = &["beta", "alpha", "preview", "experimental", "deprecated"];
/// Antes de esto, una fecha es un relleno (`created: 0`).
const FECHA_MINIMA_MS: u64 = 946_684_800_000;

/// Los modelos de una respuesta de `GET /models` (`{"data":[…]}`, `{"models":[…]}` o una lista), por id y sin
/// repetir. Los apagados (`active` o `enabled` en falso) no se ofrecen.
pub fn catalogo_de_lista(v: &Value) -> Vec<Modelo> {
    let lista = v.get("data").or_else(|| v.get("models")).unwrap_or(v);
    let mut modelos: Vec<Modelo> = lista.as_array().into_iter().flatten().filter_map(modelo_de).collect();
    ordenar_por_id(&mut modelos);
    modelos
}

/// Por id (sin mayúsculas) y sin repetir.
pub(crate) fn ordenar_por_id(modelos: &mut Vec<Modelo>) {
    modelos.sort_by(|a, b| a.id.to_lowercase().cmp(&b.id.to_lowercase()).then(a.id.cmp(&b.id)));
    modelos.dedup_by(|a, b| a.id == b.id);
}

fn modelo_de(m: &Value) -> Option<Modelo> {
    if let Some(s) = m.as_str() {
        let id = sin_models(s);
        return (!id.is_empty()).then(|| Modelo {
            id: id.to_string(),
            nombre: id.to_string(),
            imagenes: imagenes_por_nombre(id),
            beta: beta_por_nombre(id),
            ..Modelo::default()
        });
    }
    let apagado = |k: &str| m.get(k).and_then(Value::as_bool) == Some(false);
    if apagado("active") || apagado("enabled") {
        return None;
    }
    let id = sin_models(texto(m, &["id", "name", "model"])?);
    if id.is_empty() {
        return None;
    }
    let nombre = texto(m, &["display_name", "displayName", "name"]).map(sin_models).unwrap_or(id);

    let caps = m.get("capabilities");
    let caps_obj = caps.filter(|c| c.is_object());
    let caps_lista = textos(caps);
    let bandera = |k: &str| caps_obj.and_then(|c| c.get(k)).and_then(Value::as_bool);
    let en_caps = |claves: &[&str]| caps_lista.as_ref().is_some_and(|c| c.iter().any(|s| claves.contains(&s.as_str())));
    let parametros = textos(m.get("supported_parameters"));
    let tipo = m.get("type").and_then(Value::as_str).unwrap_or("").to_lowercase();

    // No es de chat: lo dice su tipo, Mistral (`completion_chat`), Gemini (sin `generateContent`) o no escribe texto.
    let metodos = textos(m.get("supportedGenerationMethods"));
    let salidas = textos(m.pointer("/architecture/output_modalities").or_else(|| m.get("output_modalities")));
    let sin_chat = TIPOS_SIN_CHAT.contains(&tipo.as_str())
        || bandera("completion_chat") == Some(false)
        || metodos.is_some_and(|x| !x.iter().any(|s| s == "generatecontent"))
        || salidas.is_some_and(|x| !x.iter().any(|s| s == "text"));
    let herramientas = if sin_chat {
        Some(false)
    } else {
        parametros
            .as_ref()
            .map(|p| p.iter().any(|s| s == "tools"))
            .or_else(|| bandera("function_calling"))
            .or_else(|| bandera("tools"))
            .or_else(|| caps_lista.as_ref().map(|_| en_caps(&["tools", "tool_use", "function_calling"])))
    };

    let entradas = textos(
        m.pointer("/architecture/input_modalities")
            .or_else(|| m.get("input_modalities"))
            .or_else(|| m.pointer("/modalities/input"))
            .or_else(|| caps_obj.and_then(|c| c.get("input"))),
    );
    let por_modalidad = m.pointer("/architecture/modality").and_then(Value::as_str).map(|s| s.split("->").next().unwrap_or("").contains("image"));
    let etiquetas = textos(m.pointer("/metadata/tags").or_else(|| m.get("tags")));
    let imagenes = entradas
        .map(|e| e.iter().any(|s| s == "image"))
        .or(por_modalidad)
        .or_else(|| bandera("vision"))
        .or_else(|| (tipo == "vlm" || en_caps(&["vision"]) || etiquetas.is_some_and(|e| e.iter().any(|s| s == "vision"))).then_some(true))
        .or_else(|| imagenes_por_nombre(id));

    let razona = parametros
        .as_ref()
        .map(|p| p.iter().any(|s| matches!(s.as_str(), "reasoning" | "include_reasoning" | "reasoning_effort")))
        .or_else(|| bandera("reasoning"))
        .or_else(|| bandera("thinking"))
        .or_else(|| m.get("thinking").and_then(Value::as_bool))
        .or_else(|| en_caps(&["thinking", "reasoning"]).then_some(true));

    // OpenRouter da USD por token (en texto); Together, DeepInfra y models.dev, por millón.
    let precio = m.get("pricing");
    let (costo_entrada, costo_salida) = match precio.filter(|p| p.get("prompt").is_some() || p.get("completion").is_some()) {
        Some(p) => (por_millon(p.get("prompt")), por_millon(p.get("completion"))),
        None => match precio.or_else(|| m.pointer("/metadata/pricing")).or_else(|| m.get("cost")) {
            Some(p) => (
                p.get("input").or_else(|| p.get("input_tokens")).and_then(numero).filter(|x| *x >= 0.0),
                p.get("output").or_else(|| p.get("output_tokens")).and_then(numero).filter(|x| *x >= 0.0),
            ),
            None => (None, None),
        },
    };

    let contexto = ["context_length", "context_window", "max_context_length", "inputTokenLimit", "max_model_len", "max_input_tokens"]
        .iter()
        .find_map(|k| m.get(*k).and_then(entero))
        .or_else(|| ["/top_provider/context_length", "/limit/context", "/metadata/context_length"].iter().find_map(|p| m.pointer(p).and_then(entero)));

    let lanzado_ms = ["created", "created_at", "release_date", "released"]
        .iter()
        .find_map(|k| m.get(*k).and_then(ms_de))
        .or_else(|| m.pointer("/time/released").and_then(ms_de));

    let estado = texto(m, &["status", "stage"]).unwrap_or("").to_lowercase();
    let obsoleto = m.get("deprecated").and_then(Value::as_bool) == Some(true)
        || m.get("deprecation").is_some_and(|d| !d.is_null() && d.as_bool() != Some(false));
    let beta = ESTADOS_BETA.contains(&estado.as_str()) || obsoleto || beta_por_nombre(id);

    Some(Modelo {
        id: id.to_string(),
        nombre: nombre.to_string(),
        herramientas,
        imagenes,
        razona,
        costo_entrada,
        costo_salida,
        contexto,
        lanzado_ms,
        beta,
    })
}

/// Gemini nombra sus modelos «models/gemini-…»; en la configuración va sin eso.
fn sin_models(s: &str) -> &str {
    let s = s.trim();
    s.strip_prefix("models/").unwrap_or(s).trim()
}

/// El primer texto no vacío entre esas claves.
fn texto<'a>(m: &'a Value, claves: &[&str]) -> Option<&'a str> {
    claves.iter().find_map(|k| m.get(*k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()))
}

/// Una lista de textos, en minúsculas (`None` si no es una lista).
fn textos(v: Option<&Value>) -> Option<Vec<String>> {
    Some(v?.as_array()?.iter().filter_map(Value::as_str).map(str::to_lowercase).collect())
}

/// Un número, aunque venga como texto («0.0000004»).
pub(crate) fn numero(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str()?.trim().parse().ok()).filter(|x: &f64| x.is_finite())
}

fn entero(v: &Value) -> Option<u64> {
    numero(v).filter(|x| *x >= 0.0).map(|x| x as u64)
}

/// USD por token → por millón (redondeado para no arrastrar decimales de más).
fn por_millon(v: Option<&Value>) -> Option<f64> {
    numero(v?).filter(|x| *x >= 0.0).map(|x| (x * 1e12).round() / 1e6)
}

/// Una fecha en ms Unix: número en segundos o en ms, o texto («2025-09-29», «2025-09-29T10:00:00Z»).
pub(crate) fn ms_de(v: &Value) -> Option<u64> {
    let ms = match v {
        Value::String(s) => s.trim().parse::<f64>().ok().map(segundos_o_ms).or_else(|| fecha_ms(s))?,
        _ => segundos_o_ms(numero(v)?),
    };
    (ms >= FECHA_MINIMA_MS).then_some(ms)
}

fn segundos_o_ms(n: f64) -> u64 {
    if n < 1e11 { (n * 1000.0) as u64 } else { n as u64 }
}

/// «AAAA-MM-DD» con hora opcional (RFC 3339) → ms Unix. La zona horaria se ignora: para ordenar por novedad sobra.
pub(crate) fn fecha_ms(texto: &str) -> Option<u64> {
    let t = texto.trim();
    let num = |a: usize, b: usize| -> Option<i64> { t.get(a..b)?.parse().ok() };
    let (a, m, d) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    if t.get(4..5) != Some("-") || t.get(7..8) != Some("-") || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let (h, mi, s) = match t.get(10..11) {
        Some("T" | "t" | " ") => (num(11, 13).unwrap_or(0), num(14, 16).unwrap_or(0), num(17, 19).unwrap_or(0)),
        _ => (0, 0, 0),
    };
    let segundos = dias_desde_1970(a, m, d) * 86_400 + h * 3_600 + mi * 60 + s;
    (segundos >= 0).then(|| segundos as u64 * 1000)
}

/// Días desde el 1-1-1970 (calendario gregoriano).
fn dias_desde_1970(a: i64, m: i64, d: i64) -> i64 {
    let a = if m <= 2 { a - 1 } else { a };
    let era = a.div_euclid(400);
    let del_era = a - era * 400;
    let del_ano = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146_097 + del_era * 365 + del_era / 4 - del_era / 100 + del_ano - 719_468
}

#[cfg(test)]
mod pruebas {
    use std::collections::HashMap;

    use nucleo::modelos::recomendado;
    use serde_json::json;

    use super::*;

    fn buscar<'a>(lista: &'a [Modelo], id: &str) -> &'a Modelo {
        lista.iter().find(|m| m.id == id).unwrap_or_else(|| panic!("falta {id} en {lista:#?}"))
    }

    #[test]
    fn openai() {
        let v = json!({"object":"list","data":[
            {"id":"gpt-4.1-mini","object":"model","created":1744316542,"owned_by":"system"},
            {"id":"text-embedding-3-small","object":"model","created":1705948997,"owned_by":"system"},
            {"id":"tts-1","object":"model","created":1681940951,"owned_by":"openai-internal"},
            {"id":"o3-mini","object":"model","created":1737146383,"owned_by":"system"}]});
        let l = catalogo_de_lista(&v);
        assert_eq!(l.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["gpt-4.1-mini", "o3-mini", "text-embedding-3-small", "tts-1"]);
        let m = buscar(&l, "gpt-4.1-mini");
        assert_eq!((m.nombre.as_str(), m.imagenes, m.herramientas, m.lanzado_ms), ("gpt-4.1-mini", Some(true), None, Some(1_744_316_542_000)));
        assert_eq!(buscar(&l, "o3-mini").imagenes, None, "o3-mini no ve imágenes");
        assert_eq!(recomendado(&l, &HashMap::new()).as_deref(), Some("gpt-4.1-mini"));
    }

    #[test]
    fn openrouter() {
        let v = json!({"data":[
            {"id":"openai/gpt-5-mini","name":"OpenAI: GPT-5 Mini","created":1754587413,"context_length":400000,
             "architecture":{"modality":"text+image->text","input_modalities":["file","image","text"],"output_modalities":["text"]},
             "pricing":{"prompt":"0.00000025","completion":"0.000002","request":"0","image":"0"},
             "top_provider":{"context_length":400000,"max_completion_tokens":128000,"is_moderated":true},
             "supported_parameters":["include_reasoning","max_tokens","reasoning","response_format","tool_choice","tools"]},
            {"id":"anthropic/claude-opus-5-5","name":"Anthropic: Claude Opus 5.5","created":1795000000,"context_length":200000,
             "architecture":{"input_modalities":["image","text"],"output_modalities":["text"]},
             "pricing":{"prompt":"0.000015","completion":"0.000075"},"supported_parameters":["reasoning","tools"]},
            {"id":"meta-llama/llama-3.2-3b-instruct","name":"Meta: Llama 3.2 3B Instruct","created":1727222400,"context_length":131072,
             "architecture":{"modality":"text->text"},"pricing":{"prompt":"0.00000002","completion":"0.00000002"},
             "supported_parameters":["max_tokens","temperature","tools"]},
            {"id":"google/gemini-2.5-flash-image","name":"Google: Gemini 2.5 Flash Image","created":1756218977,
             "architecture":{"input_modalities":["image","text"],"output_modalities":["image","text"]},"pricing":{"prompt":"0.0000003","completion":"0.0000025"},
             "supported_parameters":["max_tokens"]},
            {"id":"openrouter/auto","name":"Auto Router","pricing":{"prompt":"-1","completion":"-1"}}]});
        let l = catalogo_de_lista(&v);
        let m = buscar(&l, "openai/gpt-5-mini");
        assert_eq!(m.nombre, "OpenAI: GPT-5 Mini");
        assert_eq!((m.costo_entrada, m.costo_salida), (Some(0.25), Some(2.0)));
        assert_eq!((m.herramientas, m.imagenes, m.razona, m.contexto), (Some(true), Some(true), Some(true), Some(400_000)));
        assert_eq!(m.lanzado_ms, Some(1_754_587_413_000));
        let p = buscar(&l, "meta-llama/llama-3.2-3b-instruct");
        assert_eq!((p.imagenes, p.razona, p.costo_salida), (Some(false), Some(false), Some(0.02)));
        assert_eq!(buscar(&l, "openrouter/auto").costo_salida, None, "precio negativo: no se sabe");
        assert_eq!(buscar(&l, "google/gemini-2.5-flash-image").herramientas, Some(false));
        assert_eq!(recomendado(&l, &HashMap::new()).as_deref(), Some("openai/gpt-5-mini"));
    }

    #[test]
    fn mistral() {
        let v = json!({"object":"list","data":[
            {"id":"mistral-small-latest","object":"model","created":1756000000,"owned_by":"mistralai","name":"mistral-small-2506",
             "capabilities":{"completion_chat":true,"completion_fim":false,"function_calling":true,"fine_tuning":false,"vision":true,"classification":false},
             "max_context_length":131072,"deprecation":null,"type":"base"},
            {"id":"mistral-embed","object":"model","capabilities":{"completion_chat":false,"function_calling":false,"vision":false},"max_context_length":8192},
            {"id":"open-mistral-7b","object":"model","capabilities":{"completion_chat":true,"function_calling":true,"vision":false},
             "max_context_length":32768,"deprecation":"2025-03-30T12:00:00Z"}]});
        let l = catalogo_de_lista(&v);
        let m = buscar(&l, "mistral-small-latest");
        assert_eq!((m.nombre.as_str(), m.herramientas, m.imagenes, m.contexto, m.beta), ("mistral-small-2506", Some(true), Some(true), Some(131_072), false));
        assert_eq!(buscar(&l, "mistral-embed").herramientas, Some(false));
        let viejo = buscar(&l, "open-mistral-7b");
        assert!(viejo.beta && viejo.imagenes == Some(false));
        assert_eq!(recomendado(&l, &HashMap::new()).as_deref(), Some("mistral-small-latest"));
    }

    /// Lo que da Groq: solo ids, contexto y si está activo (caso d).
    #[test]
    fn groq() {
        let v = json!({"object":"list","data":[
            {"id":"llama-3.1-8b-instant","object":"model","created":1693721698,"owned_by":"Meta","active":true,"context_window":131072},
            {"id":"llama-3.3-70b-versatile","object":"model","created":1733447754,"owned_by":"Meta","active":true,"context_window":131072},
            {"id":"meta-llama/llama-4-scout-17b-16e-instruct","object":"model","created":1743874824,"owned_by":"Meta","active":true,"context_window":131072},
            {"id":"whisper-large-v3","object":"model","created":1693721698,"owned_by":"OpenAI","active":true,"context_window":448},
            {"id":"qwen/qwen3-32b","object":"model","created":1748396646,"owned_by":"Alibaba Cloud","active":true,"context_window":131072},
            {"id":"gemma2-9b-it","object":"model","created":1693721698,"owned_by":"Google","active":false,"context_window":8192}]});
        let l = catalogo_de_lista(&v);
        assert_eq!(l.len(), 5, "el inactivo no se ofrece");
        assert_eq!(buscar(&l, "qwen/qwen3-32b").contexto, Some(131_072));
        assert_eq!(buscar(&l, "meta-llama/llama-4-scout-17b-16e-instruct").imagenes, Some(true));
        assert_eq!(buscar(&l, "llama-3.3-70b-versatile").imagenes, None);
        assert_eq!(recomendado(&l, &HashMap::new()).as_deref(), Some("meta-llama/llama-4-scout-17b-16e-instruct"));
    }

    #[test]
    fn gemini() {
        // Compatible con OpenAI.
        let l = catalogo_de_lista(&json!({"object":"list","data":[
            {"id":"models/gemini-2.5-flash","object":"model","owned_by":"google"},
            {"id":"models/gemini-2.5-pro","object":"model","owned_by":"google"},
            {"id":"models/gemini-embedding-001","object":"model","owned_by":"google"}]}));
        assert_eq!(l.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["gemini-2.5-flash", "gemini-2.5-pro", "gemini-embedding-001"]);
        assert_eq!(buscar(&l, "gemini-2.5-flash").imagenes, Some(true));
        assert_eq!(recomendado(&l, &HashMap::new()).as_deref(), Some("gemini-2.5-flash"));
        // La suya propia.
        let l = catalogo_de_lista(&json!({"models":[
            {"name":"models/gemini-2.5-flash","displayName":"Gemini 2.5 Flash","inputTokenLimit":1048576,
             "supportedGenerationMethods":["generateContent","countTokens","createCachedContent"],"thinking":true},
            {"name":"models/text-embedding-004","displayName":"Text Embedding 004","inputTokenLimit":2048,"supportedGenerationMethods":["embedContent"]}]}));
        let m = buscar(&l, "gemini-2.5-flash");
        assert_eq!((m.nombre.as_str(), m.contexto, m.razona), ("Gemini 2.5 Flash", Some(1_048_576), Some(true)));
        assert_eq!(buscar(&l, "text-embedding-004").herramientas, Some(false));
    }

    #[test]
    fn anthropic() {
        let l = catalogo_de_lista(&json!({"data":[
            {"type":"model","id":"claude-sonnet-4-5-20250929","display_name":"Claude Sonnet 4.5","created_at":"2025-09-29T00:00:00Z"},
            {"type":"model","id":"claude-3-5-haiku-20241022","display_name":"Claude Haiku 3.5","created_at":"2024-10-22T00:00:00Z"}],
            "has_more":false,"first_id":"claude-sonnet-4-5-20250929","last_id":"claude-3-5-haiku-20241022"}));
        let m = buscar(&l, "claude-sonnet-4-5-20250929");
        assert_eq!((m.nombre.as_str(), m.lanzado_ms, m.imagenes), ("Claude Sonnet 4.5", Some(1_759_104_000_000), Some(true)));
        assert_eq!(buscar(&l, "claude-3-5-haiku-20241022").lanzado_ms, Some(1_729_555_200_000));
        assert_eq!(recomendado(&l, &HashMap::new()).as_deref(), Some("claude-sonnet-4-5-20250929"));
    }

    #[test]
    fn locales_y_listas_simples() {
        // Ollama y LM Studio por su API compatible: solo ids.
        let l = catalogo_de_lista(&json!({"object":"list","data":[{"id":"llama3.2:latest","object":"model","created":1730000000,"owned_by":"library"}]}));
        assert_eq!((l[0].id.as_str(), l[0].nombre.as_str(), l[0].imagenes), ("llama3.2:latest", "llama3.2:latest", None));
        // LM Studio por la suya: tipo y contexto.
        let l = catalogo_de_lista(&json!({"object":"list","data":[
            {"id":"qwen2-vl-7b-instruct","object":"model","type":"vlm","max_context_length":32768,"capabilities":["tool_use"]},
            {"id":"text-embedding-nomic-embed-text-v1.5","object":"model","type":"embeddings"}]}));
        let m = buscar(&l, "qwen2-vl-7b-instruct");
        assert_eq!((m.imagenes, m.herramientas, m.contexto), (Some(true), Some(true), Some(32_768)));
        assert_eq!(buscar(&l, "text-embedding-nomic-embed-text-v1.5").herramientas, Some(false));
        // Ollama por la suya, con capacidades.
        let l = catalogo_de_lista(&json!({"models":[{"name":"qwen3","capabilities":["completion","tools","thinking"]},{"name":"llava:13b"}]}));
        let m = buscar(&l, "qwen3");
        assert_eq!((m.herramientas, m.razona), (Some(true), Some(true)));
        assert_eq!(buscar(&l, "llava:13b").imagenes, Some(true));
        // Una lista suelta, repetidos fuera.
        let l = catalogo_de_lista(&json!(["b", "a", "b", ""]));
        assert_eq!(l.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        assert!(catalogo_de_lista(&json!({"error":"no"})).is_empty());
    }

    #[test]
    fn together_y_deepinfra() {
        let l = catalogo_de_lista(&json!([
            {"id":"meta-llama/Llama-3.3-70B-Instruct-Turbo","object":"model","created":1733443200,"type":"chat","display_name":"Meta Llama 3.3 70B Instruct Turbo",
             "context_length":131072,"pricing":{"hourly":0,"input":0.88,"output":0.88,"base":0,"finetune":0}},
            {"id":"BAAI/bge-large-en-v1.5","object":"model","type":"embedding","pricing":{"input":0.02,"output":0}}]));
        let m = buscar(&l, "meta-llama/Llama-3.3-70B-Instruct-Turbo");
        assert_eq!((m.nombre.as_str(), m.costo_entrada, m.costo_salida, m.contexto), ("Meta Llama 3.3 70B Instruct Turbo", Some(0.88), Some(0.88), Some(131_072)));
        assert_eq!(buscar(&l, "BAAI/bge-large-en-v1.5").herramientas, Some(false));
        let l = catalogo_de_lista(&json!({"object":"list","data":[{"id":"deepseek-ai/DeepSeek-V3.2","object":"model",
            "metadata":{"context_length":163840,"pricing":{"input_tokens":0.27,"output_tokens":0.4},"tags":["vision"]}}]}));
        assert_eq!((l[0].costo_salida, l[0].contexto, l[0].imagenes), (Some(0.4), Some(163_840), Some(true)));
    }

    #[test]
    fn fechas() {
        assert_eq!(fecha_ms("1970-01-01"), Some(0));
        assert_eq!(fecha_ms("2025-09-29"), Some(1_759_104_000_000));
        assert_eq!(fecha_ms("2025-09-29T01:02:03.456+02:00"), Some(1_759_104_000_000 + 3_723_000));
        assert_eq!(fecha_ms("2025-02-24 00:00:00"), Some(1_740_355_200_000));
        assert_eq!(fecha_ms("ayer"), None);
        assert_eq!(fecha_ms("2025-13-01"), None);
        assert_eq!(ms_de(&json!(1_760_659_200_000u64)), Some(1_760_659_200_000));
        assert_eq!(ms_de(&json!(1_760_659_200)), Some(1_760_659_200_000));
        assert_eq!(ms_de(&json!("1760659200")), Some(1_760_659_200_000));
        assert_eq!(ms_de(&json!(0)), None, "relleno");
    }
}
