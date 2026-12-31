//! Pruebas del adaptador por API contra un servidor simulado (HTTP en 127.0.0.1 con SSE enlatado) y unas manos
//! de mentira; las manos reales solo con `tools/list` y la herramienta inofensiva `esperar`.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;
use nucleo::EventoCerebro;
use serde_json::{Value, json};

use super::pasos::{Fin, informe};
use super::{Ajustes, Api, nombres_de_modelos};
use crate::http::Cortado;
use crate::mcp_cliente::{ClienteMcp, Herramienta, Imagen, ManosMcp, Respuesta};
use crate::{AlEvento, Captura, Cerebro, Pedido};

// ───────────── el servidor simulado ─────────────

enum Guion {
    /// Eventos SSE (espera en ms antes de cada uno, JSON del evento).
    Sse(Vec<(u64, String)>),
    Error(u32, String),
}

#[derive(Clone, Debug)]
struct Visto {
    metodo: String,
    ruta: String,
    cabeceras: String,
    cuerpo: Value,
}

struct Servidor {
    puerto: u16,
    vistos: Arc<Mutex<Vec<Visto>>>,
    conexiones: Arc<AtomicUsize>,
}

impl Servidor {
    fn nuevo(guiones: Vec<Guion>) -> Servidor {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let puerto = l.local_addr().unwrap().port();
        let cola = Arc::new(Mutex::new(VecDeque::from(guiones)));
        let vistos: Arc<Mutex<Vec<Visto>>> = Arc::default();
        let conexiones = Arc::new(AtomicUsize::new(0));
        let (v2, c2) = (vistos.clone(), conexiones.clone());
        thread::spawn(move || {
            for s in l.incoming() {
                let Ok(s) = s else { break };
                c2.fetch_add(1, Ordering::SeqCst);
                let (cola, vistos) = (cola.clone(), v2.clone());
                thread::spawn(move || {
                    let _ = atender(s, cola, vistos);
                });
            }
        });
        Servidor { puerto, vistos, conexiones }
    }

    fn url(&self) -> String {
        format!("http://127.0.0.1:{}/v1", self.puerto)
    }

    fn posts(&self) -> Vec<Visto> {
        self.vistos.lock().unwrap().iter().filter(|v| v.metodo == "POST").cloned().collect()
    }
}

fn atender(s: TcpStream, cola: Arc<Mutex<VecDeque<Guion>>>, vistos: Arc<Mutex<Vec<Visto>>>) -> std::io::Result<()> {
    s.set_nodelay(true)?;
    let mut escritor = s.try_clone()?;
    let mut lector = BufReader::new(s);
    loop {
        let mut cab = String::new();
        loop {
            let mut l = String::new();
            if lector.read_line(&mut l)? == 0 {
                return Ok(());
            }
            if l == "\r\n" {
                break;
            }
            cab.push_str(&l);
        }
        let primera = cab.lines().next().unwrap_or("").to_string();
        let mut partes = primera.split_whitespace();
        let (metodo, ruta) = (partes.next().unwrap_or("").to_string(), partes.next().unwrap_or("").to_string());
        let largo = cab
            .lines()
            .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|n| n.trim().parse::<usize>().unwrap_or(0)))
            .unwrap_or(0);
        let mut cuerpo = vec![0u8; largo];
        lector.read_exact(&mut cuerpo)?;
        vistos.lock().unwrap().push(Visto {
            metodo: metodo.clone(),
            ruta: ruta.clone(),
            cabeceras: cab.clone(),
            cuerpo: serde_json::from_slice(&cuerpo).unwrap_or(Value::Null),
        });
        match metodo.as_str() {
            "HEAD" => escritor.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n")?,
            "GET" => {
                let c = r#"{"object":"list","data":[{"id":"zeta-1"},{"id":"alfa-2"},{"id":"Beta"}]}"#;
                escritor.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{c}", c.len()).as_bytes())?;
            }
            _ => {
                let guion = cola.lock().unwrap().pop_front().unwrap_or(Guion::Error(500, "{\"error\":{\"message\":\"sin guion\"}}".into()));
                match guion {
                    Guion::Error(codigo, c) => {
                        escritor.write_all(
                            format!("HTTP/1.1 {codigo} Error\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{c}", c.len()).as_bytes(),
                        )?;
                    }
                    Guion::Sse(eventos) => {
                        escritor.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n")?;
                        let trozo = |w: &mut TcpStream, d: &str| w.write_all(format!("{:x}\r\n{d}\r\n", d.len()).as_bytes());
                        for (espera, ev) in eventos {
                            if espera > 0 {
                                thread::sleep(Duration::from_millis(espera));
                            }
                            trozo(&mut escritor, &format!("data: {ev}\n\n"))?;
                        }
                        trozo(&mut escritor, "data: [DONE]\n\n")?;
                        // El cierre del cuerpo llega aparte: la conexión debe seguir sirviendo igual.
                        escritor.flush()?;
                        thread::sleep(Duration::from_millis(20));
                        escritor.write_all(b"0\r\n\r\n")?;
                    }
                }
            }
        }
        escritor.flush()?;
    }
}

fn texto(t: &str) -> String {
    json!({"choices":[{"index":0,"delta":{"content":t}}]}).to_string()
}

fn llamada(i: usize, id: &str, nombre: &str) -> String {
    json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":i,"id":id,"type":"function","function":{"name":nombre,"arguments":""}}]}}]}).to_string()
}

fn args(i: usize, a: &str) -> String {
    json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":i,"function":{"arguments":a}}]}}]}).to_string()
}

fn fin(razon: &str) -> String {
    json!({"choices":[{"index":0,"delta":{},"finish_reason":razon}]}).to_string()
}

