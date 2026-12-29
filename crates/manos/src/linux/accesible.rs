//! El árbol de controles de una ventana, por AT-SPI. Se pregunta por muchos a la vez: de uno en uno, una ventana grande
//! tardaría segundos.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use futures_util::future::join_all;
use plataforma::gnome::gnome;
use plataforma::x11::Bordes;
use zbus::Connection;
use zbus::zvariant::{DynamicType, OwnedObjectPath, OwnedValue, Type};

use super::{dbus, escritorio};

const ACCESIBLE: &str = "org.a11y.atspi.Accessible";
const COMPONENTE: &str = "org.a11y.atspi.Component";
const TEXTO: &str = "org.a11y.atspi.Text";
const ACCION: &str = "org.a11y.atspi.Action";

/// Cuántos se preguntan a la vez, y hasta dónde se lee.
const JUNTOS: usize = 128;
const MAX_NODOS: usize = 6_000;
const PLAZO: Duration = Duration::from_millis(2_500);

/// Lo que es cada control (los números de AT-SPI).
pub mod papel {
    pub const CASILLA: u32 = 7;
    pub const CASILLA_DE_MENU: u32 = 8;
    pub const COMBO: u32 = 11;
    pub const IMAGEN: [u32; 2] = [26, 27];
    pub const ETIQUETA: [u32; 5] = [29, 73, 81, 83, 116];
    pub const ELEMENTO: u32 = 32;
    pub const MENU: u32 = 33;
    pub const BARRA_DE_MENU: u32 = 34;
    pub const ELEMENTO_DE_MENU: [u32; 2] = [35, 59];
    pub const PESTANA: u32 = 37;
    pub const GRUPO_DE_PESTANAS: u32 = 38;
    pub const CLAVE: u32 = 40;
    pub const BOTON: [u32; 3] = [43, 62, 129];
    pub const OPCION: [u32; 2] = [44, 45];
    pub const DESLIZADOR: u32 = 51;
    pub const NUMERO: u32 = 52;
    pub const CELDA: u32 = 56;
    pub const CABECERA: [u32; 3] = [10, 57, 58];
    pub const TERMINAL: u32 = 60;
    pub const TEXTO: u32 = 61;
    pub const BARRA: u32 = 63;
    pub const ENTRADA: [u32; 3] = [76, 77, 79];
    pub const DOCUMENTO: [u32; 6] = [82, 92, 93, 94, 95, 96];
    pub const ENLACE: u32 = 88;
    pub const RAMA: u32 = 91;
}

/// Cómo está cada control (los bits de AT-SPI).
pub mod estado {
    pub const ACTIVA: u32 = 1;
    pub const EDITABLE: u32 = 7;
    pub const CON_EL_TECLADO: u32 = 12;
    pub const ELEGIDO: u32 = 23;
    pub const A_LA_VISTA: u32 = 25;
}

/// Dónde vive un control: el programa y su ruta dentro de él.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Nodo {
    programa: String,
    ruta: OwnedObjectPath,
}

/// Un control tal como estaba al leerlo.
#[derive(Clone, Debug)]
pub struct Visto {
    pub nodo: Nodo,
    pub papel: u32,
    estados: u64,
}

impl Visto {
    pub fn esta(&self, e: u32) -> bool {
        self.estados >> e & 1 == 1
    }
}

type Hijos = Vec<(String, OwnedObjectPath)>;

#[derive(Clone)]
pub struct Arbol(Connection);

impl Arbol {
    pub fn nuevo() -> Result<Arbol> {
        dbus::accesible().map(Arbol)
    }

    async fn pedir<R>(&self, n: &Nodo, interfaz: &str, metodo: &str, con: &(impl serde::Serialize + DynamicType)) -> Option<R>
    where
        R: serde::de::DeserializeOwned + Type,
    {
        let r = self.0.call_method(Some(n.programa.as_str()), &n.ruta, Some(interfaz), metodo, con).await.ok()?;
        r.body().deserialize::<R>().ok()
    }

