//! El escritorio de Linux por X11: qué ventanas hay, cuál está delante y cómo pedirle cosas al gestor de ventanas (EWMH).
//!
//! Lo usan las manos y la cápsula. En una sesión Wayland solo se ven las ventanas que corren sobre XWayland.

use std::sync::OnceLock;
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
pub use x11rb;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    self, AtomEnum, ClientMessageEvent, ConnectionExt as _, CreateWindowAux, EventMask, MapState, PropMode, Window, WindowClass,
};
use x11rb::protocol::{Event, res, xinput};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

x11rb::atom_manager! {
    pub Atomos:
    AtomosPedidos {
        UTF8_STRING,
        WM_DELETE_WINDOW,
        WM_PROTOCOLS,
        _FLEXDIVE_FIN,
        _GTK_FRAME_EXTENTS,
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST,
        _NET_CLIENT_LIST_STACKING,
        _NET_CLOSE_WINDOW,
        _NET_FRAME_EXTENTS,
        _NET_SUPPORTED,
        _NET_WM_NAME,
        _NET_WM_PID,
        _NET_WM_PING,
        _NET_WM_STATE,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WM_STATE_HIDDEN,
        _NET_WM_STATE_SKIP_PAGER,
        _NET_WM_STATE_SKIP_TASKBAR,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DESKTOP,
        _NET_WM_WINDOW_TYPE_DIALOG,
        _NET_WM_WINDOW_TYPE_DOCK,
        _NET_WM_WINDOW_TYPE_NORMAL,
        _NET_WORKAREA,
    }
}

/// Izquierda, arriba, derecha y abajo, en píxeles de la pantalla.
pub type Bordes = (i32, i32, i32, i32);

pub struct X11 {
    pub c: RustConnection,
    pub raiz: Window,
    pub at: Atomos,
}

/// ¿La sesión es Wayland? Ahí X11 solo enseña una parte.
pub fn es_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
}

/// La conexión que comparten las preguntas (quien espera eventos abre la suya).
pub fn x11() -> Result<&'static X11> {
    static X: OnceLock<Result<X11, String>> = OnceLock::new();
    X.get_or_init(|| X11::nueva().map_err(|e| format!("{e:#}"))).as_ref().map_err(|e| anyhow!("{e}"))
}

impl X11 {
    pub fn nueva() -> Result<X11> {
        let (c, pantalla) = x11rb::connect(None).context("no hay un escritorio X11")?;
        let raiz = c.setup().roots[pantalla].root;
        let at = Atomos::new(&c)?.reply()?;
        res::query_version(&c, 1, 2)?;
        Ok(X11 { c, raiz, at })
    }

    /// Una lista de números de una propiedad (ventanas, átomos, medidas).
    pub fn numeros(&self, w: Window, propiedad: u32) -> Vec<u32> {
        let r = self.c.get_property(false, w, propiedad, AtomEnum::ANY, 0, 4096).ok().and_then(|p| p.reply().ok());
        r.and_then(|r| r.value32().map(Iterator::collect)).unwrap_or_default()
    }

    fn bytes(&self, w: Window, propiedad: u32) -> Vec<u8> {
        let r = self.c.get_property(false, w, propiedad, AtomEnum::ANY, 0, 4096).ok().and_then(|p| p.reply().ok());
        r.map(|r| r.value).unwrap_or_default()
    }

    pub fn titulo(&self, w: Window) -> String {
        let moderno = self.bytes(w, self.at._NET_WM_NAME);
        if !moderno.is_empty() {
            return String::from_utf8_lossy(&moderno).into_owned();
        }
        let viejo = self.bytes(w, AtomEnum::WM_NAME.into());
        // El nombre de antes es Latin-1, salvo que ya sea UTF-8.
        String::from_utf8(viejo).unwrap_or_else(|e| e.into_bytes().into_iter().map(char::from).collect())
    }

    /// Cómo se presenta el programa: («navigator», «firefox»).
    pub fn clase(&self, w: Window) -> (String, String) {
        let b = self.bytes(w, AtomEnum::WM_CLASS.into());
        let mut partes = b.split(|c| *c == 0).map(|p| String::from_utf8_lossy(p).into_owned());
        (partes.next().unwrap_or_default(), partes.next().unwrap_or_default())
    }