/// Una respuesta de texto en varios trozos.
fn respuesta(t: &str) -> Guion {
    let mut ev: Vec<(u64, String)> = t.split_inclusive(' ').map(|p| (5, texto(p))).collect();
    ev.push((0, fin("stop")));
    Guion::Sse(ev)
}

/// Una llamada con sus argumentos enteros.
fn una_llamada(antes: &str, nombre: &str, entrada: Value) -> Guion {
    let mut ev = vec![];
    if !antes.is_empty() {
        ev.push((5, texto(antes)));
    }
    ev.push((5, llamada(0, "c1", nombre)));
    ev.push((5, args(0, &entrada.to_string())));
    ev.push((0, fin("tool_calls")));
    Guion::Sse(ev)
}

/// Un plan escrito despacio: cada paso tarda `ms_por_paso` en llegar, en 6 trozos.
fn plan_despacio(pasos: &[Value], al_terminar: Option<&str>, ms_por_paso: u64) -> Guion {
    let mut ev = vec![(5, llamada(0, "plan1", "mcp__manos__hacer_pasos")), (5, args(0, "{\"pasos\":["))];
    for (i, p) in pasos.iter().enumerate() {
        let s = format!("{}{}", if i > 0 { "," } else { "" }, p);
        let letras: Vec<char> = s.chars().collect();
        let tam = letras.len().div_ceil(6);
        for t in letras.chunks(tam) {
            ev.push((ms_por_paso / 6, args(0, &t.iter().collect::<String>())));
        }
    }
    ev.push((10, args(0, "]")));
    if let Some(t) = al_terminar {
        ev.push((10, args(0, &format!(",\"al_terminar\":{}", json!(t)))));
    }
    ev.push((5, args(0, "}")));
    ev.push((0, fin("tool_calls")));
    Guion::Sse(ev)
}

// ───────────── unas manos de mentira ─────────────

const MARCO: &str = "Marco 1366×768 (x a la derecha, y hacia abajo). Ventana activa: «Prueba».";

#[derive(Default)]
struct ManosFalsas {
    /// Cuánto tarda cada paso de un plan.
    paso_ms: u64,
    llamadas: Mutex<Vec<(String, Value, Instant)>>,
}

fn dormir(ms: u64, cortado: &AtomicBool) -> Result<()> {
    let fin = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < fin {
        if cortado.load(Ordering::SeqCst) {
            return Err(Cortado.into());
        }
        thread::sleep(Duration::from_millis(2));
    }
    Ok(())
}

fn captura_falsa() -> Imagen {
    Imagen { tipo: "image/jpeg".into(), datos: "QUJD".into() }
}

impl ManosFalsas {
    /// Como las manos de verdad: valida el plan entero, lo hace en orden y para en el primer paso que falla.
    fn plan(&self, entrada: &Value, cortado: &AtomicBool) -> Result<Respuesta> {
        let pasos = entrada["pasos"].as_array().cloned().unwrap_or_default();
        let malos: Vec<String> = pasos
            .iter()
            .enumerate()
            .filter(|(_, p)| p["accion"] == "malo")
            .map(|(i, _)| format!("paso {}: no conozco la acción «malo»", i + 1))
            .collect();
        if !malos.is_empty() || pasos.is_empty() {
            let e = if pasos.is_empty() { "el plan no tiene pasos".to_string() } else { malos.join("\n") };
            return Ok(Respuesta::de_texto(format!("No se pudo: el plan tiene errores y no hice ningún paso.\n{e}"), true));
        }
        let inicio = Instant::now();
        let total = pasos.len();
        let mut lineas = vec![];
        for (i, p) in pasos.iter().enumerate() {
            let n = i + 1;
            match p["accion"].as_str().unwrap_or("") {
                "fallar" => {
                    dormir(self.paso_ms, cortado)?;
                    let m = "no apareció el control «Guardar» en 5 s".to_string();
                    lineas.push(format!("{n}. pulsar «Guardar» ✗ 5 s — {m}"));
                    let t = informe(&Fin::Fallo { n, motivo: m }, total, 0, &lineas, &format!("\n{MARCO}"));
                    return Ok(Respuesta { error: false, textos: vec![t], imagenes: vec![captura_falsa()] });
                }
                "lento" => {
                    dormir(3_000, cortado)?;
                    lineas.push(format!("{n}. lento ✓ 3 s"));
                }
                otra => {
                    dormir(self.paso_ms, cortado)?;
                    lineas.push(format!("{n}. {otra} «{}» ✓ 0,2 s", p["valor"].as_str().unwrap_or("")));
                }
            }
        }
        Ok(Respuesta::de_texto(informe(&Fin::Hecho, total, inicio.elapsed().as_millis() as u64, &lineas, ""), false))
    }

    fn nombres(&self) -> Vec<String> {
        self.llamadas.lock().unwrap().iter().map(|(n, e, _)| format!("{n} {e}")).collect()
    }
}

impl ManosMcp for ManosFalsas {
    fn herramientas(&self) -> Result<Vec<Herramienta>> {
        Ok(vec![
            Herramienta {
                nombre: "hacer_pasos".into(),
                descripcion: "Plan".into(),
                esquema: json!({"type":"object","properties":{"pasos":{"type":"array","items":{"$ref":"#/$defs/P"}}},"$defs":{"P":{"type":"object"}}}),
            },
            Herramienta { nombre: "ver_pantalla".into(), descripcion: "Captura".into(), esquema: json!({"type":"object"}) },
            Herramienta { nombre: "esperar".into(), descripcion: "Espera".into(), esquema: json!({"type":"object"}) },
        ])
    }

    fn instrucciones(&self) -> String {
        "Eres las manos de prueba.".into()
    }

