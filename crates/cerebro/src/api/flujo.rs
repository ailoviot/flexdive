//! Lo que llega del modelo: eventos SSE (`data: {...}`) y los trozos de `chat.completion.chunk` sumados en un
//! mensaje (texto, razonamiento y llamadas a herramientas por índice). Puro, con pruebas.

use std::collections::HashMap;

use anyhow::{Result, bail};
use serde_json::{Map, Value};

/// Lector de SSE línea a línea. Tolera servidores que no separan los eventos con una línea en blanco (cada `data:`
/// que ya es un JSON entero sale al momento) y respuestas sin SSE (un JSON entero: el servidor ignoró `stream`).
#[derive(Default)]
pub struct Sse {
    datos: Vec<String>,
    /// Llegó `data: [DONE]`.
    pub terminado: bool,
    eventos: usize,
    /// Líneas que no son de SSE (por si el cuerpo es un JSON entero).
    otras: String,
}

impl Sse {
    /// Una línea más; devuelve el evento si con ella quedó completo.
    pub fn linea(&mut self, l: &str) -> Option<Value> {
        if l.is_empty() {
            return self.despachar();
        }
        if l.starts_with(':') {
            return None;
        }
        if let Some(d) = l.strip_prefix("data:") {
            let d = d.strip_prefix(' ').unwrap_or(d);
            if d.trim() == "[DONE]" {
                self.terminado = true;
                return self.despachar();
            }
            self.datos.push(d.to_string());
            // Si ya es un JSON entero, no hace falta esperar a la línea en blanco.
            if let Ok(v) = serde_json::from_str::<Value>(&self.datos.join("\n")) {
                self.datos.clear();
                self.eventos += 1;
                return Some(v);
            }
            return None;
        }
        if ["event:", "id:", "retry:"].iter().any(|p| l.starts_with(p)) {
            return None;
        }
        if self.eventos == 0 && self.otras.len() < (8 << 20) {
            self.otras.push_str(l);
            self.otras.push('\n');
        }
        None
    }

    fn despachar(&mut self) -> Option<Value> {
        if self.datos.is_empty() {
            return None;
        }
        let junto = self.datos.join("\n");
        self.datos.clear();
        let v = serde_json::from_str::<Value>(&junto).ok()?;
        self.eventos += 1;
        Some(v)
    }

    /// Al acabar el cuerpo: lo que quedara pendiente, o el cuerpo entero si no era SSE.
    pub fn terminar(&mut self) -> Option<Value> {
        if let Some(v) = self.despachar() {
            return Some(v);
        }
        if self.eventos == 0 && !self.otras.trim().is_empty() {
            let v = serde_json::from_str::<Value>(self.otras.trim()).ok();
            self.otras.clear();
            return v;
        }
        None
    }
}

/// Una llamada a herramienta, tal como la va escribiendo el modelo.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Llamada {
    pub id: String,
    pub nombre: String,
    /// Los argumentos en JSON (texto), quizá a medias.
    pub argumentos: String,
    /// Otros campos que trajo y que hay que devolverle tal cual (p. ej. la firma de pensamiento de Gemini).
    pub extra: Map<String, Value>,
}

/// El mensaje del modelo sumado trozo a trozo.
#[derive(Debug, Default)]
pub struct Acumulado {
    pub texto: String,
    /// `reasoning_content` (DeepSeek, Kimi, Qwen): dentro de una misma orden se le devuelve con sus llamadas.
    pub razonamiento: String,
    pub llamadas: Vec<Llamada>,
    pub fin: Option<String>,
    /// Índice del proveedor → posición en `llamadas`.
    indices: HashMap<i64, usize>,
}

/// Qué cambió con un trozo.
#[derive(Clone, Debug, PartialEq)]
pub enum Novedad {
    Texto,
    /// Empezó una llamada nueva en esta posición.
    Llamada(usize),
    /// Crecieron los argumentos de la llamada en esta posición.
    Argumentos(usize),
}