    async fn propiedad<T: TryFrom<OwnedValue>>(&self, n: &Nodo, interfaz: &str, cual: &str) -> Option<T> {
        let v: OwnedValue = self.pedir(n, "org.freedesktop.DBus.Properties", "Get", &(interfaz, cual)).await?;
        T::try_from(v).ok()
    }

    async fn hijos_de(&self, n: &Nodo) -> Vec<Nodo> {
        let h: Hijos = self.pedir(n, ACCESIBLE, "GetChildren", &()).await.unwrap_or_default();
        h.into_iter().filter(|(_, r)| !r.as_str().ends_with("/null")).map(|(programa, ruta)| Nodo { programa, ruta }).collect()
    }

    async fn nombre_de(&self, n: &Nodo) -> String {
        self.propiedad(n, ACCESIBLE, "Name").await.unwrap_or_default()
    }

    async fn estados_de(&self, n: &Nodo) -> Option<u64> {
        let e: Vec<u32> = self.pedir(n, ACCESIBLE, "GetState", &()).await?;
        Some(e.iter().take(2).enumerate().fold(0, |t, (i, v)| t | u64::from(*v) << (32 * i)))
    }

    async fn ver(&self, nodo: Nodo) -> Option<Visto> {
        let (papel, estados) = futures_util::join!(self.pedir::<u32>(&nodo, ACCESIBLE, "GetRole", &()), self.estados_de(&nodo));
        Some(Visto { papel: papel?, estados: estados?, nodo })
    }

    /// Todos los de `nodos` a la vez, por tandas.
    async fn a_la_vez<'a, T, F: Future<Output = T>>(nodos: impl Iterator<Item = &'a Nodo>, f: impl Fn(&'a Nodo) -> F) -> Vec<T> {
        let (mut salida, todos) = (Vec::new(), nodos.collect::<Vec<_>>());
        for tanda in todos.chunks(JUNTOS) {
            salida.extend(join_all(tanda.iter().map(|n| f(n))).await);
        }
        salida
    }

    /// La ventana en el árbol: el marco de ese proceso con ese título, el que está activo o el único que hay.
    pub fn ventana(&self, id: isize) -> Result<Visto> {
        let (pid, titulo) = (escritorio::proceso_de(id), escritorio::describir(id).titulo);
        zbus::block_on(async {
            let raiz = Nodo { programa: "org.a11y.atspi.Registry".into(), ruta: OwnedObjectPath::try_from("/org/a11y/atspi/accessible/root")? };
            let programas = self.hijos_de(&raiz).await;
            let procesos = Self::a_la_vez(programas.iter(), |p| self.proceso_de(p)).await;
            let mut suyos: Vec<Nodo> = programas.iter().zip(&procesos).filter(|(_, p)| **p == Some(pid)).map(|(n, _)| n.clone()).collect();
            // Un programa en caja habla por un intermediario, con otro proceso: se le reconoce por el título.
            let por_titulo = suyos.is_empty();
            if por_titulo {
                suyos = programas;
            }
            let marcos: Vec<Nodo> = Self::a_la_vez(suyos.iter(), |p| self.hijos_de(p)).await.into_iter().flatten().collect();
            let nombres = Self::a_la_vez(marcos.iter(), |m| self.nombre_de(m)).await;
            let vistos = Self::a_la_vez(marcos.iter(), |m| self.ver(m.clone())).await;
            let mut quedan: Vec<(String, Visto)> = nombres.into_iter().zip(vistos).filter_map(|(n, v)| Some((n, v?))).collect();
            let unico = quedan.len() == 1 && !por_titulo;
            let i = quedan
                .iter()
                .position(|(n, _)| *n == titulo)
                .or_else(|| quedan.iter().position(|(_, v)| !por_titulo && v.esta(estado::ACTIVA) && escritorio::activa() == id))
                .or(unico.then_some(0));
            i.map(|i| quedan.swap_remove(i).1).ok_or_else(|| anyhow!("«{titulo}» no publica sus controles"))
        })
    }