    fn llamar(&self, nombre: &str, entrada: Value, cortado: &AtomicBool) -> Result<Respuesta> {
        self.llamadas.lock().unwrap().push((nombre.to_string(), entrada.clone(), Instant::now()));
        match nombre {
            "ver_pantalla" => Ok(Respuesta { error: false, textos: vec![MARCO.into()], imagenes: vec![captura_falsa()] }),
            "esperar" => {
                let s = entrada["segundos"].as_f64().unwrap_or(0.0);
                dormir((s * 1000.0) as u64, cortado)?;
                Ok(Respuesta::de_texto(format!("Esperé {s:.1} s."), false))
            }
            "hacer_pasos" => self.plan(&entrada, cortado),
            otra => Ok(Respuesta::de_texto(format!("No se pudo: no existe {otra}"), true)),
        }
    }

    fn viva(&self) -> bool {
        true
    }
}

// ───────────── ayudas ─────────────

fn ajustes(url: &str) -> Ajustes {
    Ajustes {
        url: url.into(),
        clave: Some("clave-de-prueba".into()),
        modelo: "modelo-prueba".into(),
        instrucciones: "Eres de prueba.".into(),
        ..Default::default()
    }
}

fn api_falsa(a: Ajustes, manos: Arc<ManosFalsas>) -> Api {
    Api::con_manos(a, Box::new(move |_| Ok(manos.clone() as Arc<dyn ManosMcp>)))
}

type Eventos = Receiver<(Instant, EventoCerebro)>;

fn oyente() -> (AlEvento, Eventos) {
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    (Box::new(move |e| {
        // Las señales de vida van aparte: aquí se compara lo que dice y hace.
        if !matches!(e, EventoCerebro::Piensa | EventoCerebro::Escribe(_)) {
            let _ = tx.lock().unwrap().send((Instant::now(), e));
        }
    }), rx)
}

/// Los eventos hasta el final del turno.
fn hasta_el_final(rx: &Eventos) -> Vec<(Instant, EventoCerebro)> {
    let mut v = vec![];
    while let Ok(e) = rx.recv_timeout(Duration::from_secs(20)) {
        let fin = matches!(e.1, EventoCerebro::Termino { .. } | EventoCerebro::Fallo(_));
        v.push(e);
        if fin {
            return v;
        }
    }
    panic!("el turno no terminó: {:?}", v.iter().map(|x| &x.1).collect::<Vec<_>>());
}

fn solo(v: &[(Instant, EventoCerebro)]) -> Vec<EventoCerebro> {
    v.iter().map(|x| x.1.clone()).collect()
}

fn pedir(api: &Api, texto: &str, captura: Option<Captura>) -> Eventos {
    let (o, rx) = oyente();
    api.pedir(Pedido { texto: texto.into(), captura }, o).unwrap();
    rx
}

fn sin_tiempo(e: &EventoCerebro) -> EventoCerebro {
    match e {
        EventoCerebro::Termino { respuesta, error, turnos, .. } => {
            EventoCerebro::Termino { respuesta: respuesta.clone(), error: *error, segundos: 0.0, turnos: *turnos }
        }
        otro => otro.clone(),
    }
}

// ───────────── pruebas ─────────────

#[test]
fn texto_solo_con_captura_y_clave() {
    let s = Servidor::nuevo(vec![respuesta("Hola, aquí estoy.")]);
    let api = api_falsa(ajustes(&s.url()), Arc::default());
    let c = Captura { jpeg: vec![0xFF, 0xD8, 0xFF], ancho: 1366, alto: 768, ventana_activa: "Chrome".into() };
    let ev = solo(&hasta_el_final(&pedir(&api, "hola", Some(c))));
    assert!(matches!(&ev[0], EventoCerebro::Listo { modelo, manos: true, .. } if modelo == "modelo-prueba"), "{ev:?}");
    assert_eq!(
        ev[1..].iter().map(sin_tiempo).collect::<Vec<_>>(),
        vec![
            EventoCerebro::Dice("Hola, aquí estoy.".into()),
            EventoCerebro::Termino { respuesta: "Hola, aquí estoy.".into(), error: false, segundos: 0.0, turnos: 1 },
        ]
    );
    let p = &s.posts()[0];
    assert_eq!(p.ruta, "/v1/chat/completions");
    assert!(p.cabeceras.contains("Authorization: Bearer clave-de-prueba"), "{}", p.cabeceras);
    assert_eq!(p.cuerpo["model"], "modelo-prueba");
    assert_eq!(p.cuerpo["stream"], true);
    let sistema = p.cuerpo["messages"][0]["content"].as_str().unwrap();
    assert!(sistema.starts_with("Eres de prueba.") && sistema.contains("Eres las manos de prueba."), "{sistema}");
    let usuario = &p.cuerpo["messages"][1]["content"];
    assert_eq!(usuario[1]["image_url"]["url"], "data:image/jpeg;base64,/9j/");
    assert_eq!(usuario[2]["text"], "hola");
    let nombres: Vec<&str> = p.cuerpo["tools"].as_array().unwrap().iter().map(|t| t["function"]["name"].as_str().unwrap()).collect();
    assert_eq!(nombres, ["mcp__manos__hacer_pasos", "mcp__manos__ver_pantalla", "mcp__manos__esperar"]);
    assert!(!p.cuerpo["tools"].to_string().contains("$ref"));
}

