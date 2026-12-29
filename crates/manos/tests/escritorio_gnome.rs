//! Lo que en GNOME con Wayland hace la extensión, con «una persona» que usa su propio ratón y teclado:
//! `GNOME=1 linux/guiones/en_escritorio.sh …` (o `prueba_gnome.sh`). Nunca en el escritorio de una persona.
#![cfg(target_os = "linux")]

use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use manos::dominio::Tecla;
use manos::sistema::{self, Boton};
use plataforma::gnome::{self, Estado, gnome};
use plataforma::x11::x11;
use plataforma::x11::x11rb::protocol::shape;
use zbus::blocking::Connection;
use zbus::zvariant::OwnedObjectPath;

fn aqui() {
    assert!(std::env::var_os("FLEXDIVE_ESCRITORIO_DE_PRUEBA").is_some(), "solo en el escritorio de prueba (en_escritorio.sh)");
}

fn esperar<T>(que: &str, s: u64, mut f: impl FnMut() -> Option<T>) -> T {
    let inicio = Instant::now();
    loop {
        if let Some(v) = f() {
            println!("  {que}: {} ms", inicio.elapsed().as_millis());
            return v;
        }
        assert!(inicio.elapsed() < Duration::from_secs(s), "no llegó: {que}. {:?}", gnome().map(|g| g.ventanas()));
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn pausa(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// Otro ratón y otro teclado, por donde los pone el escritorio remoto de GNOME: no son los de las manos.
struct Persona(Connection, OwnedObjectPath);

const EN: &str = "org.gnome.Mutter.RemoteDesktop";

impl Persona {
    fn nueva() -> Persona {
        let c = Connection::session().unwrap();
        let r = c.call_method(Some(EN), "/org/gnome/Mutter/RemoteDesktop", Some(EN), "CreateSession", &()).unwrap();
        let sesion: OwnedObjectPath = r.body().deserialize().unwrap();
        let p = Persona(c, sesion);
        p.pide("Start", &());
        p
    }

    fn pide(&self, que: &str, con: &(impl serde::Serialize + zbus::zvariant::DynamicType)) {
        self.0.call_method(Some(EN), &self.1, Some("org.gnome.Mutter.RemoteDesktop.Session"), que, con).unwrap();
    }

    fn teclas(&self, cuales: &[u32]) {
        for k in cuales {
            self.pide("NotifyKeyboardKeysym", &(*k, true));
        }
        for k in cuales.iter().rev() {
            self.pide("NotifyKeyboardKeysym", &(*k, false));
        }
    }

    fn lleva_el_raton(&self, x: i32, y: i32) {
        // Como una mano: en varios pasos, y corrigiendo la aceleración.
        for _ in 0..40 {
            let (a, b) = gnome().unwrap().puntero().unwrap();
            if (a - x).abs() <= 2 && (b - y).abs() <= 2 {
                return;
            }
            self.pide("NotifyPointerMotionRelative", &(f64::from(x - a) / 2.0, f64::from(y - b) / 2.0));
            pausa(15);
        }
    }
}

const ESC: u32 = 0xff1b;

fn editor() -> sistema::Ventana {
    sistema::abrir("Mousepad", None).unwrap();
    let v = esperar("editor", 12, || sistema::ventana_de("Mousepad"));
    esperar("delante", 5, || sistema::enfocar(v.id).ok())
}

fn app() -> (PathBuf, Child) {
    let app = PathBuf::from(std::env::var_os("FLEXDIVE_APP").expect("FLEXDIVE_APP"));
    let p = Command::new(&app).current_dir(app.parent().unwrap()).spawn().unwrap();
    (app, p)
}

fn foto(cual: &str) {
    if let Some(r) = std::env::var_os("FLEXDIVE_FOTO") {
        sistema::captura_cruda().unwrap().save(PathBuf::from(r).with_file_name(format!("gnome-{cual}.png"))).unwrap();
    }
}

#[test]
#[ignore]
fn h_tu_esc_frena_y_el_de_las_manos_no() {
    aqui();
    sistema::vigilar_esc();
    pausa(300);
    editor();
    let persona = Persona::nueva();
    sistema::pulsar(&[Tecla::Esc], 2).unwrap();
    pausa(500);
    assert!(!sistema::frenado(), "sus propios Esc no lo frenan");

    // Un Esc tuyo solo no frena, y le llega al programa: cierra su menú.
    let marco = sistema::marco_principal(4_000).unwrap();
    let menus = || sistema::leer_interfaz(&marco, None, 400).unwrap().elementos.into_iter().filter(|e| e.tipo == "MenuItem").collect::<Vec<_>>();
    let archivo = menus().remove(0).centro;
    sistema::clic(archivo.0, archivo.1, Boton::Izquierdo, false).unwrap();
    esperar("menú abierto", 3, || (menus().len() > 8).then_some(()));
    persona.teclas(&[ESC]);
    esperar("tu Esc cierra el menú", 3, || (menus().len() <= 8).then_some(()));
    assert!(!sistema::frenado());

    pausa(1_500);
    sistema::escribir("x").unwrap();
    persona.teclas(&[ESC]);
    pausa(150);
    persona.teclas(&[ESC]);
    esperar("dos seguidos frenan", 1, || sistema::frenado().then_some(()));
    assert!(sistema::escribir("no").is_err());
}

#[test]
#[ignore]
fn i_capsula() {
    aqui();
    let editor = editor();
    let g = gnome().unwrap();
    let persona = Persona::nueva();
    persona.lleva_el_raton(700, 600);
    let (_, mut proceso) = app();
    let suya = || g.ventanas().into_iter().find(|v| v.proceso == proceso.id());
    let v = esperar("cápsula", 20, suya);
    pausa(3_000);
    let v = suya().unwrap_or(v);
    println!("  {v:?}");
    foto("inicio");
    assert!(!v.de_usuario(), "sin botón en la barra");
    assert!(v.marco.1 < 60, "arriba");
    assert_eq!(g.activa().unwrap().id, editor.id, "no roba el teclado al aparecer");

    let x = x11().unwrap();
    let w = esperar("en XWayland", 3, || x.ventanas().into_iter().find(|w| x.titulo(*w).starts_with("flexDive")));
    let clics = || shape::get_rectangles(&x.c, w, shape::SK::INPUT).unwrap().reply().unwrap().rectangles.len();
    esperar("deja pasar los clics", 3, || (clics() == 0).then_some(()));
    let medio = ((v.marco.0 + v.marco.2) / 2, v.marco.1 + 12);
    persona.lleva_el_raton(medio.0, medio.1);
    esperar("tu ratón encima: recibe los clics", 3, || (clics() > 0).then_some(()));
    foto("encima");
    persona.lleva_el_raton(700, 600);
    esperar("te vas: los deja pasar", 3, || (clics() == 0).then_some(()));
    let mut manos = manos_en(medio);
    pausa(400);
    assert_eq!(clics(), 0, "las manos pasan por debajo");
    manos();

    sistema::enfocar(editor.id).unwrap();
    persona.teclas(&[0xffe3, 0xffe9, 0x20]);
    esperar("el atajo la abre con el teclado", 3, || g.activa().filter(|v| v.proceso == proceso.id()));
    pausa(500);
    foto("abierta");
    persona.teclas(&[ESC]);
    esperar("devuelve el teclado", 3, || g.activa().filter(|v| v.id == editor.id));
    let _ = proceso.kill();
    let _ = proceso.wait();
    // Se fue de golpe: su atajo queda libre.
    esperar("atajo libre", 3, || g.atajo("<Control><Alt>space").unwrap().then_some(()));
    g.atajo("").unwrap();
}

/// Las manos llevan el puntero ahí; al llamar a lo que devuelve, lo quitan.
fn manos_en((x, y): (i32, i32)) -> impl FnMut() {
    let g = gnome().unwrap();
    g.mover(x, y).unwrap();
    move || g.mover(700, 600).unwrap()
}

#[test]
#[ignore]
fn j_atajo_ocupado() {
    aqui();
    let g = gnome().unwrap();
    assert!(g.atajo("<Control><Alt>space").unwrap());
    let (app, mut proceso) = app();
    let config = app.with_file_name("datos").join("flexdive.toml");
    esperar("otro atajo", 15, || std::fs::read_to_string(&config).ok().filter(|t| t.contains("atajo = \"ctrl+alt+n\"")));
    let _ = proceso.kill();
    let _ = proceso.wait();
}

/// Con `SIN_EXTENSION=1`: flexDive la instala solo y dice que hay que volver a entrar.
#[test]
#[ignore]
fn k_se_instala_sola() {
    aqui();
    assert!(gnome().is_none());
    let (_, mut proceso) = app();
    let carpeta = PathBuf::from(std::env::var_os("XDG_DATA_HOME").unwrap()).join("gnome-shell/extensions/flexdive@flexdive");
    esperar("instalada", 15, || carpeta.join("permitidos").is_file().then_some(()));
    let lista = || String::from_utf8(Command::new("gsettings").args(["get", "org.gnome.shell", "enabled-extensions"]).output().unwrap().stdout).unwrap();
    esperar("encendida", 5, || lista().contains("flexdive@flexdive").then_some(()));
    assert_eq!(gnome::instalar().unwrap(), Some(Estado::FaltaVolverAEntrar));
    pausa(3_000);
    let _ = proceso.kill();
    let _ = proceso.wait();
}

/// En un programa de X11 se escribe pegando: llega igual, sale donde toca el clic y lo que tenías copiado sigue ahí.
#[test]
#[ignore]
fn n_programa_de_x11() {
    aqui();
    assert!(plataforma::portapapeles::poner("lo mío"));
    let mut p = Command::new("mousepad").env("GDK_BACKEND", "x11").spawn().unwrap();
    let v = esperar("editor", 12, || sistema::ventana_de("Mousepad"));
    esperar("delante", 5, || sistema::enfocar(v.id).ok());
    let frase = "Año nuevo: 你好 €";
    let t = Instant::now();
    sistema::escribir(frase).unwrap();
    println!("  escribir pegando: {} ms", t.elapsed().as_millis());
    let marco = sistema::marco_principal(4_000).unwrap();
    let leer = || sistema::leer_interfaz(&marco, None, 400).unwrap().elementos;
    esperar("lo escrito", 5, || leer().into_iter().find(|e| e.tipo == "Edit" && e.valor == frase));
    let menu = leer().into_iter().find(|e| e.tipo == "MenuItem").unwrap().centro;
    sistema::clic(menu.0, menu.1, Boton::Izquierdo, false).unwrap();
    esperar("menú abierto", 3, || (leer().iter().filter(|e| e.tipo == "MenuItem").count() > 8).then_some(()));
    assert_eq!(plataforma::portapapeles::texto().as_deref(), Some("lo mío"));
    let _ = p.kill();
    let _ = p.wait();
}

/// Un programa de otra carpeta no ve ni toca nada; y la captura, rápida.
#[test]
#[ignore]
fn m_solo_para_flexdive() {
    aqui();
    for metodo in ["Ventanas", "Pantalla", "Puntero", "Version"] {
        let r = Command::new("gdbus")
            .args(["call", "--session", "-d", "org.flexdive.Escritorio", "-o", "/org/flexdive/Escritorio", "-m"])
            .arg(format!("org.flexdive.Escritorio.{metodo}"))
            .output()
            .unwrap();
        assert!(!r.status.success() && String::from_utf8_lossy(&r.stderr).contains("NoPermitido"), "{metodo}: {r:?}");
    }
    let mide = |que: &str, f: &dyn Fn()| {
        let mut t: Vec<u128> = (0..7).map(|_| { let t = Instant::now(); f(); t.elapsed().as_micros() }).collect();
        t.sort_unstable();
        println!("  {que}: {:.1} ms", t[3] as f64 / 1000.0);
    };
    editor();
    let g = gnome().unwrap();
    mide("ventanas", &|| drop(g.ventanas()));
    mide("mover el ratón", &|| g.mover(500, 500).unwrap());
    mide("captura en GNOME", &|| drop(g.pantalla().unwrap()));
    mide("captura entera", &|| drop(sistema::captura_cruda().unwrap()));
}

/// Con «Actividades» encima (así empieza la sesión), el atajo abre la cápsula y lo que escribes le llega.
#[test]
#[ignore]
fn l_atajo_desde_actividades() {
    aqui();
    let (g, x) = (gnome().unwrap(), x11().unwrap());
    let persona = Persona::nueva();
    persona.lleva_el_raton(900, 660);
    let (_, mut proceso) = app();
    esperar("cápsula", 20, || g.ventanas().into_iter().find(|v| v.proceso == proceso.id()));
    let w = esperar("en XWayland", 3, || x.ventanas().into_iter().find(|w| x.titulo(*w).starts_with("flexDive")));
    pausa(4_000);
    let mut perdidas = 0;
    for vuelta in 0..12 {
        if vuelta > 0 {
            persona.teclas(&[0xffeb]);
            pausa(900);
        }
        persona.teclas(&[0xffe3, 0xffe9, 0x20]);
        pausa(600);
        // Abierta mide 680 de ancho; plegada, 300.
        let abierta = || g.ventanas().into_iter().any(|v| v.proceso == proceso.id() && v.marco.2 - v.marco.0 > 500);
        let (se_abrio, activa, foco) = (abierta(), g.activa().is_some_and(|v| v.proceso == proceso.id()), x.recibe_las_teclas(w));
        persona.teclas(&[ESC]);
        let inicio = Instant::now();
        while abierta() && inicio.elapsed() < Duration::from_millis(900) {
            pausa(20);
        }
        let llego = !abierta();
        println!("  {vuelta}: abierta {se_abrio}, activa {activa}, foco de X {foco}, le llega {llego} ({} ms)", inicio.elapsed().as_millis());
        if !(se_abrio && llego) {
            perdidas += 1;
            // Se cierra con el atajo para la vuelta siguiente.
            persona.teclas(&[0xffe3, 0xffe9, 0x20]);
            pausa(500);
        }
        pausa(300);
    }
    let _ = proceso.kill();
    let _ = proceso.wait();
    assert_eq!(perdidas, 0, "veces que no le llegó el teclado");
}

/// Para la documentación (`grabar.sh`): cuatro idiomas seguidos, sin tocar ningún ajuste. Escribe «una persona», letra a letra.
#[test]
#[ignore]
fn y_muestra() {
    aqui();
    let g = gnome().unwrap();
    let persona = Persona::nueva();
    persona.lleva_el_raton(900, 660);
    let (_, mut proceso) = app();
    esperar("cápsula", 20, || g.ventanas().into_iter().find(|v| v.proceso == proceso.id()));
    pausa(6_000);
    println!("  empieza");
    for que in ["draw a blue circle on the left", "dibuja una estrella amarilla", "dessine un triangle vert a droite", "zeichne ein kleines rotes Herz"] {
        persona.teclas(&[0xffe3, 0xffe9, 0x20]);
        pausa(700);
        for c in que.chars() {
            persona.teclas(&[c as u32]);
            pausa(40);
        }
        pausa(500);
        persona.teclas(&[0xff0d]);
        pausa(2_500);
    }
    let _ = proceso.kill();
    let _ = proceso.wait();
}