impl Acumulado {
    /// Suma un trozo del stream (`delta`) o una respuesta entera (`message`). Un evento de error es un error.
    pub fn sumar(&mut self, v: &Value) -> Result<Vec<Novedad>> {
        if let Some(e) = v.get("error").filter(|e| !e.is_null()) {
            let m = e.get("message").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| e.to_string());
            bail!("el modelo respondió con un error: {m}");
        }
        let mut novedades = Vec::new();
        let Some(eleccion) = v.get("choices").and_then(Value::as_array).and_then(|c| c.first()) else {
            return Ok(novedades);
        };
        if let Some(f) = eleccion.get("finish_reason").and_then(Value::as_str) {
            self.fin = Some(f.to_string());
        }
        let Some(d) = eleccion.get("delta").or_else(|| eleccion.get("message")) else { return Ok(novedades) };
        let texto = match d.get("content") {
            Some(Value::String(s)) => s.clone(),
            // Algunos (Mistral con razonamiento) mandan partes: solo cuenta el texto.
            Some(Value::Array(partes)) => partes
                .iter()
                .filter(|p| p.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|p| p.get("text").and_then(Value::as_str))
                .collect(),
            _ => String::new(),
        };
        if !texto.is_empty() {
            self.texto.push_str(&texto);
            novedades.push(Novedad::Texto);
        }
        if let Some(r) = d.get("reasoning_content").and_then(Value::as_str) {
            self.razonamiento.push_str(r);
        }
        for tc in d.get("tool_calls").and_then(Value::as_array).into_iter().flatten() {
            let id = tc.get("id").and_then(Value::as_str).unwrap_or("");
            let posicion = self.posicion(tc.get("index").and_then(Value::as_i64), id);
            let posicion = match posicion {
                Some(p) => p,
                None => {
                    self.llamadas.push(Llamada::default());
                    let p = self.llamadas.len() - 1;
                    if let Some(i) = tc.get("index").and_then(Value::as_i64) {
                        self.indices.insert(i, p);
                    }
                    novedades.push(Novedad::Llamada(p));
                    p
                }
            };
            let ll = &mut self.llamadas[posicion];
            if !id.is_empty() && ll.id.is_empty() {
                ll.id = id.to_string();
            }
            let f = tc.get("function").cloned().unwrap_or_default();
            if let Some(n) = f.get("name").and_then(Value::as_str).filter(|n| !n.is_empty()) {
                if ll.nombre.is_empty() {
                    ll.nombre = n.to_string();
                } else if ll.nombre != n {
                    ll.nombre.push_str(n);
                }
            }
            match f.get("arguments") {
                Some(Value::String(a)) if !a.is_empty() => {
                    ll.argumentos.push_str(a);
                    novedades.push(Novedad::Argumentos(posicion));
                }
                // Hay quien manda los argumentos ya como objeto.
                Some(o @ Value::Object(_)) => {
                    ll.argumentos = o.to_string();
                    novedades.push(Novedad::Argumentos(posicion));
                }
                _ => {}
            }
            if let Some(o) = tc.as_object() {
                for (k, val) in o {
                    if !["index", "id", "type", "function"].contains(&k.as_str()) && !val.is_null() {
                        ll.extra.insert(k.clone(), val.clone());
                    }
                }
            }
        }
        Ok(novedades)
    }

    /// Dónde va el trozo de una llamada: por su índice; sin índice, por su id; sin nada, la última.
    fn posicion(&self, indice: Option<i64>, id: &str) -> Option<usize> {
        match indice {
            Some(i) => {
                let p = *self.indices.get(&i)?;
                // Mismo índice con otro id: es una llamada nueva (hay proveedores que repiten el índice 0).
                let otra = !id.is_empty() && !self.llamadas[p].id.is_empty() && self.llamadas[p].id != id;
                (!otra).then_some(p)
            }
            None if !id.is_empty() => self.llamadas.iter().position(|l| l.id == id),
            None => self.llamadas.len().checked_sub(1),
        }
    }
}