#[test]
fn ciclo_de_herramientas_como_claude_code() {
    let s = Servidor::nuevo(vec![una_llamada("Voy a mirar.", "mcp__manos__ver_pantalla", json!({})), respuesta("Listo.")]);
    let manos = Arc::new(ManosFalsas::default());
    let api = api_falsa(ajustes(&s.url()), manos.clone());
    let ev = solo(&hasta_el_final(&pedir(&api, "mira", None)));
    assert_eq!(
        ev[1..].iter().map(sin_tiempo).collect::<Vec<_>>(),
        vec![
            EventoCerebro::Dice("Voy a mirar.".into()),
            EventoCerebro::Usa { herramienta: "mcp__manos__ver_pantalla".into(), entrada: json!({}) },
            EventoCerebro::Resultado { error: false, texto: MARCO.into() },
            EventoCerebro::Dice("Listo.".into()),
            EventoCerebro::Termino { respuesta: "Listo.".into(), error: false, segundos: 0.0, turnos: 2 },
        ]
    );
    let posts = s.posts();
    assert_eq!(posts.len(), 2);
    let m = posts[1].cuerpo["messages"].as_array().unwrap().clone();
    // sistema, orden, asistente con la llamada, resultado, captura aparte.
    assert_eq!(m.len(), 5, "{m:#?}");
    assert_eq!(m[2]["role"], "assistant");
    assert_eq!(m[2]["content"], "Voy a mirar.");
    assert_eq!(m[2]["tool_calls"][0]["id"], "c1");
    assert_eq!(m[2]["tool_calls"][0]["function"]["name"], "mcp__manos__ver_pantalla");
    assert_eq!(m[3], json!({"role":"tool","tool_call_id":"c1","content":MARCO}));
    assert_eq!(m[4]["role"], "user");
    assert_eq!(m[4]["content"][1]["image_url"]["url"], "data:image/jpeg;base64,QUJD");
    // La conexión se reutiliza entre vueltas (keep-alive): un solo saludo TCP (y TLS en la vida real).
    assert_eq!(s.conexiones.load(Ordering::SeqCst), 1);

}

/// Cuánto adelanta hacer los pasos mientras el modelo escribe el plan: 4 pasos, cada uno tarda 300 ms en llegar
/// (≈ 25 «tokens» a 80 por segundo) y 250 ms en hacerse.
#[test]
fn pasos_al_vuelo_adelantan_y_el_informe_es_el_mismo() {
    let pasos: Vec<Value> = [("abrir", "Paint"), ("esperar_ventana", "Paint"), ("escribir", "hola"), ("teclas", "ctrl+s")]
        .iter()
        .map(|(a, v)| json!({"accion": a, "valor": v}))
        .collect();
    let medir = |al_vuelo: bool| {
        let s = Servidor::nuevo(vec![plan_despacio(&pasos, Some("Listo."), 300), respuesta("Listo.")]);
        let manos = Arc::new(ManosFalsas { paso_ms: 250, ..Default::default() });
        let mut a = ajustes(&s.url());
        a.pasos_al_vuelo = al_vuelo;
        let api = api_falsa(a, manos.clone());
        let t0 = Instant::now();
        let ev = hasta_el_final(&pedir(&api, "abre Paint y guarda", None));
        let resultado = ev.iter().find(|e| matches!(e.1, EventoCerebro::Resultado { .. })).unwrap();
        let fin = ev.last().unwrap();
        (resultado.0 - t0, fin.0 - t0, solo(&ev), s.posts().len(), manos.nombres())
    };
    let (con, con_fin, ev_con, posts_con, llamadas_con) = medir(true);
    let (sin, sin_fin, ev_sin, _, llamadas_sin) = medir(false);
    eprintln!(
        "Plan de 4 pasos (300 ms en llegar cada uno, 250 ms en hacerse): resultado a los {} ms al vuelo y a los {} ms \
         esperando el plan entero: adelanta {} ms. Fin del turno: {} ms y {} ms.",
        con.as_millis(),
        sin.as_millis(),
        sin.as_millis() as i64 - con.as_millis() as i64,
        con_fin.as_millis(),
        sin_fin.as_millis()
    );
    assert!(con + Duration::from_millis(500) < sin, "al vuelo {con:?}, entero {sin:?}");
    // Al vuelo: un plan de un paso por cada paso; entero: una llamada con los 4.
    assert_eq!(llamadas_con.len(), 4, "{llamadas_con:?}");
    assert!(llamadas_con.iter().all(|l| l.starts_with("hacer_pasos {\"pasos\":[{")));
    assert_eq!(llamadas_sin.len(), 1);
    // Los mismos eventos, con la entrada completa (con al_terminar) y un informe con el mismo formato.
    let usa = |ev: &[EventoCerebro]| ev.iter().find(|e| matches!(e, EventoCerebro::Usa { .. })).cloned().unwrap();
    assert_eq!(usa(&ev_con), usa(&ev_sin));
    assert_eq!(
        usa(&ev_con),
        EventoCerebro::Usa { herramienta: "mcp__manos__hacer_pasos".into(), entrada: json!({"pasos": pasos, "al_terminar": "Listo."}) }
    );
    let informe_de = |ev: &[EventoCerebro]| match ev.iter().find(|e| matches!(e, EventoCerebro::Resultado { .. })) {
        Some(EventoCerebro::Resultado { error: false, texto }) => texto.clone(),
        otro => panic!("{otro:?}"),
    };
    let (a, b) = (informe_de(&ev_con), informe_de(&ev_sin));
    assert!(a.starts_with("Hecho: 4 pasos en ") && b.starts_with("Hecho: 4 pasos en "), "{a}\n{b}");
    let lineas = |t: &str| t.lines().skip(1).map(str::to_string).collect::<Vec<_>>();
    assert_eq!(lineas(&a), lineas(&b));
    assert_eq!(lineas(&a)[3], "4. teclas «ctrl+s» ✓ 0,2 s");
    // Con al_terminar y el plan entero, el turno se cierra sin otra vuelta (la sesión ya dijo «Listo.»).
    assert_eq!(posts_con, 1);
    assert!(matches!(ev_con.last(), Some(EventoCerebro::Termino { respuesta, error: false, turnos: 1, .. }) if respuesta.is_empty()));
}