    async fn proceso_de(&self, n: &Nodo) -> Option<u32> {
        let r = self.0.call_method(Some("org.freedesktop.DBus"), "/", Some("org.freedesktop.DBus"), "GetConnectionUnixProcessID", &n.programa.as_str()).await;
        r.ok()?.body().deserialize().ok()
    }

    /// Recorre desde `raiz`, por capas. `entrar`: si se miran los de dentro de ese.
    pub fn recorrer(&self, raiz: &Visto, tope: usize, entrar: impl Fn(&Visto) -> bool) -> Vec<Visto> {
        let fin = Instant::now() + PLAZO;
        zbus::block_on(async {
            let mut todos: Vec<Visto> = Vec::new();
            let mut capa = vec![raiz.clone()];
            while !capa.is_empty() && todos.len() < tope.min(MAX_NODOS) && Instant::now() < fin {
                let hijos = Self::a_la_vez(capa.iter().map(|v| &v.nodo), |n| self.hijos_de(n)).await.concat();
                let vistos = Self::a_la_vez(hijos.iter(), |n| self.ver(n.clone())).await;
                capa.clear();
                for v in vistos.into_iter().flatten() {
                    if entrar(&v) {
                        capa.push(v.clone());
                    }
                    todos.push(v);
                }
            }
            todos
        })
    }

    pub fn nombres<'a>(&self, de: impl Iterator<Item = &'a Visto>) -> Vec<String> {
        zbus::block_on(Self::a_la_vez(de.map(|v| &v.nodo), |n| self.nombre_de(n)))
    }

    pub fn nombre(&self, n: &Nodo) -> Option<String> {
        zbus::block_on(self.propiedad(n, ACCESIBLE, "Name"))
    }

    /// Los textos (lo escrito en un campo). Como mucho `max` letras.
    pub fn textos<'a>(&self, de: impl Iterator<Item = &'a Nodo>, max: i32) -> Vec<Option<String>> {
        zbus::block_on(Self::a_la_vez(de, |n| async move {
            // Pedir más letras de las que hay no gusta a todos los programas.
            let hay: i32 = self.propiedad(n, TEXTO, "CharacterCount").await?;
            self.pedir(n, TEXTO, "GetText", &(0i32, hay.min(max))).await
        }))
    }

    /// Dónde está cada uno, en píxeles de la pantalla.
    pub fn sitios<'a>(&self, raiz: &Visto, ventana: isize, de: impl Iterator<Item = &'a Visto>) -> Vec<Option<Bordes>> {
        zbus::block_on(async {
            let marco = self.sitio(&raiz.nodo, 0).await;
            let interior = escritorio::interior(ventana, marco.map(|m| (m.2 - m.0, m.3 - m.1)));
            let ajuste = if gnome().is_some() { Ajuste::en_wayland(marco, interior) } else { Ajuste::entre(marco, interior) };
            Self::a_la_vez(de.map(|v| &v.nodo), |n| self.sitio(n, 0)).await.into_iter().map(|s| s.map(|s| ajuste.aplicar(s))).collect()
        })
    }

    async fn sitio(&self, n: &Nodo, respecto: u32) -> Option<Bordes> {
        let ((x, y, w, h),): ((i32, i32, i32, i32),) = self.pedir(n, COMPONENTE, "GetExtents", &respecto).await?;
        (w > 1 && h > 1).then_some((x, y, x.saturating_add(w), y.saturating_add(h)))
    }

    pub fn estados(&self, n: &Nodo) -> Option<Visto> {
        zbus::block_on(self.ver(n.clone()))
    }

    /// Hace lo que haría un clic, sin el ratón: la acción que se llame así o, si ninguna, la primera.
    pub fn accionar(&self, n: &Nodo, preferidas: &[&str]) -> bool {
        zbus::block_on(async {
            let cuantas: i32 = self.propiedad(n, ACCION, "NActions").await.unwrap_or(0);
            let mut cual = 0;
            for i in 0..cuantas.min(8) {
                let nombre: String = self.pedir(n, ACCION, "GetName", &i).await.unwrap_or_default();
                if preferidas.contains(&nombre.to_lowercase().as_str()) {
                    cual = i;
                    break;
                }
            }
            cuantas > 0 && self.pedir::<bool>(n, ACCION, "DoAction", &cual).await.unwrap_or(false)
        })
    }

    /// Elige un hijo de un grupo (una pestaña).
    pub fn elegir(&self, n: &Nodo) -> bool {
        zbus::block_on(async {
            let (Some(padre), Some(i)) = (self.padre_de(n).await, self.pedir::<i32>(n, ACCESIBLE, "GetIndexInParent", &()).await) else { return false };
            self.pedir::<bool>(&padre, "org.a11y.atspi.Selection", "SelectChild", &i).await.unwrap_or(false)
        })
    }

    async fn padre_de(&self, n: &Nodo) -> Option<Nodo> {
        let v: OwnedValue = self.pedir(n, "org.freedesktop.DBus.Properties", "Get", &(ACCESIBLE, "Parent")).await?;
        let (programa, ruta): (String, OwnedObjectPath) = v.try_into().ok()?;
        Some(Nodo { programa, ruta })
    }

    pub fn padre(&self, n: &Nodo) -> Option<Nodo> {
        zbus::block_on(self.padre_de(n))
    }

    pub fn dar_el_teclado(&self, n: &Nodo) -> bool {
        zbus::block_on(self.pedir::<bool>(n, COMPONENTE, "GrabFocus", &())).unwrap_or(false)
    }

    pub fn hijos(&self, n: &Nodo) -> Vec<Visto> {
        zbus::block_on(async {
            let h = self.hijos_de(n).await;
            Self::a_la_vez(h.iter(), |n| self.ver(n.clone())).await.into_iter().flatten().collect()
        })
    }
}