    /// El proceso de una ventana; 0 si no se sabe. El que dice el servidor vale también para los programas en caja (Flatpak,
    /// Snap), que por su cuenta dirían el número que tienen dentro.
    pub fn proceso(&self, w: Window) -> u32 {
        let pedido = res::ClientIdSpec { client: w, mask: res::ClientIdMask::LOCAL_CLIENT_PID };
        let r = res::query_client_ids(&self.c, &[pedido]).ok().and_then(|p| p.reply().ok());
        let real = r.and_then(|r| r.ids.iter().find_map(|i| i.value.first().copied())).filter(|p| *p != 0);
        real.or_else(|| self.numeros(w, self.at._NET_WM_PID).first().copied()).unwrap_or(0)
    }

    /// Todas las ventanas de programas, de delante a atrás.
    pub fn ventanas(&self) -> Vec<Window> {
        let mut v = self.numeros(self.raiz, self.at._NET_CLIENT_LIST_STACKING);
        if v.is_empty() {
            v = self.numeros(self.raiz, self.at._NET_CLIENT_LIST);
        }
        v.reverse();
        v
    }

    /// La que tiene el teclado; 0 si ninguna.
    pub fn activa(&self) -> Window {
        self.numeros(self.raiz, self.at._NET_ACTIVE_WINDOW).first().copied().unwrap_or(0)
    }

    /// A quién manda el servidor las teclas ahora mismo. Al pulsar un atajo global, la ventana recibe «perdiste el
    /// teclado» y enseguida «lo tienes»: esto no cambia entre medias.
    pub fn recibe_las_teclas(&self, w: Window) -> bool {
        self.c.get_input_focus().ok().and_then(|r| r.reply().ok()).is_some_and(|r| r.focus == w)
    }

    pub fn en_estado(&self, w: Window, estado: u32) -> bool {
        self.numeros(w, self.at._NET_WM_STATE).contains(&estado)
    }

    pub fn es_de_tipo(&self, w: Window, tipos: &[u32]) -> bool {
        self.numeros(w, self.at._NET_WM_WINDOW_TYPE).iter().any(|t| tipos.contains(t))
    }

    /// ¿Es el escritorio o una barra?
    pub fn es_del_escritorio(&self, w: Window) -> bool {
        self.es_de_tipo(w, &[self.at._NET_WM_WINDOW_TYPE_DESKTOP, self.at._NET_WM_WINDOW_TYPE_DOCK])
    }

    pub fn existe(&self, w: Window) -> bool {
        self.c.get_window_attributes(w).ok().and_then(|p| p.reply().ok()).is_some()
    }

    pub fn se_ve(&self, w: Window) -> bool {
        let a = self.c.get_window_attributes(w).ok().and_then(|p| p.reply().ok());
        a.is_some_and(|a| a.map_state == MapState::VIEWABLE)
    }

    /// Lo que dibuja el programa, sin el marco del gestor de ventanas.
    pub fn interior(&self, w: Window) -> Option<Bordes> {
        let g = self.c.get_geometry(w).ok()?.reply().ok()?;
        let o = self.c.translate_coordinates(w, self.raiz, 0, 0).ok()?.reply().ok()?;
        let (x, y) = (i32::from(o.dst_x), i32::from(o.dst_y));
        Some((x, y, x + i32::from(g.width), y + i32::from(g.height)))
    }

    /// La ventana como se ve: con su marco y sin la sombra que se dibujan los programas de GNOME.
    pub fn bordes(&self, w: Window) -> Option<Bordes> {
        let (x0, y0, x1, y1) = self.interior(w)?;
        let medida = |p| match self.numeros(w, p)[..] {
            [iz, de, ar, ab] => Some((iz as i32, de as i32, ar as i32, ab as i32)),
            _ => None,
        };
        let (iz, de, ar, ab) = medida(self.at._GTK_FRAME_EXTENTS)
            .map(|(a, b, c, d)| (-a, -b, -c, -d))
            .or_else(|| medida(self.at._NET_FRAME_EXTENTS))
            .unwrap_or_default();
        Some((x0 - iz, y0 - ar, x1 + de, y1 + ab))
    }

    pub fn puntero(&self) -> Option<(i32, i32)> {
        let p = self.c.query_pointer(self.raiz).ok()?.reply().ok()?;
        Some((p.root_x.into(), p.root_y.into()))
    }

