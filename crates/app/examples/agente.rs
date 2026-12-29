//! Prueba real de un agente de suscripción con el mismo código de la app (sin abrir la interfaz):
//!   agente instalar <base> <id>       baja e instala la última versión del registro de ACP en <base>\<id>
//!   agente revisar  <base> <id>       lo arranca, abre sesión y dice sus modelos (o si falta entrar)
//!   agente entrar   <base> <id> [m]   inicia sesión con tu cuenta (abre tu navegador)
//!   agente enlace   <base> <id>       pide el enlace para entrar con código (no abre nada)

#[path = "../src/agentes.rs"]
mod agentes;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn ajustes(base: &Path, id: &str) -> cerebro::acp::Ajustes {
    let i = agentes::instalado(base, id).expect("no está instalado");
    let (ejecutable, argumentos, entorno) = agentes::comando(&i).expect("comando");
    let raiz = base.parent().expect("datos");
    let programa = raiz.parent().expect("programa");
    cerebro::acp::Ajustes {
        ejecutable,
        argumentos,
        entorno,
        manos: programa.join("manos.exe"),
        registro: raiz.join("registro-de-acciones.txt"),
        carpeta: raiz.join("cerebro").join(id),
        modelo: None,
        esfuerzo: None,
        instrucciones: "Eres un asistente de escritorio. Responde breve.".into(),
        aparte: None,
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (que, base, id) = (a[1].as_str(), PathBuf::from(&a[2]), a[3].as_str());
    let inicio = Instant::now();
    match que {
        "instalar" => {
            let ultimo = std::cell::Cell::new(0u64);
            let r = agentes::instalar(&base, id, &|p| {
                let linea = match p {
                    agentes::Paso::Registro => "registro".to_string(),
                    agentes::Paso::Descargando { megas, total } => {
                        let paso = (megas / 25.0) as u64;
                        if paso == ultimo.get() {
                            return;
                        }
                        ultimo.set(paso);
                        format!("descargando {megas:.0} / {} MB", total.map(|t| format!("{t:.0}")).unwrap_or("?".into()))
                    }
                    agentes::Paso::Verificando => "verificando SHA-256".into(),
                    agentes::Paso::Descomprimiendo => "descomprimiendo".into(),
                    agentes::Paso::Npm { segundos } => format!("npm {segundos} s"),
                };
                println!("{:6.1} s  {linea}", inicio.elapsed().as_secs_f64());
            });
            match r {
                Ok(i) => println!("{:6.1} s  INSTALADO {} → {} {:?} (node: {})", inicio.elapsed().as_secs_f64(), i.version, i.programa, i.argumentos, i.con_node),
                Err(e) => println!("{:6.1} s  FALLO {e}", inicio.elapsed().as_secs_f64()),
            }
        }
        "revisar" => match cerebro::acp::Acp::nuevo(ajustes(&base, id)).comprobar() {
            Ok((lista, actual)) => {
                println!("{:6.1} s  LISTO, por defecto «{actual}», {} modelos:", inicio.elapsed().as_secs_f64(), lista.len());
                for (m, n) in lista {
                    println!("          {m}  ({n})");
                }
            }
            Err(e) => {
                let m = format!("{e:#}");
                println!("{:6.1} s  {} {m}", inicio.elapsed().as_secs_f64(), if cerebro::acp_traductor::falta_sesion(&m) { "FALTA ENTRAR:" } else { "FALLO:" });
            }
        },
        "entrar" => {
            let metodo = a.get(4).map(String::as_str);
            match cerebro::acp::Acp::nuevo(ajustes(&base, id)).iniciar_sesion(metodo, Duration::from_secs(300)) {
                Ok(()) => println!("{:6.1} s  SESIÓN INICIADA", inicio.elapsed().as_secs_f64()),
                Err(e) => println!("{:6.1} s  FALLO {e:#}", inicio.elapsed().as_secs_f64()),
            }
        }
        "enlace" => match cerebro::acp::Acp::nuevo(ajustes(&base, id)).entrar_con_codigo() {
            Ok(Some(mut e)) => match e.enlace(Duration::from_secs(30)) {
                Ok(url) => {
                    let host = url.split('/').nth(2).unwrap_or("?");
                    println!("{:6.1} s  ENLACE de {host} ({} caracteres), sin abrir el navegador", inicio.elapsed().as_secs_f64(), url.len());
                }
                Err(err) => println!("{:6.1} s  FALLO {err:#}", inicio.elapsed().as_secs_f64()),
            },
            Ok(None) => println!("{:6.1} s  SIN ENTRADA CON CÓDIGO", inicio.elapsed().as_secs_f64()),
            Err(e) => println!("{:6.1} s  FALLO {e:#}", inicio.elapsed().as_secs_f64()),
        },
        "preguntar" => {
            // Con el modelo de a[4]: una pregunta sin herramientas, dos veces (la 2.ª con la conversación nueva).
            use cerebro::Cerebro;
            let mut x = ajustes(&base, id);
            x.modelo = a.get(4).cloned().filter(|m| !m.is_empty());
            x.instrucciones = cerebro::instrucciones::para(&nucleo::Config::default());
            let c = cerebro::acp::Acp::nuevo(x);
            c.preparar();
            for vuelta in 1..=3 {
                let t = Instant::now();
                let (tx, rx) = std::sync::mpsc::channel();
                let r = c.pedir(cerebro::Pedido { texto: "¿Cuánto es siete por ocho? Responde solo el número, sin usar herramientas.".into(), captura: None }, Box::new(move |e| { let _ = tx.send(e); }));
                if let Err(e) = r { println!("vuelta {vuelta}: FALLO {e:#}"); continue; }
                while let Ok(e) = rx.recv_timeout(Duration::from_secs(40)) {
                    println!("vuelta {vuelta} {:6.2} s  {e:?}", t.elapsed().as_secs_f64());
                    if matches!(e, nucleo::EventoCerebro::Termino { .. } | nucleo::EventoCerebro::Fallo { .. }) { break; }
                }
                c.olvidar();
                c.preparar();
                std::thread::sleep(Duration::from_secs(2));
            }
            c.descansar();
        }
        "falso" => match cerebro::acp::Acp::nuevo(ajustes(&base, id)).entrar_con_codigo() {
            Ok(Some(mut e)) => {
                e.enlace(Duration::from_secs(30)).expect("enlace");
                let t = Instant::now();
                let r = e.terminar("4/0AVGzR1A-codigo_falso_de_prueba_123456", Duration::from_secs(90));
                println!("{:6.1} s  con un código falso: {:?}", t.elapsed().as_secs_f64(), r.map_err(|e| format!("{e:#}")));
            }
            Ok(None) => println!("SIN ENTRADA CON CÓDIGO"),
            Err(e) => println!("FALLO {e:#}"),
        },
        _ => eprintln!("uso: agente instalar|revisar|entrar|enlace|falso <base> <id> [método]"),
    }
}