/// Algunos programas dicen el sitio dentro de su ventana y no en la pantalla, o sin contar la escala.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Ajuste {
    dx: i32,
    dy: i32,
    escala: f64,
}

impl Ajuste {
    fn entre(marco: Option<Bordes>, interior: Option<Bordes>) -> Ajuste {
        let nada = Ajuste { dx: 0, dy: 0, escala: 1.0 };
        let (Some(m), Some(i)) = (marco, interior) else { return nada };
        let razon = f64::from(i.2 - i.0) / f64::from((m.2 - m.0).max(1));
        // Solo escalas de verdad (125 %, 150 %, 200 %): la sombra de la ventana cambia el ancho mucho menos.
        let escala = if (1.2..=4.1).contains(&razon) { (razon * 4.0).round() / 4.0 } else { 1.0 };
        let relativo = (m.0, m.1) == (0, 0) && (i.0, i.1) != (0, 0);
        if relativo { Ajuste { dx: i.0, dy: i.1, escala } } else { Ajuste { escala, ..nada } }
    }

    /// En Wayland un programa no sabe dónde está en la pantalla: cuenta desde su propia esquina, con sombra o sin ella. Vale
    /// la distancia entre donde dice que está su ventana y donde está.
    fn en_wayland(marco: Option<Bordes>, sitio: Option<Bordes>) -> Ajuste {
        let (dx, dy) = marco.zip(sitio).map_or((0, 0), |(m, s)| (s.0 - m.0, s.1 - m.1));
        Ajuste { dx, dy, escala: 1.0 }
    }

    fn aplicar(self, (x0, y0, x1, y1): Bordes) -> Bordes {
        let e = |v: i32| (f64::from(v) * self.escala).round() as i32;
        (e(x0) + self.dx, e(y0) + self.dy, e(x1) + self.dx, e(y1) + self.dy)
    }
}