    /// El área sin las barras del sistema: x, y, ancho y alto. `None` si el gestor de ventanas no la dice.
    pub fn area_de_trabajo(&self) -> Option<[i32; 4]> {
        match self.numeros(self.raiz, self.at._NET_WORKAREA)[..] {
            [x, y, w, h, ..] if w > 0 && h > 0 => Some([x as i32, y as i32, w as i32, h as i32]),
            _ => None,
        }
    }

    /// Un mensaje al gestor de ventanas sobre una ventana.
    pub fn pedir(&self, w: Window, que: u32, datos: [u32; 5]) -> Result<()> {
        let m = ClientMessageEvent::new(32, w, que, datos);
        self.c.send_event(false, self.raiz, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, m)?;
        self.c.flush()?;
        Ok(())
    }

    /// Trae una ventana al frente y le da el teclado, como si se eligiera en la barra de tareas (eso dice el 2).
    pub fn traer(&self, w: Window) -> Result<()> {
        self.pedir(w, self.at._NET_ACTIVE_WINDOW, [2, x11rb::CURRENT_TIME, self.activa(), 0, 0])
    }

    /// Le pide que se cierre, como la X.
    pub fn pedir_cierre(&self, w: Window) -> Result<()> {
        if self.numeros(self.raiz, self.at._NET_SUPPORTED).contains(&self.at._NET_CLOSE_WINDOW) {
            return self.pedir(w, self.at._NET_CLOSE_WINDOW, [x11rb::CURRENT_TIME, 2, 0, 0, 0]);
        }
        let m = ClientMessageEvent::new(32, w, self.at.WM_PROTOCOLS, [self.at.WM_DELETE_WINDOW, x11rb::CURRENT_TIME, 0, 0, 0]);
        self.c.send_event(false, w, EventMask::NO_EVENT, m)?;
        self.c.flush()?;
        Ok(())
    }

    /// Pone o quita estados de una ventana ya abierta (sin botón en la barra, por ejemplo).
    pub fn poner_estado(&self, w: Window, si: bool, estados: [u32; 2]) -> Result<()> {
        self.pedir(w, self.at._NET_WM_STATE, [si.into(), estados[0], estados[1], 1, 0])
    }

    pub fn poner_tipo(&self, w: Window, tipo: u32) -> Result<()> {
        self.c.change_property32(PropMode::REPLACE, w, self.at._NET_WM_WINDOW_TYPE, AtomEnum::ATOM, &[tipo])?;
        self.c.flush()?;
        Ok(())
    }

    /// Una ventana invisible para recibir mensajes propios.
    pub fn buzon(&self) -> Result<Window> {
        let w = self.c.generate_id()?;
        self.c.create_window(0, w, self.raiz, -1, -1, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &CreateWindowAux::new())?.check()?;
        Ok(w)
    }
}

/// ¿El programa de esa ventana dejó de atender? Se le pregunta como hace el escritorio y se espera un segundo.
pub fn colgada(w: Window) -> bool {
    // Conexión propia: la respuesta llega como un evento.
    let Ok(x) = X11::nueva() else { return false };
    if !x.numeros(w, x.at.WM_PROTOCOLS).contains(&x.at._NET_WM_PING) {
        return false;
    }
    let pregunta = || -> Result<()> {
        let oir = xproto::ChangeWindowAttributesAux::new().event_mask(EventMask::SUBSTRUCTURE_NOTIFY);
        x.c.change_window_attributes(x.raiz, &oir)?.check()?;
        let m = ClientMessageEvent::new(32, w, x.at.WM_PROTOCOLS, [x.at._NET_WM_PING, x11rb::CURRENT_TIME, w, 0, 0]);
        x.c.send_event(false, w, EventMask::NO_EVENT, m)?;
        x.c.flush()?;
        Ok(())
    };
    if pregunta().is_err() {
        return false;
    }
    let fin = std::time::Instant::now() + Duration::from_secs(1);
    while std::time::Instant::now() < fin {
        match x.c.poll_for_event() {
            Ok(Some(Event::ClientMessage(m))) if m.type_ == x.at.WM_PROTOCOLS => {
                let d = m.data.as_data32();
                if d[0] == x.at._NET_WM_PING && d[2] == w {
                    return false;
                }
            }
            Ok(Some(_)) => {}
            Ok(None) => std::thread::sleep(Duration::from_millis(1)),
            Err(_) => return false,
        }
    }
    x.existe(w)
}

