//! GNOME en Wayland. Ahí un programa no puede ver las ventanas de otros, ni usar el ratón o el teclado, ni tomar un atajo:
//! solo puede el propio escritorio. Lo hace una extensión de flexDive (`gnome/flexdive@flexdive`), que se instala
//! sola y contesta por D-Bus a los programas de esta carpeta y a nadie más.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use zbus::blocking::connection::Builder;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{DynamicType, Type};

use crate::x11::{Bordes, es_wayland};

const NOMBRE: &str = "org.flexdive.Escritorio";
const RUTA: &str = "/org/flexdive/Escritorio";
/// La misma que en extension.js: al cambiar la extensión, sube en los dos.
const VERSION: u32 = 1;
const CUAL: &str = "flexdive@flexdive";
const PLAZO: Duration = Duration::from_millis(3_000);

const ARCHIVOS: [(&str, &str); 2] = [
    ("metadata.json", include_str!("../gnome/flexdive@flexdive/metadata.json")),
    ("extension.js", include_str!("../gnome/flexdive@flexdive/extension.js")),
];

pub struct Gnome(Connection);

/// Una ventana de cualquier programa.
#[derive(Clone, Debug)]
pub struct Ventana {
    pub id: isize,
    pub titulo: String,
    pub clase: String,
    /// Su archivo `.desktop`.
    pub programa: String,
    pub proceso: u32,
    /// Lo que se ve de ella.
    pub marco: Bordes,
    /// Con su sombra: desde aquí cuentan sus controles.
    pub interior: Bordes,
    estados: u32,
}

impl Ventana {
    pub fn activa(&self) -> bool {
        self.estados & 1 != 0
    }
    pub fn minimizada(&self) -> bool {
        self.estados & 2 != 0
    }
    /// La que una persona reconocería: con título, sin dueño y en la barra.
    pub fn de_usuario(&self) -> bool {
        self.estados & 4 != 0
    }
    pub fn pantalla_completa(&self) -> bool {
        self.estados & 8 != 0
    }
    pub fn colgada(&self) -> bool {
        self.estados & 16 != 0
    }
}

type Cruda = (u64, String, String, String, u32, Bordes, Bordes, u32);

/// El escritorio, si es GNOME en Wayland y la extensión ya contesta.
pub fn gnome() -> Option<&'static Gnome> {
    static G: OnceLock<Gnome> = OnceLock::new();
    static ULTIMO: Mutex<Option<Instant>> = Mutex::new(None);
    if let Some(g) = G.get() {
        return Some(g);
    }
    if !es_wayland() {
        return None;
    }
    // Sin ella, se vuelve a preguntar de vez en cuando: preguntar cada vez frenaría cada acción.
    let mut ultimo = ULTIMO.lock().ok()?;
    if ultimo.is_some_and(|t| t.elapsed() < Duration::from_secs(3)) {
        return G.get();
    }
    *ultimo = Some(Instant::now());
    let g = Gnome::nueva().ok()?;
    g.version().ok()?;
    Some(G.get_or_init(|| g))
}

impl Gnome {
    fn nueva() -> Result<Gnome> {
        Ok(Gnome(Builder::session()?.method_timeout(PLAZO).build()?))
    }

    fn pedir<R>(&self, metodo: &str, con: &(impl serde::Serialize + DynamicType)) -> Result<R>
    where
        R: serde::de::DeserializeOwned + Type,
    {
        let r = self.0.call_method(Some(NOMBRE), RUTA, Some(NOMBRE), metodo, con).with_context(|| format!("GNOME no hizo «{metodo}»"))?;
        Ok(r.body().deserialize()?)
    }

    fn version(&self) -> Result<u32> {
        self.pedir("Version", &())
    }

    /// Todas, de delante a atrás.
    pub fn ventanas(&self) -> Vec<Ventana> {
        let v: Vec<Cruda> = self.pedir("Ventanas", &()).unwrap_or_default();
        v.into_iter()
            .map(|(id, titulo, clase, programa, proceso, marco, interior, estados)| Ventana { id: id as isize, titulo, clase, programa, proceso, marco, interior, estados })
            .collect()
    }