#[test]
fn sin_cierre_anticipado_hay_otra_vuelta() {
    let pasos = [json!({"accion":"abrir","valor":"Paint"})];
    let s = Servidor::nuevo(vec![plan_despacio(&pasos, Some("Listo."), 30), respuesta("Listo.")]);
    let mut a = ajustes(&s.url());
    a.cerrar_con_al_terminar = false;
    let api = api_falsa(a, Arc::new(ManosFalsas { paso_ms: 10, ..Default::default() }));
    let ev = solo(&hasta_el_final(&pedir(&api, "abre Paint", None)));
    assert_eq!(s.posts().len(), 2);
    assert!(matches!(ev.last(), Some(EventoCerebro::Termino { respuesta, turnos: 2, .. }) if respuesta == "Listo."));
    // Tras el cierre anticipado la conversación queda con la respuesta dicha (lo comprueba la orden siguiente).
    let s = Servidor::nuevo(vec![plan_despacio(&pasos, Some("Hecho."), 30), respuesta("Vale.")]);
    let api = api_falsa(ajustes(&s.url()), Arc::new(ManosFalsas { paso_ms: 10, ..Default::default() }));
    hasta_el_final(&pedir(&api, "abre Paint", None));
    hasta_el_final(&pedir(&api, "gracias", None));
    let m = s.posts()[1].cuerpo["messages"].as_array().unwrap().clone();
    assert_eq!(m[m.len() - 2], json!({"role":"assistant","content":"Hecho."}));
    assert_eq!(m[m.len() - 1], json!({"role":"user","content":"gracias"}));
}