/// Los tipos de control, con los nombres que usa el resto (los de Windows).
pub fn tipo(v: &Visto) -> Option<&'static str> {
    use papel::*;
    let editable = v.esta(estado::EDITABLE);
    let tabla: [(&[u32], &str); 21] = [
        (&BOTON, "Button"),
        (&ENTRADA, "Edit"),
        (&[CLAVE, TERMINAL], "Edit"),
        (&[ENLACE], "Hyperlink"),
        (&[ELEMENTO], "ListItem"),
        (&ELEMENTO_DE_MENU, "MenuItem"),
        (&[MENU, CASILLA_DE_MENU], "MenuItem"),
        (&[PESTANA], "TabItem"),
        (&[CASILLA], "CheckBox"),
        (&OPCION, "RadioButton"),
        (&[COMBO], "ComboBox"),
        (&[DESLIZADOR], "Slider"),
        (&[RAMA], "TreeItem"),
        (&[CELDA], "DataItem"),
        (&IMAGEN, "Image"),
        (&DOCUMENTO, "Document"),
        (&[BARRA_DE_MENU], "MenuBar"),
        (&[BARRA], "ToolBar"),
        (&[NUMERO], "Spinner"),
        (&[GRUPO_DE_PESTANAS], "Tab"),
        (&CABECERA, "Header"),
    ];
    if v.papel == TEXTO {
        return Some(if editable { "Edit" } else { "Text" });
    }
    if ETIQUETA.contains(&v.papel) {
        return Some("Text");
    }
    tabla.iter().find(|(p, _)| p.contains(&v.papel)).map(|(_, t)| *t)
}

/// Quita repetidos por nodo (un control puede salir en dos sitios del árbol).
pub fn sin_repetir(v: Vec<Visto>) -> Vec<Visto> {
    let mut vistos = HashMap::new();
    v.into_iter().filter(|x| vistos.insert((x.nodo.programa.clone(), x.nodo.ruta.to_string()), ()).is_none()).collect()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_sitio_en_la_pantalla() {
        let en_pantalla = Ajuste::entre(Some((110, 90, 910, 690)), Some((100, 80, 920, 700)));
        assert_eq!(en_pantalla.aplicar((200, 100, 240, 120)), (200, 100, 240, 120));
        let en_ventana = Ajuste::entre(Some((0, 0, 800, 600)), Some((100, 80, 900, 680)));
        assert_eq!(en_ventana.aplicar((10, 10, 30, 20)), (110, 90, 130, 100));
        let al_doble = Ajuste::entre(Some((50, 40, 450, 340)), Some((100, 80, 900, 680)));
        assert_eq!(al_doble.aplicar((60, 50, 70, 60)), (120, 100, 140, 120));
        // Firefox (su marco empieza tras la sombra), GTK (con ella) y un programa de X11 (ya en la pantalla).
        for (marco, sitio, en) in [((26, 23, 1306, 833), (118, 51, 1398, 861), (160, 215)), ((0, 0, 692, 569), (92, 125, 784, 694), (160, 312)), ((5, 5, 9, 9), (5, 5, 9, 9), (68, 187))] {
            let (x, y, ..) = Ajuste::en_wayland(Some(marco), Some(sitio)).aplicar((68, 187, 70, 190));
            assert_eq!((x, y), en);
        }
        assert_eq!(Ajuste::entre(None, None).aplicar((1, 2, 3, 4)), (1, 2, 3, 4));
    }

    #[test]
    fn todos_los_tipos_valen_para_la_ia() {
        let v = |papel, estados| Visto { nodo: Nodo { programa: String::new(), ruta: OwnedObjectPath::try_from("/a").unwrap() }, papel, estados };
        for p in 0..140 {
            if let Some(t) = tipo(&v(p, 0)) {
                assert!(crate::dominio::tipo_util(t), "{p}: {t}");
            }
        }
        assert_eq!((tipo(&v(43, 0)), tipo(&v(61, 1 << estado::EDITABLE)), tipo(&v(61, 0)), tipo(&v(39, 0))), (Some("Button"), Some("Edit"), Some("Text"), None));
    }
}
