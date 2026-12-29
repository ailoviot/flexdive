//! Las manos con programas de verdad en un Mac de prueba (el de GitHub): `mac/pruebas.yml`. Nunca en el de una persona.
#![cfg(target_os = "macos")]

use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use enigo::Direction::{Click, Press, Release};
use enigo::{Enigo, Key, Keyboard, Settings};
use manos::dominio::Tecla;
use manos::navegador;
use manos::sistema::{self, Boton, Lectura, Ventana};
use plataforma::mac::{ax, ventanas};

fn aqui() {
    assert!(std::env::var_os("FLEXDIVE_ESCRITORIO_DE_PRUEBA").is_some(), "solo en un Mac de prueba");
    assert!(ax::permitido(), "falta el permiso de Accesibilidad");
    sistema::activar_dpi();
}

fn foto(nombre: &str) {
    let Some(carpeta) = std::env::var_os("FLEXDIVE_FOTOS") else { return };
    match sistema::captura_cruda() {
        Ok(c) => c.save(PathBuf::from(carpeta).join(format!("{nombre}.png"))).unwrap(),
        Err(e) => println!("  sin foto: {e:#}"),
    }
}

fn esperar<T>(que: &str, s: u64, mut f: impl FnMut() -> Option<T>) -> T {
    let (inicio, fin) = (Instant::now(), Duration::from_secs(s));
    loop {
        if let Some(v) = f() {
            println!("  {que}: {} ms", inicio.elapsed().as_millis());
            return v;
        }
        if inicio.elapsed() >= fin {
            foto("fallo");
            panic!("no llegó: {que}. Ventanas: {:?}", sistema::ventanas());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn leer(filtro: Option<&str>) -> Lectura {
    let marco = sistema::marco_principal(4_000).unwrap();
    let t = Instant::now();
    let l = sistema::leer_interfaz(&marco, filtro, 400).unwrap();
    println!("  leer «{}»: {} controles en {} ms", l.titulo, l.elementos.len(), t.elapsed().as_millis());
    l
}

/// TextEdit con un documento nuevo: al abrirlo solo puede pedir que elijas uno.
fn editor() -> Ventana {
    println!("  {}", sistema::abrir("TextEdit", None).unwrap());
    let t = Instant::now();
    esperar("TextEdit delante", 20, || {
        let v = sistema::ventana_de("TextEdit").or_else(|| {
            // Sin ventana, o con la de elegir archivo: Cmd+N crea uno.
            Some(sistema::ventana_activa()?).filter(|v| v.programa == "TextEdit")
        });
        if v.as_ref().is_some_and(|v| sistema::leer_interfaz(&sistema::marco_principal(4_000).unwrap(), None, 50).is_ok_and(|l| l.titulo == v.titulo && l.elementos.iter().any(|e| e.tipo == "Edit"))) {
            return v;
        }
        // Tarda en abrir la suya: solo si no llega.
        if t.elapsed() > Duration::from_secs(4) {
            let _ = sistema::pulsar(&[Tecla::Ctrl, Tecla::Caracter('n')], 1);
            std::thread::sleep(Duration::from_millis(900));
        }
        None
    })
}

#[test]
#[ignore]
fn a_editor() {
    aqui();
    let t = Instant::now();
    println!("  ventanas: {:?} ({} ms)", sistema::ventanas(), t.elapsed().as_millis());
    let v = editor();
    foto("editor");
    let v = sistema::enfocar(v.id).unwrap();
    assert!(v.activa, "{v:?}");
    let frase = "Hola, mañana es 28 de diciembre: ¿qué tal? ÑANDÚ «así» 你好 €";
    let t = Instant::now();
    sistema::escribir(frase).unwrap();
    println!("  escribir: {} ms", t.elapsed().as_millis());
    let campo = esperar("lo escrito", 5, || leer(None).elementos.into_iter().find(|e| e.tipo == "Edit" && e.valor.contains("Hola")));
    assert_eq!(campo.valor, frase);

    // Un menú abierto con el ratón, en el sitio que dice la lectura.
    let menus = || leer(None).elementos.into_iter().filter(|e| e.tipo == "MenuItem").collect::<Vec<_>>();
    let antes = menus();
    println!("  menús: {:?}", antes.iter().map(|m| &m.nombre).collect::<Vec<_>>());
    let menu = antes.iter().find(|m| m.nombre == "File").expect("menú File");
    sistema::clic(menu.centro.0, menu.centro.1, Boton::Izquierdo, false).unwrap();
    esperar("menú abierto", 5, || Some(menus().len()).filter(|n| *n > antes.len() + 4));
    foto("menu");
    sistema::pulsar(&[Tecla::Esc], 2).unwrap();
    sistema::rearmar();

    // Otra vez: el mismo, no uno nuevo.
    println!("  {}", sistema::abrir("TextEdit", None).unwrap());
    assert_eq!(sistema::ventanas().iter().filter(|x| x.programa == "TextEdit").count(), 1);

    let t = Instant::now();
    let cerrada = sistema::cerrar_sin_guardar(v.id).unwrap();
    println!("  cerrar sin guardar: {cerrada} en {} ms", t.elapsed().as_millis());
    if !cerrada {
        foto("sin-guardar");
        for b in ventanas::elemento(v.id as u32).into_iter().flat_map(|v| v.varios("AXChildren")) {
            println!("  {:?}: {:?}", b.ver(), b.varios("AXChildren").iter().map(|b| (b.texto("AXTitle"), b.texto("AXIdentifier"))).collect::<Vec<_>>());
        }
    }
    assert!(cerrada, "no encontró «No guardar»");
    esperar("cerrado", 3, || sistema::ventana_de("TextEdit").is_none().then_some(()));
}

#[test]
#[ignore]
fn b_navegador() {
    aqui();
    let puerto = std::env::var("PUERTO").unwrap();
    let web = |s: &str| format!("http://{s}.localhost:{puerto}/{s}.html");
    println!("  {}", sistema::abrir(&web("uno"), None).unwrap());
    let titulos = || navegador::lista().into_iter().flat_map(|(_, p)| p).collect::<Vec<_>>();
    esperar("pestaña uno", 40, || titulos().iter().any(|(t, _)| t.contains("Uno")).then_some(()));
    foto("navegador");
    println!("  {}", sistema::abrir(&web("dos"), None).unwrap());
    esperar("pestaña dos", 15, || titulos().iter().any(|(t, si)| t.contains("Dos") && *si).then_some(()));
    println!("  {:?}", titulos());
    let antes = titulos().len();

    let t = Instant::now();
    println!("  {}", sistema::abrir(&web("uno"), None).unwrap());
    println!("  volver a una abierta: {} ms", t.elapsed().as_millis());
    esperar("uno delante", 5, || titulos().iter().any(|(t, si)| t.contains("Uno") && *si).then_some(()));
    assert_eq!(titulos().len(), antes);

    println!("  {}", sistema::abrir(&web("uno").replace("uno.html", "tres.html"), None).unwrap());
    esperar("página tres", 8, || titulos().iter().any(|(t, si)| t.contains("Tres") && *si).then_some(()));
    assert_eq!(titulos().len(), antes);

    let boton = esperar("el botón de la página", 5, || leer(None).elementos.into_iter().find(|e| e.nombre == "Púlsame")).centro;
    sistema::clic(boton.0, boton.1, Boton::Izquierdo, false).unwrap();
    println!("  botón en {boton:?}");
    esperar("la página notó el clic", 5, || leer(Some("Gracias")).elementos.first().map(|_| ()));
    foto("clic");

    let t = Instant::now();
    let cerradas = navegador::cerrar("dos").unwrap();
    println!("  cerrar una de detrás: {cerradas} en {} ms", t.elapsed().as_millis());
    let quedan = titulos();
    if cerradas != 1 {
        foto("sin-cerrar");
        let mut faltan: Vec<(usize, ax::Elemento)> = ventanas::elemento(sistema::ventana_activa().unwrap().id as u32).map(|v| (0, v)).into_iter().collect();
        while let Some((hondo, e)) = faltan.pop() {
            let Some(v) = e.ver() else { continue };
            if v.papel != "AXWebArea" && hondo < 9 {
                println!("  {}{} {} «{}»", " ".repeat(hondo * 2), v.papel, v.subpapel, e.texto("AXTitle").or_else(|| e.texto("AXDescription")).unwrap_or_default());
                faltan.extend(e.varios("AXChildren").into_iter().rev().map(|h| (hondo + 1, h)));
            }
        }
        panic!("no la contó como cerrada: {quedan:?}");
    }
    assert!(quedan.len() == antes - 1 && quedan.iter().any(|(t, si)| t.contains("Tres") && *si), "{quedan:?}");
}

#[test]
#[ignore]
fn d_dibujo() {
    aqui();
    let url = format!("http://lienzo.localhost:{}/lienzo.html", std::env::var("PUERTO").unwrap());
    println!("  {}", sistema::abrir(&url, None).unwrap());
    let v = esperar("ventana", 40, || sistema::ventanas().into_iter().find(|v| v.titulo.contains("Lienzo")));
    let m = ventanas::una(v.id as u32).unwrap().marco;
    let (x0, y0) = ((m.0 + m.2) / 2, (m.1 + m.3) / 2);
    sistema::esperar_quieta(5_000).unwrap();
    let antes = sistema::captura_cruda().unwrap();
    let vuelta: Vec<(i32, i32)> = (0..=48).map(|i| f64::from(i) / 48.0 * std::f64::consts::TAU).map(|a| (x0 + (90.0 * a.cos()) as i32, y0 + (90.0 * a.sin()) as i32)).collect();
    let t = Instant::now();
    sistema::arrastrar(&vuelta, Boton::Izquierdo, &[]).unwrap();
    println!("  círculo: {} ms", t.elapsed().as_millis());
    std::thread::sleep(Duration::from_millis(600));
    foto("circulo");
    println!("  la página vio: {:?}", sistema::ventanas().into_iter().find(|v| v.titulo.contains("Lienzo")).map(|v| v.titulo));
    let despues = sistema::captura_cruda().unwrap();
    let cambio = |x: i32, y: i32| {
        (-6..=6).any(|dx| (-6..=6).any(|dy| {
            let (x, y) = ((x + dx) as u32, (y + dy) as u32);
            let (a, b) = (antes.get_pixel(x, y).0, despues.get_pixel(x, y).0);
            (0..3).any(|i| a[i].abs_diff(b[i]) > 40)
        }))
    };
    let pintados = vuelta.iter().filter(|p| cambio(p.0, p.1)).count();
    println!("  pintados {pintados} de {}", vuelta.len());
    assert!(pintados * 10 >= vuelta.len() * 9 && !cambio(x0, y0));
}

#[test]
#[ignore]
fn e_frenar_y_colgados() {
    aqui();
    sistema::vigilar_esc();
    std::thread::sleep(Duration::from_millis(500));
    sistema::pulsar(&[Tecla::Esc], 2).unwrap();
    esperar("frenado", 2, || sistema::frenado().then_some(()));
    assert!(sistema::escribir("no").is_err());
    sistema::rearmar();

    let v = editor();
    let pid = ventanas::una(v.id as u32).unwrap().proceso.to_string();
    let senal = |s: &str| assert!(Command::new("kill").args([s, &pid]).status().unwrap().success());
    let marco = sistema::marco_principal(1_500).unwrap();
    senal("-STOP");
    let t = Instant::now();
    let r = sistema::leer_interfaz(&marco, None, 50).map(|_| ());
    senal("-CONT");
    println!("  colgado, lo nota en {} ms: {r:?}", t.elapsed().as_millis());
    assert!(r.is_err());
    std::thread::sleep(Duration::from_secs(1));
    let _ = sistema::cerrar_sin_guardar(v.id);
}

/// La cápsula: el programa ya compilado, en `FLEXDIVE_APP`, con su configuración al lado.
#[test]
#[ignore]
fn f_capsula() {
    aqui();
    let app = PathBuf::from(std::env::var_os("FLEXDIVE_APP").expect("FLEXDIVE_APP"));
    let editor = editor();
    let mut proceso = Command::new(&app).current_dir(app.parent().unwrap()).env("FLEXDIVE_RATON_PRUEBA", "1").spawn().unwrap();
    let pid = proceso.id() as i32;
    let suya = || ventanas::en_pantalla().into_iter().find(|v| v.proceso == pid && v.marco.2 - v.marco.0 > 100);
    let v = esperar("cápsula", 20, suya);
    std::thread::sleep(Duration::from_secs(3));
    println!("  {:?}; delante: {:?}", suya(), sistema::ventana_activa());
    foto("capsula-inicio");
    assert!(v.capa > 0, "va encima de las demás");
    assert!(!sistema::ventanas().iter().any(|o| o.id == v.id as isize), "no es una ventana de la persona");
    assert_eq!(sistema::ventana_activa().map(|v| v.id), Some(editor.id), "no roba el teclado al aparecer");

    // El ratón encima de la cápsula, y el atajo.
    let m = suya().unwrap().marco;
    sistema::desplazar((m.0 + m.2) / 2, m.1 + 12, 1).unwrap();
    std::thread::sleep(Duration::from_millis(700));
    foto("capsula-encima");
    let zona = (m.0, m.1, (m.2 - m.0) as u32, (m.3 - m.1) as u32);
    let t = Instant::now();
    let (con, sin) = (ventanas::pantalla_sin(&[], zona).unwrap(), ventanas::pantalla_sin(&[v.id], zona).unwrap());
    let distintos = con.3.chunks(4).zip(sin.3.chunks(4)).filter(|(a, b)| a != b).count();
    println!("  sin la cápsula cambian {distintos} píxeles de {} ({} ms las dos)", con.3.len() / 4, t.elapsed().as_millis());
    // La esquina de la ventana es transparente: ahí se ve lo de detrás.
    assert!(distintos > 5_000 && con.3[..3] == sin.3[..3], "{:?} {:?}", &con.3[..4], &sin.3[..4]);
    sistema::enfocar(editor.id).unwrap();
    atajo();
    // Con el teclado en la cápsula, ningún otro programa lo tiene.
    esperar("el atajo la abre con el teclado", 4, || sistema::ventana_activa().is_none().then_some(()));
    std::thread::sleep(Duration::from_millis(600));
    foto("capsula-abierta");
    sistema::pulsar(&[Tecla::Esc], 1).unwrap();
    esperar("devuelve el teclado", 4, || sistema::ventana_activa().filter(|v| v.id == editor.id));
    let _ = proceso.kill();
    let _ = proceso.wait();
    let _ = sistema::cerrar_sin_guardar(editor.id);
}

/// Ctrl+Alt+espacio. La tecla Control de verdad: las manos la cambian por Cmd.
fn atajo() {
    let mut e = Enigo::new(&Settings::default()).unwrap();
    for (k, d) in [(Key::Control, Press), (Key::Alt, Press), (Key::Space, Click), (Key::Alt, Release), (Key::Control, Release)] {
        e.key(k, d).unwrap();
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// Para la documentación: cuatro idiomas seguidos, sin tocar ningún ajuste. `escritorio.sh` va sacando fotos.
#[test]
#[ignore]
fn y_muestra() {
    aqui();
    let app = PathBuf::from(std::env::var_os("FLEXDIVE_APP").expect("FLEXDIVE_APP"));
    let mut proceso = Command::new(&app).current_dir(app.parent().unwrap()).spawn().unwrap();
    let pid = proceso.id() as i32;
    esperar("cápsula", 20, || ventanas::en_pantalla().into_iter().find(|v| v.proceso == pid && v.marco.2 - v.marco.0 > 100));
    std::thread::sleep(Duration::from_secs(5));
    let mut e = Enigo::new(&Settings::default()).unwrap();
    for que in ["disegna un cerchio rosso a sinistra", "desenha uma estrela azul", "draw a green triangle on the right", "dibuja un corazón amarillo pequeño"] {
        atajo();
        std::thread::sleep(Duration::from_millis(700));
        for c in que.chars() {
            e.text(&c.to_string()).unwrap();
            std::thread::sleep(Duration::from_millis(45));
        }
        std::thread::sleep(Duration::from_millis(500));
        e.key(Key::Return, Click).unwrap();
        std::thread::sleep(Duration::from_millis(2_500));
    }
    foto("muestra");
    let _ = proceso.kill();
    let _ = proceso.wait();
}
