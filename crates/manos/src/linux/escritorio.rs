//! Ventanas, puntero y teclado global: por X11 o, en GNOME con Wayland, por su extensión.

use anyhow::{Result, bail};
use plataforma::gnome::{self, gnome};
use plataforma::x11::x11rb::protocol::xfixes;
use plataforma::x11::{self, Bordes, Que, X11, x11};

use super::programas;
use crate::sistema::Ventana;

const ESC: u32 = 0xff1b;

/// Lo que dura un cuadro en los programas que miran el ratón una vez por cuadro; 0 si reciben todos sus movimientos.
pub const CUADRO_US: u64 = 18_000;

/// Programas que ejecutan a otros: el nombre que vale es el que da la ventana.
const INTERPRETES: &[&str] = &["python", "java", "electron", "node", "gjs", "ruby", "perl", "wine", "mono", "bwrap", "qemu"];

/// Aquí las medidas ya son las reales.
pub fn pixeles_reales() {}

/// Hora, minuto, segundo y milésima del reloj de la persona.
pub fn hora_local() -> (u16, u16, u16, u16) {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    // SAFETY: `localtime_r` llena la estructura, que vive aquí; si falla, queda a cero.
    let t = unsafe {
        let segundos = d.as_secs() as libc::time_t;
        let mut t: libc::tm = std::mem::zeroed();
        libc::localtime_r(&segundos, &mut t);
        t
    };
    (t.tm_hour as u16, t.tm_min as u16, t.tm_sec as u16, d.subsec_millis() as u16)
}

/// Solo cuentan las teclas que pulsa la persona, no las de las manos.
pub fn vigilar_esc() {
    // Solo para pruebas automáticas: el teclado simulado cuenta como el tuyo.
    let simulado = std::env::var_os("FLEXDIVE_TECLADO_PRUEBA").is_some();
    std::thread::spawn(move || {
        if let Some(g) = gnome() {
            let r = g.escuchar("EscPulsado", |_| {
                crate::sistema::esc_pulsado();
                true
            });
            if let Err(e) = r {
                crate::sistema::anotar("ERROR", &format!("no pude vigilar Esc: {e:#}"));
            }
            return;
        }
        let r = x11::vigilar(false, |_, g| {
            if g.que == Que::Tecla(ESC) && (g.suyo || simulado) {
                crate::sistema::esc_pulsado();
            }
        });
        if let Err(e) = r {
            crate::sistema::anotar("ERROR", &format!("no pude vigilar Esc: {e:#}"));
        }
    });
}

/// El cursor de espera o el de «abriendo un programa».
pub fn ocupado() -> bool {
    let nombre = || -> Result<String> {
        let x = x11()?;
        xfixes::query_version(&x.c, 5, 0)?.reply()?;
        Ok(String::from_utf8_lossy(&xfixes::get_cursor_image_and_name(&x.c)?.reply()?.name).into_owned())
    };
    nombre().is_ok_and(|n| ["wait", "watch", "progress", "left_ptr_watch", "half-busy"].contains(&n.as_str()))
}