#[test]
fn un_paso_que_falla_para_el_plan() {
    let pasos = [
        json!({"accion":"abrir","valor":"Bloc"}),
        json!({"accion":"fallar"}),
        json!({"accion":"escribir","valor":"no"}),
    ];
    let s = Servidor::nuevo(vec![plan_despacio(&pasos, Some("Listo."), 60), respuesta("No encontré Guardar.")]);
    let manos = Arc::new(ManosFalsas { paso_ms: 20, ..Default::default() });
    let api = api_falsa(ajustes(&s.url()), manos.clone());
    let ev = solo(&hasta_el_final(&pedir(&api, "guarda", None)));
    let texto = ev
        .iter()
        .find_map(|e| match e {
            EventoCerebro::Resultado { error: false, texto } => Some(texto.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        texto,
        format!(
            "Falló el paso 2 de 3: no apareció el control «Guardar» en 5 s. No hice el paso 3. Mira la captura y sigue desde ahí.\n\
             1. abrir «Bloc» ✓ 0,2 s\n2. pulsar «Guardar» ✗ 5 s — no apareció el control «Guardar» en 5 s\n{MARCO}"
        )
    );
    assert_eq!(manos.nombres().len(), 2, "el paso 3 no se hizo: {:?}", manos.nombres());
    assert!(matches!(ev.last(), Some(EventoCerebro::Termino { respuesta, turnos: 2, .. }) if respuesta == "No encontré Guardar."));
    // La captura del fallo llega al modelo en un mensaje aparte.
    let m = s.posts()[1].cuerpo["messages"].as_array().unwrap().clone();
    assert_eq!(m.last().unwrap()["content"][1]["image_url"]["url"], "data:image/jpeg;base64,QUJD");
}

#[test]
fn un_plan_mal_escrito_no_hace_nada() {
    // El primer paso no vale: no se hace ninguno y las manos dicen todos los errores del plan entero.
    let pasos = [json!({"accion":"malo"}), json!({"accion":"abrir","valor":"x"}), json!({"accion":"malo"})];
    let s = Servidor::nuevo(vec![plan_despacio(&pasos, None, 30), respuesta("Perdón.")]);
    let manos = Arc::new(ManosFalsas { paso_ms: 10, ..Default::default() });
    let api = api_falsa(ajustes(&s.url()), manos.clone());
    let ev = solo(&hasta_el_final(&pedir(&api, "x", None)));
    assert!(ev.contains(&EventoCerebro::Resultado {
        error: true,
        texto: "No se pudo: el plan tiene errores y no hice ningún paso.\npaso 1: no conozco la acción «malo»\npaso 3: no conozco la acción «malo»".into()
    }));
    let n = manos.nombres();
    assert_eq!(n.len(), 2, "{n:?}");
    assert!(n[1].contains("\"valor\":\"x\""), "el plan entero, una sola vez: {n:?}");

    // Un paso mal escrito más adelante: lo de antes ya se hizo; se cuenta como un fallo en ese paso, con captura.
    let pasos = [json!({"accion":"abrir","valor":"x"}), json!({"accion":"malo"}), json!({"accion":"abrir","valor":"y"})];
    let s = Servidor::nuevo(vec![plan_despacio(&pasos, None, 30), respuesta("Perdón.")]);
    let manos = Arc::new(ManosFalsas { paso_ms: 10, ..Default::default() });
    let api = api_falsa(ajustes(&s.url()), manos.clone());
    let ev = solo(&hasta_el_final(&pedir(&api, "x", None)));
    let texto = ev.iter().find_map(|e| if let EventoCerebro::Resultado { texto, .. } = e { Some(texto.clone()) } else { None }).unwrap();
    assert!(
        texto.starts_with("Falló el paso 2 de 3: no conozco la acción «malo». No hice el paso 3. Mira la captura y sigue desde ahí.\n1. abrir «x»"),
        "{texto}"
    );
    assert!(texto.ends_with(MARCO), "{texto}");
    assert_eq!(manos.nombres().iter().filter(|n| n.starts_with("ver_pantalla")).count(), 1);
}

#[test]
fn modelo_sin_imagenes_se_repite_sin_ellas_y_se_recuerda() {
    let error = r#"{"error":{"message":"Invalid content type. image_url is only supported by certain models.","type":"invalid_request_error"}}"#;
    let s = Servidor::nuevo(vec![
        Guion::Error(400, error.into()),
        una_llamada("", "mcp__manos__ver_pantalla", json!({})),
        respuesta("Veo el escritorio."),
        respuesta("Listo."),
    ]);
    let api = api_falsa(ajustes(&s.url()), Arc::new(ManosFalsas::default()));
    let c = || Captura { jpeg: vec![0xFF, 0xD8, 0xFF], ancho: 1366, alto: 768, ventana_activa: "Chrome".into() };
    let ev = solo(&hasta_el_final(&pedir(&api, "qué ves", Some(c()))));
    assert!(matches!(ev.last(), Some(EventoCerebro::Termino { respuesta, error: false, .. }) if respuesta == "Veo el escritorio."), "{ev:?}");
    assert!(api.sin_imagenes());
    let posts = s.posts();
    assert_eq!(posts.len(), 3);
    assert!(posts[0].cuerpo.to_string().contains("image_url"));
    for p in &posts[1..] {
        assert!(!p.cuerpo.to_string().contains("image_url"), "{}", p.cuerpo);
    }
    // Queda el texto del marco y la ventana activa; y de ver_pantalla, su texto.
    let usuario = posts[1].cuerpo["messages"][1]["content"].as_str().unwrap().to_string();
    assert!(usuario.contains("Marco 1366×768") && usuario.contains("Ventana activa: «Chrome»") && usuario.ends_with("qué ves"), "{usuario}");
    let herramienta = posts[2].cuerpo["messages"].as_array().unwrap().iter().find(|m| m["role"] == "tool").cloned().unwrap();
    assert!(herramienta["content"].as_str().unwrap().starts_with(MARCO));
    // La orden siguiente ya va sin imágenes desde el principio: no se paga el error otra vez.
    hasta_el_final(&pedir(&api, "y ahora", Some(c())));
    let posts = s.posts();
    assert_eq!(posts.len(), 4);
    assert!(!posts[3].cuerpo.to_string().contains("image_url"));
}

#[test]
fn errores_de_la_api_cierran_el_turno() {
    let s = Servidor::nuevo(vec![Guion::Error(401, r#"{"error":{"message":"Incorrect API key provided"}}"#.into())]);
    let api = api_falsa(ajustes(&s.url()), Arc::default());
    let ev = solo(&hasta_el_final(&pedir(&api, "hola", None)));
    assert!(
        matches!(ev.last(), Some(EventoCerebro::Termino { respuesta, error: true, .. }) if respuesta.contains("401") && respuesta.contains("Incorrect API key")),
        "{ev:?}"
    );
    // Un error dentro del flujo (OpenRouter los manda así).
    let s = Servidor::nuevo(vec![Guion::Sse(vec![(0, texto("Vo")), (0, json!({"error":{"message":"Provider overloaded"}}).to_string())])]);
    let api = api_falsa(ajustes(&s.url()), Arc::default());
    let ev = solo(&hasta_el_final(&pedir(&api, "hola", None)));
    assert!(matches!(ev.last(), Some(EventoCerebro::Termino { respuesta, error: true, .. }) if respuesta.contains("Provider overloaded")), "{ev:?}");
    // Sin servidor.
    let api = api_falsa(ajustes("http://127.0.0.1:9/v1"), Arc::default());
    let ev = solo(&hasta_el_final(&pedir(&api, "hola", None)));
    assert!(matches!(ev.last(), Some(EventoCerebro::Termino { error: true, .. })), "{ev:?}");
}

#[test]
fn lo_que_dices_mientras_trabaja_entra_en_la_vuelta_siguiente() {
    let s = Servidor::nuevo(vec![una_llamada("", "mcp__manos__esperar", json!({"segundos": 0.4})), respuesta("Hecho, en azul.")]);
    let api = api_falsa(ajustes(&s.url()), Arc::new(ManosFalsas::default()));
    let rx = pedir(&api, "pinta un círculo", None);
    // En cuanto empieza a usar la herramienta, se le dice algo más.
    loop {
        let (_, e) = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        if matches!(e, EventoCerebro::Usa { .. }) {
            break;
        }
    }
    api.agregar("y que sea azul".into()).unwrap();
    let ev = solo(&hasta_el_final(&rx));
    assert_eq!(ev.iter().filter(|e| matches!(e, EventoCerebro::Termino { .. })).count(), 1);
    let m = s.posts()[1].cuerpo["messages"].as_array().unwrap().clone();
    assert_eq!(m[3]["role"], "tool");
    assert_eq!(m[4], json!({"role":"user","content":"y que sea azul"}));
    // Ya terminó: lo que se diga ahora va como orden nueva.
    assert!(api.agregar("otra".into()).is_err());
}

#[test]
fn frenar_corta_al_instante_y_la_conversacion_sigue() {
    // Mientras escribe (un texto que tardaría 5 s).
    let lento: Vec<(u64, String)> = (0..50).map(|i| (100, texto(&format!("palabra{i} ")))).collect();
    let s = Servidor::nuevo(vec![Guion::Sse(lento), respuesta("Aquí sigo.")]);
    let api = api_falsa(ajustes(&s.url()), Arc::new(ManosFalsas::default()));
    let rx = pedir(&api, "cuéntame algo largo", None);
    thread::sleep(Duration::from_millis(350));
    let t = Instant::now();
    api.detener();
    let tardo = t.elapsed();
    eprintln!("Freno mientras el modelo escribe: {} ms", tardo.as_millis());
    assert!(tardo < Duration::from_millis(300), "{tardo:?}");
    let ev = solo(&hasta_el_final(&rx));
    assert!(matches!(ev.last(), Some(EventoCerebro::Termino { error: true, .. })));
    let ev = solo(&hasta_el_final(&pedir(&api, "sigue", None)));
    assert!(matches!(ev.last(), Some(EventoCerebro::Termino { respuesta, error: false, .. }) if respuesta == "Aquí sigo."));
    let m = s.posts()[1].cuerpo["messages"].as_array().unwrap().clone();
    assert_eq!(m[2]["role"], "assistant");
    assert!(m[2]["content"].as_str().unwrap().starts_with("palabra0 palabra1"));
    assert_eq!(m[3], json!({"role":"user","content":"[Request interrupted by user]\n\nsigue"}));

    // Mientras hace un paso de un plan: lo hecho queda en la conversación, con su resultado.
    let pasos = [json!({"accion":"abrir","valor":"Paint"}), json!({"accion":"lento"}), json!({"accion":"abrir","valor":"x"})];
    let s = Servidor::nuevo(vec![plan_despacio(&pasos, Some("Listo."), 30), respuesta("Vale.")]);
    let manos = Arc::new(ManosFalsas { paso_ms: 20, ..Default::default() });
    let api = api_falsa(ajustes(&s.url()), manos.clone());
    let rx = pedir(&api, "abre Paint", None);
    loop {
        let (_, e) = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        if matches!(e, EventoCerebro::Usa { .. }) {
            break;
        }
    }
    thread::sleep(Duration::from_millis(100));
    let t = Instant::now();
    api.detener();
    let tardo = t.elapsed();
    eprintln!("Freno mientras las manos hacen un paso: {} ms", tardo.as_millis());
    assert!(tardo < Duration::from_millis(300), "{tardo:?}");
    hasta_el_final(&rx);
    assert_eq!(manos.nombres().len(), 2, "el paso 3 no se hizo");
    hasta_el_final(&pedir(&api, "sigue", None));
    let m = s.posts()[1].cuerpo["messages"].as_array().unwrap().clone();
    assert_eq!(m[2]["tool_calls"][0]["function"]["arguments"], json!({"pasos": [pasos[0], pasos[1]]}).to_string());
    assert_eq!(m[3]["role"], "tool");
    assert!(m[3]["content"].as_str().unwrap().starts_with("Interrumpido: se hicieron 1 de 2 pasos"), "{}", m[3]);
    assert_eq!(m[4]["content"], "[Request interrupted by user]\n\nsigue");
}

#[test]
fn lista_de_modelos() {
    let s = Servidor::nuevo(vec![]);
    assert_eq!(super::modelos(&s.url(), Some("k")).unwrap(), ["alfa-2", "Beta", "zeta-1"]);
    let v = s.vistos.lock().unwrap()[0].clone();
    assert_eq!((v.metodo.as_str(), v.ruta.as_str()), ("GET", "/v1/models"));
    assert!(v.cabeceras.contains("Authorization: Bearer k"));
    assert_eq!(nombres_de_modelos(&json!({"models":[{"name":"llama3.2"},{"name":"qwen3"}]})), ["llama3.2", "qwen3"]);
    assert_eq!(nombres_de_modelos(&json!(["b", "a"])), ["a", "b"]);
    assert!(super::modelos("http://127.0.0.1:9/v1", None).is_err());
    let catalogo = super::catalogo(&s.url(), Some("k")).unwrap();
    assert_eq!(catalogo.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["alfa-2", "Beta", "zeta-1"]);
    assert!(super::catalogo("http://127.0.0.1:9/v1", None).is_err());
}

#[test]
fn preparar_calienta_la_conexion() {
    let s = Servidor::nuevo(vec![respuesta("Hola.")]);
    let api = api_falsa(ajustes(&s.url()), Arc::default());
    api.preparar();
    thread::sleep(Duration::from_millis(200));
    hasta_el_final(&pedir(&api, "hola", None));
    let vistos = s.vistos.lock().unwrap().clone();
    assert_eq!(vistos[0].metodo, "HEAD");
    // La orden usó la conexión ya abierta.
    assert_eq!(s.conexiones.load(Ordering::SeqCst), 1);
}

// ───────────── con las manos de verdad (solo tools/list y esperar) ─────────────

fn manos_reales() -> Option<PathBuf> {
    let raiz = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    [
        raiz.join("target").join("release").join("manos.exe"),
        raiz.join("target").join("debug").join("manos.exe"),
    ]
    .into_iter()
    .find(|p| p.exists())
}

#[test]
fn manos_reales_lista_y_esperar() {
    let Some(exe) = manos_reales() else {
        eprintln!("sin manos.exe: prueba saltada");
        return;
    };
    let carpeta = std::env::temp_dir().join("flexdive-pruebas-api");
    std::fs::create_dir_all(&carpeta).unwrap();
    let registro = carpeta.join("registro-api-pruebas.txt");
    let t = Instant::now();
    let manos = ClienteMcp::arrancar(&exe, &registro, Some(&carpeta)).unwrap();
    let lista = manos.herramientas().unwrap();
    eprintln!("Manos arrancadas y {} herramientas listadas en {} ms", lista.len(), t.elapsed().as_millis());
    let nombres: Vec<&str> = lista.iter().map(|h| h.nombre.as_str()).collect();
    for n in ["hacer_pasos", "ver_pantalla", "esperar", "pulsar_control", "poner_video", "ver_creacion", "cambiar_creacion"] {
        assert!(nombres.contains(&n), "{nombres:?}");
    }
    assert!(!manos.instrucciones().is_empty());
    // Las herramientas convertidas no llevan nada que algún proveedor rechace.
    let api = super::mensajes::herramientas_api(&lista);
    let texto = serde_json::to_string(&api).unwrap();
    for raro in ["$ref", "$defs", "$schema", "\"format\"", "additionalProperties", "[\"string\",\"null\"]"] {
        assert!(!texto.contains(raro), "{raro} en {texto}");
    }
    let plan = api.iter().find(|t| t["function"]["name"] == "mcp__manos__hacer_pasos").unwrap();
    assert_eq!(plan["function"]["parameters"]["properties"]["pasos"]["items"]["type"], "object", "{plan}");
    let nunca = AtomicBool::new(false);
    let r = manos.llamar("esperar", json!({"segundos": 0.1}), &nunca).unwrap();
    assert!(!r.error, "{r:?}");
    assert!(r.texto().starts_with("Esperé 0.1 s") || r.texto().starts_with("Ya está delante"), "{}", r.texto());
    // Argumentos que no encajan: el error vuelve como resultado (el modelo lo ve y corrige).
    let r = manos.llamar("esperar", json!({"segundos": "mucho"}), &nunca).unwrap();
    assert!(r.error, "{r:?}");
    manos.cerrar();
    assert!(!manos.viva());

    // Y el turno entero con el servidor simulado.
    let s = Servidor::nuevo(vec![una_llamada("", "mcp__manos__esperar", json!({"segundos": 0.1})), respuesta("Listo.")]);
    let mut a = ajustes(&s.url());
    a.manos = exe;
    a.registro = registro;
    a.carpeta = carpeta;
    let api = Api::nueva(a);
    api.preparar();
    let ev = solo(&hasta_el_final(&pedir(&api, "espera un momento", None)));
    assert!(matches!(&ev[0], EventoCerebro::Listo { manos: true, .. }), "{ev:?}");
    assert_eq!(ev[1], EventoCerebro::Usa { herramienta: "mcp__manos__esperar".into(), entrada: json!({"segundos": 0.1}) });
    assert!(matches!(&ev[2], EventoCerebro::Resultado { error: false, .. }), "{ev:?}");
    assert!(matches!(ev.last(), Some(EventoCerebro::Termino { respuesta, error: false, turnos: 2, .. }) if respuesta == "Listo."));
    let sistema = s.posts()[0].cuerpo["messages"][0]["content"].as_str().unwrap().to_string();
    assert!(sistema.contains("# Instrucciones de las manos (mcp__manos__*)"));
    api.descansar();
}

#[test]
fn varias_llamadas_en_un_mensaje_van_en_orden() {
    let plan = json!({"pasos":[{"accion":"abrir","valor":"Paint"},{"accion":"teclas","valor":"ctrl+n"}],"al_terminar":"Listo."});
    let s = Servidor::nuevo(vec![
        Guion::Sse(vec![
            (5, texto("Miro y abro.")),
            (5, llamada(0, "a", "mcp__manos__esperar")),
            (5, args(0, "{\"segundos\":0.2}")),
            (5, llamada(1, "b", "mcp__manos__hacer_pasos")),
            (30, args(1, &plan.to_string()[..20])),
            (30, args(1, &plan.to_string()[20..])),
            (0, fin("tool_calls")),
        ]),
        respuesta("Listo."),
    ]);
    let manos = Arc::new(ManosFalsas { paso_ms: 30, ..Default::default() });
    let api = api_falsa(ajustes(&s.url()), manos.clone());
    let ev = solo(&hasta_el_final(&pedir(&api, "abre Paint", None)));
    let tipos: Vec<String> = ev
        .iter()
        .map(|e| match e {
            EventoCerebro::Listo { .. } | EventoCerebro::Piensa | EventoCerebro::EscribeLargo | EventoCerebro::Escribe(_) => "Listo".to_string(),
            EventoCerebro::Dice(t) => format!("Dice {t}"),
            EventoCerebro::Usa { herramienta, .. } => format!("Usa {herramienta}"),
            EventoCerebro::Resultado { texto, .. } => format!("Resultado {}", texto.lines().next().unwrap_or("")),
            EventoCerebro::Termino { respuesta, .. } => format!("Termino {respuesta}"),
            EventoCerebro::Fallo(m) => format!("Fallo {m}"),
        })
        .collect();
    assert_eq!(tipos[..4], ["Listo", "Dice Miro y abro.", "Usa mcp__manos__esperar", "Resultado Esperé 0.2 s."], "{tipos:?}");
    assert_eq!(tipos[4], "Usa mcp__manos__hacer_pasos", "{tipos:?}");
    assert!(tipos[5].starts_with("Resultado Hecho: 2 pasos en "), "{tipos:?}");
    // Con más de una llamada en la vuelta también se cierra sin otra vuelta (todas salieron bien, sin capturas).
    assert_eq!(tipos[6], "Termino ", "{tipos:?}");
    assert_eq!(s.posts().len(), 1);
    let n = manos.nombres();
    assert!(n[0].starts_with("esperar") && n[1].starts_with("hacer_pasos") && n[2].starts_with("hacer_pasos"), "{n:?}");
    // Para la conversación: las dos llamadas con sus resultados, y la respuesta dicha.
    hasta_el_final(&pedir(&api, "gracias", None));
    let m = s.posts()[1].cuerpo["messages"].as_array().unwrap().clone();
    assert_eq!(m[2]["tool_calls"].as_array().unwrap().len(), 2);
    assert_eq!((m[3]["tool_call_id"].as_str(), m[4]["tool_call_id"].as_str()), (Some("a"), Some("b")));
    assert_eq!(m[5], json!({"role":"assistant","content":"Listo."}));
}