    pub fn ventana(&self, id: isize) -> Option<Ventana> {
        self.ventanas().into_iter().find(|v| v.id == id)
    }

    pub fn activa(&self) -> Option<Ventana> {
        self.ventanas().into_iter().find(Ventana::activa)
    }

    pub fn traer(&self, id: isize) -> Result<bool> {
        self.pedir("Traer", &(id as u64))
    }

    pub fn cerrar(&self, id: isize) -> Result<bool> {
        self.pedir("Cerrar", &(id as u64))
    }

    pub fn puntero(&self) -> Option<(i32, i32)> {
        self.pedir::<((i32, i32),)>("Puntero", &()).ok().map(|(p,)| p)
    }

    pub fn mover(&self, x: i32, y: i32) -> Result<()> {
        self.pedir("Mover", &(x, y))
    }

    /// 1 izquierdo, 2 medio, 3 derecho.
    pub fn boton(&self, cual: u32, abajo: bool) -> Result<()> {
        self.pedir("Boton", &(cual, abajo))
    }

    pub fn rueda(&self, dx: i32, dy: i32) -> Result<()> {
        self.pedir("Rueda", &(dx, dy))
    }

    /// `simbolo`: el de X11.
    pub fn tecla(&self, simbolo: u32, abajo: bool) -> Result<()> {
        self.pedir("Tecla", &(simbolo, abajo))
    }

    /// De golpe y en cualquier idioma. Sin saltos de línea.
    pub fn escribir(&self, texto: &str) -> Result<()> {
        self.pedir("Escribir", &texto)
    }

    /// La pantalla principal: su sitio (x, y, ancho, alto) y su imagen en PNG.
    pub fn pantalla(&self) -> Result<((i32, i32, i32, i32), Vec<u8>)> {
        self.pedir("Pantalla", &())
    }

    pub fn marco(&self) -> Result<(i32, i32, i32, i32)> {
        self.pedir::<((i32, i32, i32, i32),)>("Marco", &()).map(|(m,)| m)
    }

    /// Toma un atajo («<Control><Alt>space»); vacío, lo suelta. `false`: ya lo usa otro.
    pub fn atajo(&self, cual: &str) -> Result<bool> {
        self.pedir("Atajo", &cual)
    }

    /// Avisa (`EnZona`) cuando el ratón de la persona entra o sale de ahí. Vacía: deja de mirar.
    pub fn zona(&self, (x0, y0, x1, y1): Bordes) -> Result<()> {
        self.pedir("Zona", &((x0, y0, x1, y1),))
    }

    /// Llama a `f` con cada señal de ese nombre, hasta que devuelva `false`. Se queda esperando: va en su hilo.
    pub fn escuchar(&self, senal: &'static str, mut f: impl FnMut(bool) -> bool) -> Result<()> {
        let p = Proxy::new(&self.0, NOMBRE, RUTA, NOMBRE)?;
        for m in p.receive_signal(senal)? {
            if !f(m.body().deserialize::<bool>().unwrap_or(true)) {
                break;
            }
        }
        Ok(())
    }
}

/// Cómo quedó la extensión.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Estado {
    Lista,
    /// GNOME en Wayland solo carga las nuevas al entrar en la sesión.
    FaltaVolverAEntrar,
}

