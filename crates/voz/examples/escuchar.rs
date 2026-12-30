//! Prueba del oído en vivo: abre el micrófono y muestra lo que oye durante unos segundos.
//! cargo run -p voz --example escuchar -- <oido.exe> <modelo.bin> <silero.bin> [segundos] [texto para decir]
//! Con un texto, flexDive lo dice en voz alta a los 3 s (con el oído en modo «estoy hablando»): sirve para
//! comprobar que no se interrumpe con su propia voz (la cancelación de eco la quita del micrófono).
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use nucleo::Idioma;
use voz::oido::{hilos_recomendados, pista};
use voz::{AjustesOido, Boca, EventoOido, Oido};

/// El mismo reloj que las marcas de la fuente de prueba (`FLEXDIVE_OIDO_MARCAS`): para medir la demora.
fn reloj() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() % 1000.0)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(motor), Some(modelo), Some(detector)) = (args.get(1), args.get(2), args.get(3)) else {
        eprintln!("uso: escuchar <oido.exe> <modelo.bin> <silero.bin> [segundos] [texto para decir]");
        return;
    };
    let segundos: u64 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(15);
    let decir = args.get(5).cloned();
    // NOMBRE=«Aura»: a quién se llama.
    let nombre = std::env::var("NOMBRE").unwrap_or_else(|_| "Nova".into());
    let idioma = std::env::var("IDIOMA").unwrap_or_else(|_| "es".into());
    nucleo::paquetes::activar(Idioma::desde_codigo(&idioma).unwrap_or(Idioma::Es));
    let ajustes = AjustesOido {
        // HUELLA="<escucha.exe>;<modelo.onnx>": dice de quién es cada voz y aprende la de quien la llama.
        huella: std::env::var("HUELLA").ok().and_then(|r| r.split_once(';').map(|(e, m)| (PathBuf::from(e), PathBuf::from(m)))),
        motor: PathBuf::from(motor),
        modelo: PathBuf::from(modelo),
        detector: PathBuf::from(detector),
        // IDIOMA=ja: en qué idioma se oye.
        idioma: idioma.clone(),
        pista: pista(&idioma, &nombre),
        hilos: hilos_recomendados(),
        asistente: nombre.clone(),
        // SALIDA=«Altavoces (Realtek(R) Audio)»: habla por ahí y resta el eco de ahí. ECO_SALIDA cambia solo la del
        // eco (para reproducir el fallo de restar el eco de otra salida: ECO_SALIDA="").
        salida: std::env::var("ECO_SALIDA").or_else(|_| std::env::var("SALIDA")).unwrap_or_default(),
        // RAPIDO="<escucha.exe>;<carpeta del modelo>": el oído doble.
        rapido_basta: std::env::var_os("RAPIDO_BASTA").is_some(),
        rapido: std::env::var("RAPIDO")
            .ok()
            .and_then(|r| r.split_once(';').map(|(e, m)| (PathBuf::from(e), PathBuf::from(m)))),
    };
    let (tx, rx) = mpsc::channel();
    let oido = Oido::nuevo();
    let inicio = Instant::now();
    let tx2 = tx.clone();
    oido.abrir(ajustes, move |e| {
        let _ = tx2.send(Some(e));
    });
    // ESCUCHAR_MODO_NOMBRE: como con un vídeo sonando (solo se busca el nombre).
    if std::env::var_os("ESCUCHAR_MODO_NOMBRE").is_some() {
        std::thread::sleep(Duration::from_millis(300));
        oido.modo_nombre(true);
    }
    println!("escuchando {segundos} s…");
    let boca = Boca::nueva();
    // BOCA_EXE y BOCA_MODELO: habla con la voz natural (como la app), por SALIDA si se dio.
    if let (Ok(exe), Ok(modelo)) = (std::env::var("BOCA_EXE"), std::env::var("BOCA_MODELO")) {
        boca.ajustar(voz::AjustesBoca {
            natural: Some(voz::natural::AjustesNatural {
                exe: PathBuf::from(exe),
                modelo: PathBuf::from(modelo),
                voz: "F3".into(),
                velocidad: 1.0,
                hilos: 2,
            }),
            fish: None,
            salida: std::env::var("SALIDA").unwrap_or_default(),
        });
    }
    let mut dicho = false;
    let mut voces = nucleo::quien::Voces::default();
    let mut callado = false;
    // Como la app: al oír algo mientras habla, se pausa; si era su eco o un ruido, sigue; si no, se calla.
    let mut pausada = false;
    // PROBAR_PAUSA: se pausa a los 6 s y sigue a los 8 s (la voz debe terminar ≈ 2 s más tarde, sin cortarse).
    let probar_pausa = std::env::var_os("PROBAR_PAUSA").is_some();
    let (mut pauso, mut siguio) = (false, false);
    let mut pico = 0f32;
    let mut marca = Instant::now();
    while inicio.elapsed() < Duration::from_secs(segundos) {
        if let Some(texto) = decir.as_deref() {
            if !dicho && inicio.elapsed() >= Duration::from_secs(3) {
                dicho = true;
                println!("{:>5.1} s  [flexDive empieza a hablar]", inicio.elapsed().as_secs_f32());
                oido.silenciar(true);
                let tx3 = tx.clone();
                // «callado:N» = hace como si hablara N segundos, sin sonar (para pruebas con frases grabadas).
                if let Some(n) = texto.strip_prefix("callado:") {
                    let n: f32 = n.parse().unwrap_or(5.0);
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_secs_f32(n));
                        let _ = tx3.send(None);
                    });
                } else {
                    boca.hablar(texto, Idioma::Es, "", move || {
                        let _ = tx3.send(None);
                    });
                }
            }
        }
        if probar_pausa && dicho && !callado {
            let t = inicio.elapsed().as_secs_f32();
            if !pauso && t >= 6.0 {
                pauso = true;
                boca.pausar(true);
                println!("{t:>5.1} s  [pausa]");
            }
            if pauso && !siguio && t >= 8.0 {
                siguio = true;
                boca.pausar(false);
                println!("{t:>5.1} s  [sigue]");
            }
        }
        let Ok(e) = rx.recv_timeout(Duration::from_millis(100)) else { continue };
        let t = inicio.elapsed().as_secs_f32();
        let Some(e) = e else {
            if callado {
                continue;
            }
            callado = true;
            println!("{t:>5.1} s  [flexDive terminó de hablar]");
            oido.silenciar(false);
            continue;
        };
        match e {
            EventoOido::Abierto { detalle, .. } => println!("{t:>5.1} s  abierto: {detalle}"),
            EventoOido::Nivel(n) => {
                pico = pico.max(n);
                if marca.elapsed() >= Duration::from_millis(500) {
                    println!("{t:>5.1} s  nivel {:<20} {pico:.2}", "#".repeat((pico * 20.0) as usize));
                    pico = 0.0;
                    marca = Instant::now();
                }
            }
            EventoOido::Llamada => println!("{t:>5.1} s  ¡te oigo llamarme!"),
            EventoOido::Empezo => {
                println!("{t:>5.1} s  … te oigo");
                // Como la app: si le hablas encima, se pausa y te escucha (SEGUIR_HABLANDO: no, para medir el eco).
                if dicho && !callado && !pausada && std::env::var_os("SEGUIR_HABLANDO").is_none() {
                    pausada = true;
                    boca.pausar(true);
                    println!("{t:>5.1} s  [me pauso: ¿es para mí?]");
                }
            }
            EventoOido::Frase { texto, detalle, segundos, huella, .. } => {
                if let Some(h) = &huella {
                    println!("  VOZ {:?} «{texto}» ({segundos:.1} s)", voces.quien(Some(h), segundos));
                    voces.aprender(h, segundos, nucleo::conversacion::empieza_con_nombre(&texto, &nombre));
                } else {
                    println!("  VOZ sin huella «{texto}» ({segundos:.1} s)");
                }
                println!("{t:>5.1} s  FRASE: «{texto}» ({detalle}) · reloj {:.2}", reloj());
                if pausada {
                    pausada = false;
                    let eco = decir.as_deref().is_some_and(|d| nucleo::conversacion::es_eco(&texto, d));
                    if eco {
                        boca.pausar(false);
                        println!("{t:>5.1} s  [era mi eco: sigo hablando]");
                    } else {
                        callado = true;
                        boca.callar();
                        oido.silenciar(false);
                        println!("{t:>5.1} s  [me callo: era para mí]");
                    }
                }
            }
            EventoOido::Nada | EventoOido::SinEntender { .. } => {
                println!("{t:>5.1} s  (nada) {}", if let EventoOido::SinEntender { detalle, .. } = &e { detalle.as_str() } else { "" });
                if pausada {
                    pausada = false;
                    boca.pausar(false);
                    println!("{t:>5.1} s  [ruido: sigo hablando]");
                }
            }
            EventoOido::Fallo(f) => {
                println!("{t:>5.1} s  FALLO: {f:?}");
                break;
            }
        }
    }
    oido.cerrar();
}