/// Un gesto del teclado o del ratón, en cualquier programa. `suyo`: lo hizo la persona y no las manos.
#[derive(Clone, Copy, Debug)]
pub struct Gesto {
    pub que: Que,
    pub suyo: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Que {
    /// El símbolo de la tecla.
    Tecla(u32),
    Movio,
}

/// El que usan las manos para teclear y mover el ratón: no es una persona.
fn simulados(x: &X11) -> Vec<u16> {
    let r = xinput::xi_query_device(&x.c, 0u16).ok().and_then(|p| p.reply().ok());
    r.map(|r| r.infos.iter().filter(|d| String::from_utf8_lossy(&d.name).contains("XTEST")).map(|d| d.deviceid).collect())
        .unwrap_or_default()
}

/// Llama a `con` con cada tecla (y cada movimiento del ratón, si se pide), sin quitárselos a nadie. No vuelve salvo error.
pub fn vigilar(raton: bool, con: impl Fn(&X11, Gesto)) -> Result<()> {
    let x = X11::nueva()?;
    xinput::xi_query_version(&x.c, 2, 2)?.reply().context("este escritorio no deja vigilar el teclado")?;
    let mascara = if raton { xinput::XIEventMask::RAW_MOTION } else { xinput::XIEventMask::RAW_KEY_PRESS };
    let pedidos = [
        xinput::EventMask { deviceid: xinput::Device::ALL_MASTER.into(), mask: vec![mascara] },
        // Al conectar otro ratón o teclado, los números de los simulados se vuelven a mirar.
        xinput::EventMask { deviceid: xinput::Device::ALL.into(), mask: vec![xinput::XIEventMask::HIERARCHY] },
    ];
    xinput::xi_select_events(&x.c, x.raiz, &pedidos)?.check()?;
    let mut de_las_manos = simulados(&x);
    let mut teclas = Teclas::leer(&x)?;
    loop {
        match x.c.wait_for_event()? {
            Event::XinputRawKeyPress(e) => {
                let que = Que::Tecla(teclas.simbolo(e.detail as u8));
                con(&x, Gesto { que, suyo: !de_las_manos.contains(&e.sourceid) });
            }
            Event::XinputRawMotion(e) => con(&x, Gesto { que: Que::Movio, suyo: !de_las_manos.contains(&e.sourceid) }),
            Event::XinputHierarchy(_) => de_las_manos = simulados(&x),
            Event::MappingNotify(m) if m.request == xproto::Mapping::KEYBOARD => teclas = Teclas::leer(&x)?,
            _ => {}
        }
    }
}

/// Qué símbolo da cada tecla del teclado.
pub struct Teclas {
    primera: u8,
    por_tecla: usize,
    simbolos: Vec<u32>,
}

impl Teclas {
    pub fn leer(x: &X11) -> Result<Teclas> {
        let (min, max) = (x.c.setup().min_keycode, x.c.setup().max_keycode);
        let r = x.c.get_keyboard_mapping(min, max - min + 1)?.reply()?;
        Ok(Teclas { primera: min, por_tecla: usize::from(r.keysyms_per_keycode).max(1), simbolos: r.keysyms })
    }

    fn simbolo(&self, tecla: u8) -> u32 {
        let i = usize::from(tecla.saturating_sub(self.primera)) * self.por_tecla;
        self.simbolos.get(i).copied().unwrap_or(0)
    }

    /// La tecla que da ese símbolo; también la de un segundo idioma del teclado (la «N» con el ruso puesto).
    pub fn con(&self, simbolo: u32) -> Option<u8> {
        let fila = self.simbolos.chunks(self.por_tecla).position(|t| t.first() == Some(&simbolo));
        let fila = fila.or_else(|| self.simbolos.chunks(self.por_tecla).position(|t| t.contains(&simbolo)))?;
        u8::try_from(fila).ok()?.checked_add(self.primera)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_tecla_de_un_simbolo() {
        // Dos idiomas: «n» y «N»; en el otro, «т».
        let t = Teclas { primera: 8, por_tecla: 4, simbolos: vec![0x20, 0, 0, 0, 0x6ca, 0x6ea, 0x6e, 0x4e, 0x6b, 0x4b, 0, 0] };
        assert_eq!((t.con(0x20), t.con(0x6e), t.con(0x6b), t.con(0x99)), (Some(8), Some(9), Some(10), None));
        assert_eq!((t.simbolo(10), t.simbolo(200), t.simbolo(1)), (0x6b, 0, 0x20));
    }
}
