//! Las manos con programas de verdad, en un escritorio virtual: `linux/guiones/en_escritorio.sh cargo test -p manos --test
//! escritorio_linux -- --ignored --test-threads=1 --nocapture`. Nunca en el escritorio de una persona.
#![cfg(target_os = "linux")]

use std::time::{Duration, Instant};

use manos::dominio::Tecla;
use manos::medios::{self, AccionMedio};
use manos::sistema::{self, Boton, Lectura};
use manos::{navegador, sistema::Ventana};

fn aqui() {
    assert!(std::env::var_os("FLEXDIVE_ESCRITORIO_DE_PRUEBA").is_some(), "solo en el escritorio virtual (en_escritorio.sh)");
    sistema::activar_dpi();
}

fn esperar<T>(que: &str, s: u64, mut f: impl FnMut() -> Option<T>) -> T {
    let (inicio, fin) = (Instant::now(), Duration::from_secs(s));
    loop {
        if let Some(v) = f() {
            println!("  {que}: {} ms", inicio.elapsed().as_millis());
            return v;
        }
        assert!(inicio.elapsed() < fin, "no llegó: {que}. Ventanas: {:?}", sistema::ventanas());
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

fn abrir(nombre: &str, s: u64) -> Ventana {
    let r = sistema::abrir(nombre, None).unwrap();
    println!("  {r}");
    let v = esperar(&format!("ventana de {nombre}"), s, || sistema::ventana_de(nombre));
    esperar("delante", 5, || sistema::enfocar(v.id).ok())
}

#[test]
#[ignore]
fn a_editor() {
    aqui();
    let p = sistema::programas();
    println!("  programas: {}", p.len());
    let v = abrir("Mousepad", 10);
    assert!(!v.programa.is_empty() && v.activa, "{v:?}");
    // Otra vez: el mismo, no uno nuevo.
    println!("  {}", sistema::abrir("Mousepad", None).unwrap());
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(sistema::buscar_ventanas("Mousepad").len(), 1);

    let frase = "Hola, mañana es 28 de diciembre: ¿qué tal? ÑANDÚ «así» 你好 €";
    let t = Instant::now();
    sistema::escribir(frase).unwrap();
    println!("  escribir: {} ms", t.elapsed().as_millis());
    let campo = esperar("lo escrito", 5, || leer(None).elementos.into_iter().find(|e| e.tipo == "Edit" && !e.valor.is_empty()));
    assert_eq!(campo.valor, frase);

    // Un menú abierto con el ratón, en el sitio que dice la lectura.
    let menu = leer(None).elementos.into_iter().find(|e| e.tipo == "MenuItem").expect("menús");
    println!("  menú «{}» en {:?}", menu.nombre, menu.centro);
    sistema::clic(menu.centro.0, menu.centro.1, Boton::Izquierdo, false).unwrap();
    let dentro = esperar("menú abierto", 5, || Some(leer(None).elementos.iter().filter(|e| e.tipo == "MenuItem").count()).filter(|n| *n > 8));
    println!("  {dentro} elementos con el menú abierto");
    sistema::pulsar(&[Tecla::Esc], 2).unwrap();

    let t = Instant::now();
    assert!(sistema::cerrar_sin_guardar(v.id).unwrap(), "no encontró «No guardar»");
    esperar("cerrado", 3, || sistema::ventana_de("Mousepad").is_none().then_some(()));
    println!("  cerrar sin guardar: {} ms", t.elapsed().as_millis());

    // Pedirlo otra vez enseguida: se abre.
    let v = abrir("Mousepad", 4);
    sistema::cerrar(v.id).unwrap();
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
    println!("  {}", sistema::abrir(&web("dos"), None).unwrap());
    esperar("pestaña dos", 15, || titulos().iter().any(|(t, si)| t.contains("Dos") && *si).then_some(()));
    println!("  {:?}", titulos());
    let antes = titulos().len();

    // Volver a pedir la primera: la misma pestaña, no otra.
    let t = Instant::now();
    println!("  {}", sistema::abrir(&web("uno"), None).unwrap());
    println!("  volver a una abierta: {} ms", t.elapsed().as_millis());
    esperar("uno delante", 5, || titulos().iter().any(|(t, si)| t.contains("Uno") && *si).then_some(()));
    assert_eq!(titulos().len(), antes);

    // Otra página del mismo sitio: en la misma pestaña.
    println!("  {}", sistema::abrir(&web("uno").replace("uno.html", "tres.html"), None).unwrap());
    esperar("página tres", 8, || titulos().iter().any(|(t, si)| t.contains("Tres") && *si).then_some(()));
    assert_eq!(titulos().len(), antes);

    let boton = esperar("el botón de la página", 5, || leer(None).elementos.into_iter().find(|e| e.nombre == "Púlsame")).centro;
    sistema::clic(boton.0, boton.1, Boton::Izquierdo, false).unwrap();
    println!("  botón en {boton:?}");
    if let Some(ruta) = std::env::var_os("FLEXDIVE_FOTO") {
        std::thread::sleep(Duration::from_millis(300));
        sistema::captura_cruda().unwrap().save(ruta).unwrap();
    }
    esperar("la página notó el clic", 5, || leer(Some("Gracias")).elementos.first().map(|_| ()));

    let t = Instant::now();
    assert_eq!(navegador::cerrar("dos").unwrap(), 1);
    println!("  cerrar una de detrás: {} ms", t.elapsed().as_millis());
    let quedan = titulos();
    assert!(quedan.len() == antes - 1 && quedan.iter().any(|(t, si)| t.contains("Tres") && *si), "{quedan:?}");
}

#[test]
#[ignore]
fn c_musica() {
    aqui();
    let suena = |si: bool| medios::listar().unwrap().into_iter().find(|m| m.sonando == si);
    println!("  {:?}", medios::listar().unwrap());
    let m = esperar("suena", 5, || suena(true));
    assert_eq!((m.app.as_str(), m.titulo.as_str(), m.artista.as_str()), ("Radio de prueba", "Canción", "Una, Otra"));
    assert!(medios::saltar(30).unwrap());
    let t = Instant::now();
    assert_eq!(medios::controlar(AccionMedio::Pausar, None).unwrap(), 1);
    println!("  pausar: {} ms", t.elapsed().as_millis());
    esperar("en pausa", 3, || suena(false));
    assert_eq!(medios::controlar(AccionMedio::Pausar, None).unwrap(), 0);
    assert_eq!(medios::controlar(AccionMedio::Reproducir, Some("radio")).unwrap(), 1);
    esperar("suena otra vez", 3, || suena(true));
    assert_eq!(medios::controlar(AccionMedio::Siguiente, None).unwrap(), 1);
}

#[test]
#[ignore]
fn d_dibujo() {
    aqui();
    // Un lienzo dentro del navegador: recibe el ratón como cualquier programa de dibujo.
    let url = format!("http://lienzo.localhost:{}/lienzo.html", std::env::var("PUERTO").unwrap());
    println!("  {}", sistema::abrir(&url, None).unwrap());
    let v = esperar("ventana", 40, || sistema::ventanas().into_iter().find(|v| v.titulo.contains("Lienzo")));
    let (x0, y0) = sistema::punto_en(v.id).unwrap();
    esperar("lienzo a la vista", 25, || sistema::captura_cruda().ok().filter(|c| c.get_pixel(x0 as u32, y0 as u32).0[0] > 150));
    sistema::esperar_quieta(5_000).unwrap();
    let antes = sistema::captura_cruda().unwrap();
    let vuelta: Vec<(i32, i32)> = (0..=48).map(|i| f64::from(i) / 48.0 * std::f64::consts::TAU).map(|a| (x0 + (90.0 * a.cos()) as i32, y0 + (90.0 * a.sin()) as i32)).collect();
    let t = Instant::now();
    sistema::arrastrar(&vuelta, Boton::Izquierdo, &[]).unwrap();
    println!("  círculo: {} ms", t.elapsed().as_millis());
    std::thread::sleep(Duration::from_millis(600));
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
    if let Some(ruta) = std::env::var_os("FLEXDIVE_FOTO") {
        despues.save(ruta).unwrap();
    }
    assert!(pintados * 10 >= vuelta.len() * 9 && !cambio(x0, y0));

    // Relleno: mide el pincel y no deja huecos.
    let caja = |x: i32, y: i32| vec![(x, y), (x + 200, y), (x + 200, y + 100), (x, y + 100)].into_iter().map(|(x, y)| (f64::from(x), f64::from(y))).collect::<Vec<_>>();
    let t = Instant::now();
    let r = sistema::rellenar(&[caja(x0 + 150, y0 - 50)], None).unwrap();
    println!("  relleno: pincel {} px (medido {}), {} rayas, {} ms", r.grosor, r.medido, r.filas, t.elapsed().as_millis());
    std::thread::sleep(Duration::from_millis(400));
    let c = sistema::captura_cruda().unwrap();
    let huecos = (10..190).step_by(5).flat_map(|dx| (10..90).map(move |dy| (dx, dy))).filter(|(dx, dy)| c.get_pixel((x0 + 150 + dx) as u32, (y0 - 50 + dy) as u32).0[0] > 100).count();
    if let Some(ruta) = std::env::var_os("FLEXDIVE_FOTO") {
        c.save(ruta).unwrap();
    }
    assert!(r.medido && huecos == 0, "{huecos} huecos");
}

#[test]
#[ignore]
fn e_frenar_y_colgados() {
    aqui();
    // Con FLEXDIVE_TECLADO_PRUEBA, el teclado simulado cuenta como el de la persona.
    sistema::vigilar_esc();
    std::thread::sleep(Duration::from_millis(300));
    sistema::pulsar(&[Tecla::Esc], 2).unwrap();
    esperar("frenado", 2, || sistema::frenado().then_some(()));
    assert!(sistema::escribir("no").is_err());
    sistema::rearmar();

    let v = abrir("Mousepad", 10);
    // El de esta ventana: en otra pantalla puede haber otro Mousepad.
    let pid = plataforma::x11::x11().unwrap().proceso(v.id as u32).to_string();
    assert_ne!(pid, "0");
    let senal = |s: &str| assert!(std::process::Command::new("kill").args([s, &pid]).status().unwrap().success());
    let marco = sistema::marco_principal(1_500).unwrap();
    assert!(sistema::leer_interfaz(&marco, None, 50).is_ok());
    senal("-STOP");
    let t = Instant::now();
    let r = sistema::leer_interfaz(&marco, None, 50).map(|_| ());
    senal("-CONT");
    println!("  colgado, lo nota en {} ms: {r:?}", t.elapsed().as_millis());
    assert!(r.unwrap_err().to_string().contains("no responde"));
    let _ = sistema::cerrar_sin_guardar(v.id);
}

/// La cápsula en Linux: el programa ya compilado, en `FLEXDIVE_APP`.
#[test]
#[ignore]
fn f_capsula() {
    use plataforma::x11::x11rb::protocol::shape;
    use plataforma::x11::x11;
    aqui();
    let app = std::path::PathBuf::from(std::env::var_os("FLEXDIVE_APP").expect("FLEXDIVE_APP"));
    let x = x11().unwrap();
    let editor = abrir("Mousepad", 10);
    let mut proceso = std::process::Command::new(&app).current_dir(app.parent().unwrap()).env("FLEXDIVE_RATON_PRUEBA", "1").spawn().unwrap();
    let suya = || x.ventanas().into_iter().find(|w| x.clase(*w).0.contains("flexdive") || x.titulo(*w).starts_with("flexDive"));
    let w = esperar("cápsula", 20, suya);
    std::thread::sleep(Duration::from_secs(3));
    let foto = |n: &str| if let Some(r) = std::env::var_os("FLEXDIVE_FOTO") {
        let _ = sistema::captura_cruda().unwrap().save(std::path::Path::new(&r).with_file_name(format!("capsula-{n}.png")));
    };
    foto("inicio");
    println!("  {:?} «{}» {:?}, activa: {}", x.clase(w), x.titulo(w), x.bordes(w), x.titulo(x.activa()));
    println!("  en la barra: {}", !x.en_estado(w, x.at._NET_WM_STATE_SKIP_TASKBAR));
    assert!(!sistema::ventanas().iter().any(|v| v.id == w as isize), "no es una ventana de la persona");

    let clics = || shape::get_rectangles(&x.c, w, shape::SK::INPUT).unwrap().reply().unwrap().rectangles.len();
    if std::env::var_os("FLEXDIVE_SIN_BIENVENIDA").is_some() {
        assert_eq!(x.activa() as isize, editor.id, "no roba el teclado al aparecer");
        // Tu ratón encima: recibe los clics; fuera, los deja pasar.
        let (x0, y0, x1, _) = x.interior(w).unwrap();
        println!("  zonas que reciben clics: {}", clics());
        let mueve = |a: i32, b: i32| sistema::desplazar(a, b, 1).unwrap();
        mueve(700, 600);
        esperar("deja pasar los clics", 3, || (clics() == 0).then_some(()));
        mueve((x0 + x1) / 2, y0 + 40);
        esperar("recibe los clics", 3, || (clics() > 0).then_some(()));
        foto("encima");
        mueve(700, 600);
        esperar("los deja pasar otra vez", 3, || (clics() == 0).then_some(()));
        sistema::enfocar(editor.id).unwrap();

        sistema::pulsar(&[Tecla::Ctrl, Tecla::Alt, Tecla::Espacio], 1).unwrap();
        esperar("el atajo la abre con el teclado", 3, || (x.activa() == w).then_some(()));
        std::thread::sleep(Duration::from_millis(500));
        foto("abierta");
        sistema::pulsar(&[Tecla::Esc], 1).unwrap();
        esperar("devuelve el teclado", 3, || (x.activa() as isize == editor.id).then_some(()));
    }
    let _ = proceso.kill();
    let _ = proceso.wait();
}

/// Si otro programa ya tiene el atajo, se queda con el primero libre y lo recuerda.
#[test]
#[ignore]
fn g_atajo_ocupado() {
    use plataforma::x11::x11rb::protocol::xproto::{ConnectionExt as _, GrabMode, ModMask};
    use plataforma::x11::{Teclas, x11};
    aqui();
    let app = std::path::PathBuf::from(std::env::var_os("FLEXDIVE_APP").expect("FLEXDIVE_APP"));
    let x = x11().unwrap();
    let espacio = Teclas::leer(x).unwrap().con(0x20).unwrap();
    x.c.grab_key(false, x.raiz, ModMask::CONTROL | ModMask::M1, espacio, GrabMode::ASYNC, GrabMode::ASYNC).unwrap().check().unwrap();
    let mut proceso = std::process::Command::new(&app).current_dir(app.parent().unwrap()).spawn().unwrap();
    let config = app.with_file_name("datos").join("flexdive.toml");
    esperar("otro atajo", 15, || std::fs::read_to_string(&config).ok().filter(|t| t.contains("atajo = \"ctrl+alt+n\"")));
    let _ = proceso.kill();
    let _ = proceso.wait();
}

/// «dibuja un círculo rojo», escrito en la cápsula: sale la ventana de dibujo, se pinta encima, se guarda y pregunta al cerrar.
#[test]
#[ignore]
fn z_dibujo() {
    aqui();
    // En GNOME, antes de que la aplicación deje entrar solo a los suyos.
    plataforma::gnome::gnome();
    let app = std::path::PathBuf::from(std::env::var_os("FLEXDIVE_APP").expect("FLEXDIVE_APP"));
    let imagenes = std::env::temp_dir().join(format!("imagenes-{}", std::process::id()));
    std::fs::write(std::path::Path::new(&std::env::var_os("XDG_CONFIG_HOME").unwrap()).join("user-dirs.dirs"), format!("XDG_PICTURES_DIR=\"{}\"\n", imagenes.display())).unwrap();
    let mut proceso = std::process::Command::new(&app).current_dir(app.parent().unwrap()).spawn().unwrap();
    let x = plataforma::x11::x11().unwrap();
    let w = esperar("cápsula", 30, || x.ventanas().into_iter().find(|w| x.clase(*w).0.contains("flexdive") || x.titulo(*w).starts_with("flexDive")));
    std::thread::sleep(Duration::from_secs(2));
    let foto = |n: &str| if let Some(r) = std::env::var_os("FLEXDIVE_FOTO") {
        sistema::captura_cruda().unwrap().save(std::path::Path::new(&r).with_file_name(format!("{n}.png"))).unwrap();
    };
    let pedir = |que: &str| {
        sistema::pulsar(&[Tecla::Ctrl, Tecla::Alt, Tecla::Espacio], 1).unwrap();
        esperar("el atajo la abre con el teclado", 3, || x.recibe_las_teclas(w).then_some(()));
        std::thread::sleep(Duration::from_millis(400));
        sistema::escribir(que).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        foto("dibujo-orden");
        sistema::pulsar(&[Tecla::Enter], 1).unwrap();
    };
    let hoja = || sistema::ventanas().into_iter().find(|v| sistema::es_la_hoja(v.id));
    // Cuántos puntos de la pantalla son de ese color.
    let hay = |c: [u8; 3]| sistema::captura_cruda().unwrap().pixels().filter(|p| p.0[..3].iter().zip(c).all(|(a, b)| a.abs_diff(b) < 40)).count();
    pedir("dibuja un círculo rojo");
    let v = esperar("ventana de dibujo", 15, hoja);
    println!("  {v:?}");
    let rojo = [237, 28, 36];
    esperar("círculo rojo", 5, || (hay(rojo) > 5_000).then_some(()));
    std::thread::sleep(Duration::from_millis(1_500));
    pedir("dibuja un cuadrado azul");
    std::thread::sleep(Duration::from_secs(2));
    foto("dibujo-ventana");
    assert_eq!(hoja().unwrap().id, v.id, "la misma ventana");
    sistema::enfocar(v.id).unwrap();
    sistema::pulsar(&[Tecla::Ctrl, Tecla::Caracter('s')], 1).unwrap();
    esperar("guardado", 5, || imagenes.join("Dibujo.png").is_file().then_some(()));
    pedir("dibuja un círculo verde");
    std::thread::sleep(Duration::from_secs(2));
    // Sigue abierta: pregunta antes de perder lo dibujado.
    let _ = sistema::cerrar(v.id);
    std::thread::sleep(Duration::from_millis(500));
    assert!(hoja().is_some(), "se cerró sin preguntar");
    let t = Instant::now();
    assert!(sistema::cerrar_sin_guardar(v.id).unwrap(), "no encontró «No guardar»");
    println!("  cerrar sin guardar: {} ms", t.elapsed().as_millis());
    esperar("cerrada", 3, || hoja().is_none().then_some(()));
    assert_eq!(imagenes.read_dir().unwrap().count(), 1);
    let _ = std::fs::remove_dir_all(imagenes);
    let _ = proceso.kill();
    let _ = proceso.wait();
}

/// Para la documentación: órdenes en cuatro idiomas, escritas letra a letra en la cápsula. Se graba con `grabar.sh`.
#[test]
#[ignore]
fn y_muestra() {
    aqui();
    let app = std::path::PathBuf::from(std::env::var_os("FLEXDIVE_APP").expect("FLEXDIVE_APP"));
    let mut proceso = std::process::Command::new(&app).current_dir(app.parent().unwrap()).spawn().unwrap();
    let x = plataforma::x11::x11().unwrap();
    let w = esperar("cápsula", 30, || x.ventanas().into_iter().find(|w| x.clase(*w).0.contains("flexdive") || x.titulo(*w).starts_with("flexDive")));
    std::thread::sleep(Duration::from_secs(2));
    let ordenes = ["dibuja una estrella amarilla", "draw a blue circle", "dessine un triangle vert", "zeichne ein rotes Herz"];
    for que in std::env::var("ORDENES").ok().map_or(ordenes.map(String::from).to_vec(), |o| o.split('|').map(String::from).collect()) {
        sistema::pulsar(&[Tecla::Ctrl, Tecla::Alt, Tecla::Espacio], 1).unwrap();
        esperar("la cápsula abierta", 3, || x.recibe_las_teclas(w).then_some(()));
        std::thread::sleep(Duration::from_millis(400));
        for c in que.chars() {
            sistema::escribir(&c.to_string()).unwrap();
            std::thread::sleep(Duration::from_millis(45));
        }
        std::thread::sleep(Duration::from_millis(500));
        sistema::pulsar(&[Tecla::Enter], 1).unwrap();
        std::thread::sleep(Duration::from_millis(3_000));
    }
    let _ = proceso.kill();
    let _ = proceso.wait();
}