/// Quita lo que algunos modelos piensan en voz alta dentro del texto (`<think>…</think>`): no se dice ni se guarda.
pub fn quitar_pensamiento(texto: &str) -> String {
    let mut salida = String::new();
    let mut resto = texto;
    while let Some(i) = resto.find("<think>") {
        salida.push_str(&resto[..i]);
        match resto[i..].find("</think>") {
            Some(j) => resto = &resto[i + j + "</think>".len()..],
            None => {
                resto = "";
                break;
            }
        }
    }
    salida.push_str(resto);
    if salida.len() == texto.len() { salida } else { salida.trim().to_string() }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use serde_json::json;

    fn eventos(lineas: &[&str]) -> Vec<Value> {
        let mut s = Sse::default();
        let mut v: Vec<Value> = lineas.iter().filter_map(|l| s.linea(l)).collect();
        v.extend(s.terminar());
        v
    }

    #[test]
    fn sse_normal_sin_separar_y_partido() {
        let v = eventos(&[": keep-alive", "data: {\"a\":1}", "", "event: x", "data: {\"a\":2}", "data: [DONE]"]);
        assert_eq!(v, vec![json!({"a":1}), json!({"a":2})]);
        // Un JSON partido en dos líneas «data:» sale al completarse.
        let v = eventos(&["data: {\"a\":", "data: 3}", ""]);
        assert_eq!(v, vec![json!({"a":3})]);
        // Sin «data: [DONE]» y sin línea final en blanco también vale.
        let mut s = Sse::default();
        assert_eq!(s.linea("data:{\"b\":1}"), Some(json!({"b":1})));
        assert!(!s.terminado);
        assert_eq!(s.linea("data: [DONE]"), None);
        assert!(s.terminado);
    }

    #[test]
    fn cuerpo_sin_sse() {
        let v = eventos(&["{", "\"choices\":[{\"message\":{\"content\":\"Hola\"}}]", "}"]);
        let mut a = Acumulado::default();
        a.sumar(&v[0]).unwrap();
        assert_eq!(a.texto, "Hola");
    }

    #[test]
    fn suma_texto_y_llamadas_por_indice() {
        let mut a = Acumulado::default();
        let trozos = [
            json!({"choices":[{"delta":{"role":"assistant","content":"Voy "}}]}),
            json!({"choices":[{"delta":{"content":"ya."}}]}),
            json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","type":"function","function":{"name":"mcp__manos__abrir","arguments":""}}]}}]}),
            json!({"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"objetivo\":"}}]}}]}),
            json!({"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"Paint\"}"}}]}}]}),
            json!({"choices":[{"delta":{"tool_calls":[{"index":1,"id":"c2","function":{"name":"ver_pantalla","arguments":"{}"}}]}}]}),
            json!({"choices":[{"delta":{},"finish_reason":"tool_calls"}]}),
            json!({"choices":[],"usage":{"total_tokens":9}}),
        ];
        let mut novedades = vec![];
        for t in &trozos {
            novedades.extend(a.sumar(t).unwrap());
        }
        assert_eq!(a.texto, "Voy ya.");
        assert_eq!(a.fin.as_deref(), Some("tool_calls"));
        assert_eq!(a.llamadas.len(), 2);
        assert_eq!((a.llamadas[0].id.as_str(), a.llamadas[0].nombre.as_str()), ("c1", "mcp__manos__abrir"));
        assert_eq!(a.llamadas[0].argumentos, "{\"objetivo\":\"Paint\"}");
        assert_eq!(a.llamadas[1].argumentos, "{}");
        assert!(novedades.contains(&Novedad::Llamada(0)) && novedades.contains(&Novedad::Llamada(1)));
        assert_eq!(novedades.iter().filter(|n| **n == Novedad::Argumentos(0)).count(), 2);
    }

    #[test]
    fn llamadas_sin_indice_repetidas_y_con_extra() {
        let mut a = Acumulado::default();
        // Sin índice, enteras de una vez (como algunos servidores locales), con la firma de Gemini.
        a.sumar(&json!({"choices":[{"delta":{"tool_calls":[
            {"id":"a","function":{"name":"esperar","arguments":{"segundos":1}},"extra_content":{"google":{"thought_signature":"xyz"}}},
            {"id":"b","function":{"name":"ver_pantalla","arguments":"{}"}}
        ]}}]}))
        .unwrap();
        assert_eq!(a.llamadas.len(), 2);
        assert_eq!(a.llamadas[0].argumentos, "{\"segundos\":1}");
        assert_eq!(a.llamadas[0].extra["extra_content"]["google"]["thought_signature"], "xyz");
        // Mismo índice 0 con otro id: es otra llamada.
        let mut a = Acumulado::default();
        a.sumar(&json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"x","function":{"name":"abrir","arguments":"{}"}}]}}]})).unwrap();
        a.sumar(&json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"y","function":{"name":"esperar","arguments":"{}"}}]}}]})).unwrap();
        assert_eq!(a.llamadas.iter().map(|l| l.nombre.as_str()).collect::<Vec<_>>(), ["abrir", "esperar"]);
        // El nombre repetido en cada trozo no se duplica.
        let mut a = Acumulado::default();
        a.sumar(&json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"x","function":{"name":"abrir","arguments":"{\"a\""}}]}}]})).unwrap();
        a.sumar(&json!({"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"name":"abrir","arguments":":1}"}}]}}]})).unwrap();
        assert_eq!((a.llamadas[0].nombre.as_str(), a.llamadas[0].argumentos.as_str()), ("abrir", "{\"a\":1}"));
    }

    #[test]
    fn razonamiento_partes_y_errores() {
        let mut a = Acumulado::default();
        a.sumar(&json!({"choices":[{"delta":{"reasoning_content":"Pienso"}}]})).unwrap();
        a.sumar(&json!({"choices":[{"delta":{"content":[{"type":"thinking","thinking":"x"},{"type":"text","text":"Listo."}]}}]})).unwrap();
        assert_eq!((a.razonamiento.as_str(), a.texto.as_str()), ("Pienso", "Listo."));
        let e = a.sumar(&json!({"error":{"message":"Rate limit"}})).unwrap_err();
        assert!(e.to_string().contains("Rate limit"));
    }

    #[test]
    fn sin_pensamiento_en_voz_alta() {
        assert_eq!(quitar_pensamiento("<think>a ver…</think>\n\nListo."), "Listo.");
        assert_eq!(quitar_pensamiento("Hecho.<think>sin cerrar"), "Hecho.");
        assert_eq!(quitar_pensamiento("Listo."), "Listo.");
    }
}