/// Espera a que el programa de esa ventana acabe lo que hace y vuelva a atender, como mucho `tope`: mientras calcula
/// puede tirar lo que se le teclea.
pub fn esperar_atencion(id: isize, tope: std::time::Duration) {
    use std::time::{Duration, Instant};
    let fin = Instant::now() + tope;
    // Desde cuándo está libre, si estuvo ocupado: algunos contestan a mitad del cálculo y vuelven a él.
    let mut libre: Option<Instant> = None;
    while Instant::now() < fin {
        // Preguntar ya espera la respuesta.
        let antes = Instant::now();
        if colgada(id) || antes.elapsed() > Duration::from_millis(30) {
            libre = Some(Instant::now());
        } else if libre.is_none_or(|l| l.elapsed() >= Duration::from_millis(60)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// ¿No responde?
pub fn colgada(id: isize) -> bool {
    if let Some(g) = gnome() {
        return g.ventana(id).is_some_and(|v| v.colgada());
    }
    x11::colgada(id as u32)
}

fn con<T>(f: impl FnOnce(&X11) -> T) -> Option<T> {
    x11().ok().map(f)
}

/// El archivo `.desktop` del programa de esa ventana; vacío si no se sabe.
pub fn app_de(id: isize) -> String {
    if let Some(g) = gnome() {
        return g.ventana(id).and_then(|v| programas::el_de_la_ventana(&v.clase, v.programa.trim_end_matches(".desktop"))).unwrap_or_default();
    }
    let (instancia, clase) = con(|x| x.clase(id as u32)).unwrap_or_default();
    programas::el_de_la_ventana(&clase, &instancia).unwrap_or_default()
}

/// Izquierda, arriba, derecha y abajo de una ventana, en píxeles de la pantalla.
pub fn bordes(id: isize) -> Option<(i32, i32, i32, i32)> {
    match gnome() {
        Some(g) => g.ventana(id).map(|v| v.marco),
        None => con(|x| x.bordes(id as u32)).flatten(),
    }
}

/// Desde dónde cuentan los controles de una ventana que dice medir `medida`. En Wayland unos programas (GTK) cuentan su
/// sombra y otros (Firefox) no: se nota en la medida.
pub(super) fn interior(id: isize, medida: Option<(i32, i32)>) -> Option<Bordes> {
    match gnome() {
        Some(g) => g.ventana(id).map(|v| el_que_mide([v.interior, v.marco], medida)),
        None => con(|x| x.interior(id as u32)).flatten(),
    }
}

fn el_que_mide([con_sombra, sin_sombra]: [Bordes; 2], medida: Option<(i32, i32)>) -> Bordes {
    let Some((w, h)) = medida else { return con_sombra };
    let lejos = |b: Bordes| (b.2 - b.0 - w).abs() + (b.3 - b.1 - h).abs();
    if lejos(sin_sombra) < lejos(con_sombra) { sin_sombra } else { con_sombra }
}

pub fn puntero() -> Option<(i32, i32)> {
    match gnome() {
        Some(g) => g.puntero(),
        None => con(X11::puntero).flatten(),
    }
}

/// El nombre del programa: el de su ejecutable, salvo que sea de los que ejecutan a otros.
fn nombre_del_programa(pid: u32, clase: impl FnOnce() -> (String, String)) -> String {
    let ruta = std::fs::read_link(format!("/proc/{pid}/exe")).ok();
    let exe = ruta.and_then(|r| r.file_name().map(|n| n.to_string_lossy().trim_end_matches(" (deleted)").to_string())).unwrap_or_default();
    if exe.is_empty() || INTERPRETES.iter().any(|i| exe.starts_with(i)) {
        let (instancia, clase) = clase();
        return if clase.is_empty() { instancia } else { clase };
    }
    exe
}

/// Ventanas que una persona reconocería: con título, sin dueño y con botón en la barra.
fn es_de_usuario(x: &X11, id: u32) -> bool {
    let de_otra = || x.numeros(id, x11::x11rb::protocol::xproto::AtomEnum::WM_TRANSIENT_FOR.into()).first().is_some_and(|d| *d != 0 && *d != x.raiz);
    !x.es_del_escritorio(id) && !x.en_estado(id, x.at._NET_WM_STATE_SKIP_TASKBAR) && !x.titulo(id).trim().is_empty() && !de_otra()
}

/// La que tiene el teclado; 0 si ninguna.
pub fn activa() -> isize {
    if let Some(g) = gnome() {
        return g.activa().map_or(0, |v| v.id);
    }
    con(X11::activa).unwrap_or(0) as isize
}

fn de_gnome(v: gnome::Ventana) -> Ventana {
    let (minimizada, activa) = (v.minimizada(), v.activa());
    let programa = nombre_del_programa(v.proceso, || (v.programa.trim_end_matches(".desktop").to_string(), v.clase));
    Ventana { id: v.id, titulo: v.titulo, programa, minimizada, activa }
}

/// Una ventana tal como está ahora.
pub fn describir(id: isize) -> Ventana {
    if let Some(v) = gnome().and_then(|g| g.ventana(id)) {
        return de_gnome(v);
    }
    con(|x| Ventana {
        id,
        titulo: x.titulo(id as u32),
        programa: nombre_del_programa(x.proceso(id as u32), || x.clase(id as u32)),
        minimizada: x.en_estado(id as u32, x.at._NET_WM_STATE_HIDDEN),
        activa: x.activa() == id as u32,
    })
    .unwrap_or(Ventana { id, titulo: String::new(), programa: String::new(), minimizada: false, activa: false })
}

/// Las de la persona, de delante a atrás.
pub fn ventanas() -> Vec<Ventana> {
    if let Some(g) = gnome() {
        return g.ventanas().into_iter().filter(gnome::Ventana::de_usuario).map(de_gnome).collect();
    }
    let ids = con(|x| x.ventanas().into_iter().filter(|w| es_de_usuario(x, *w)).collect::<Vec<_>>()).unwrap_or_default();
    ids.into_iter().map(|w| describir(w as isize)).collect()
}

/// La trae al frente.
pub fn traer(id: isize) {
    let _ = match gnome() {
        Some(g) => g.traer(id).map(drop),
        None => con(|x| x.traer(id as u32)).unwrap_or(Ok(())),
    };
}

/// El segundo intento: aquí Alt no cambia nada, pero el gestor de ventanas pudo estar ocupado.
pub fn traer_con_alt_pulsada(id: isize) {
    traer(id);
}

/// ¿Es el escritorio o una barra del sistema?
pub fn es_del_escritorio(id: isize) -> bool {
    // Las que cuenta GNOME ya son todas de programas.
    gnome().is_none() && con(|x| x.es_del_escritorio(id as u32)).unwrap_or(false)
}

/// Le pide que se cierre, como la X.
pub fn pedir_cierre(id: isize) -> Result<()> {
    match gnome() {
        Some(g) if g.cerrar(id)? => Ok(()),
        Some(_) => bail!("esa ventana ya no está"),
        None => x11()?.pedir_cierre(id as u32),
    }
}

pub fn existe(id: isize) -> bool {
    match gnome() {
        Some(g) => g.ventana(id).is_some(),
        None => con(|x| x.existe(id as u32)).unwrap_or(false),
    }
}

pub fn se_ve(id: isize) -> bool {
    match gnome() {
        Some(g) => g.ventana(id).is_some_and(|v| !v.minimizada()),
        None => con(|x| x.se_ve(id as u32)).unwrap_or(false),
    }
}

/// El proceso de una ventana.
pub fn proceso_de(id: isize) -> u32 {
    match gnome() {
        Some(g) => g.ventana(id).map_or(0, |v| v.proceso),
        None => con(|x| x.proceso(id as u32)).unwrap_or(0),
    }
}

/// Las ventanas a la vista de un proceso (sus avisos también).
pub fn del_proceso(pid: u32) -> Vec<isize> {
    if let Some(g) = gnome() {
        return g.ventanas().into_iter().filter(|v| pid != 0 && v.proceso == pid && !v.minimizada()).map(|v| v.id).collect();
    }
    let suyas = |x: &X11| x.ventanas().into_iter().filter(|w| x.proceso(*w) == pid && x.se_ve(*w)).map(|w| w as isize).collect();
    if pid == 0 { Vec::new() } else { con(suyas).unwrap_or_default() }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn con_sombra_o_sin_ella() {
        let (con, sin) = ((92, 125, 784, 694), (118, 148, 758, 665));
        assert_eq!(el_que_mide([con, sin], Some((692, 569))), con);
        assert_eq!(el_que_mide([con, sin], Some((640, 517))), sin);
        assert_eq!(el_que_mide([con, sin], None), con);
    }
}