/// La deja puesta y al día para los programas de esta carpeta. `None`: este escritorio no es GNOME en Wayland.
pub fn instalar() -> Result<Option<Estado>> {
    let es_gnome = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.split(':').any(|p| p.eq_ignore_ascii_case("gnome")));
    if !es_wayland() || !es_gnome {
        return Ok(None);
    }
    let aqui = std::env::current_exe()?.canonicalize()?;
    let datos = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|d| d.is_absolute());
    let datos = datos.or_else(|| std::env::home_dir().map(|c| c.join(".local/share"))).ok_or_else(|| anyhow!("no encuentro tu carpeta personal"))?;
    copiar(&datos.join("gnome-shell/extensions").join(CUAL), aqui.parent().ok_or_else(|| anyhow!("sin carpeta"))?)?;
    encender()?;
    let al_dia = Gnome::nueva().and_then(|g| g.version()).is_ok_and(|v| v == VERSION);
    Ok(Some(if al_dia { Estado::Lista } else { Estado::FaltaVolverAEntrar }))
}

fn copiar(destino: &Path, permitida: &Path) -> Result<()> {
    std::fs::create_dir_all(destino)?;
    let permitidos = format!("{}\n", permitida.display());
    for (nombre, contenido) in ARCHIVOS.into_iter().chain([("permitidos", permitidos.as_str())]) {
        let a = destino.join(nombre);
        if std::fs::read_to_string(&a).is_ok_and(|ya| ya == contenido) {
            continue;
        }
        // De una vez: GNOME no puede encontrarse un archivo a medias.
        let nuevo = destino.join(format!("{nombre}.nuevo"));
        std::fs::write(&nuevo, contenido)?;
        std::fs::rename(&nuevo, &a)?;
    }
    Ok(())
}

fn encender() -> Result<()> {
    const LISTA: [&str; 2] = ["org.gnome.shell", "enabled-extensions"];
    let hay = Command::new("gsettings").arg("get").args(LISTA).output().context("no está «gsettings»")?;
    if !hay.status.success() {
        bail!("GNOME no dejó ver sus extensiones");
    }
    if let Some(nueva) = con_la_nuestra(&String::from_utf8_lossy(&hay.stdout))
        && !Command::new("gsettings").arg("set").args(LISTA).arg(nueva).status()?.success()
    {
        bail!("GNOME no dejó encender la extensión");
    }
    Ok(())
}

/// La lista de extensiones encendidas con la nuestra; `None` si ya estaba.
fn con_la_nuestra(lista: &str) -> Option<String> {
    let lista = lista.trim().trim_start_matches("@as").trim();
    let dentro = lista.strip_prefix('[')?.strip_suffix(']')?.trim();
    let nuestra = format!("'{CUAL}'");
    if dentro.split(',').any(|e| e.trim() == nuestra) {
        return None;
    }
    Some(if dentro.is_empty() { format!("[{nuestra}]") } else { format!("[{dentro}, {nuestra}]") })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn se_enciende_sin_apagar_las_demas() {
        assert_eq!(con_la_nuestra("@as []\n").unwrap(), "['flexdive@flexdive']");
        assert_eq!(con_la_nuestra("['a@b', 'c@d']\n").unwrap(), "['a@b', 'c@d', 'flexdive@flexdive']");
        assert_eq!(con_la_nuestra("['flexdive@flexdive', 'c@d']"), None);
        // Lo que no se entiende no se toca.
        assert_eq!(con_la_nuestra("algo raro"), None);
    }

    #[test]
    fn la_extension_y_este_lado_dicen_lo_mismo() {
        let js = ARCHIVOS[1].1;
        assert!(js.contains(&format!("const VERSION = {VERSION};")) && js.contains(NOMBRE) && js.contains(RUTA));
        assert!(ARCHIVOS[0].1.contains(CUAL));
    }

    #[test]
    fn copia_y_deja_igual_lo_que_ya_esta() {
        let d = std::env::temp_dir().join(format!("flexdive-gnome-{}", std::process::id()));
        copiar(&d, Path::new("/opt/flexdive")).unwrap();
        let cuando = || std::fs::metadata(d.join("extension.js")).unwrap().modified().unwrap();
        let antes = cuando();
        copiar(&d, Path::new("/otra")).unwrap();
        assert_eq!((cuando(), std::fs::read_to_string(d.join("permitidos")).unwrap().as_str()), (antes, "/otra\n"));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
