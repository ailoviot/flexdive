//! El llavero de claves del escritorio (Secret Service): GNOME, KDE y los demás lo dan por D-Bus, cifrado con la clave de
//! entrada de la persona. Si está cerrado, el propio escritorio pide abrirlo: mientras, aquí no se espera a nadie.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::de::DeserializeOwned;
use zbus::blocking::connection::Builder;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{DynamicType, ObjectPath, OwnedObjectPath, OwnedValue, Type, Value};

const NOMBRE: &str = "org.freedesktop.secrets";
const RAIZ: &str = "/org/freedesktop/secrets";
const SERVICIO: &str = "org.freedesktop.Secret.Service";
const COLECCION: &str = "org.freedesktop.Secret.Collection";
const PIEZA: &str = "org.freedesktop.Secret.Item";
const AVISO: &str = "org.freedesktop.Secret.Prompt";
const PLAZO: Duration = Duration::from_secs(3);

/// Ya se le pidió a la persona que lo abra: una vez basta.
static PEDIDO: AtomicBool = AtomicBool::new(false);

/// Sesión, parámetros, valor y tipo.
type Secreto = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);

pub enum Leida {
    Valor(String),
    NoEsta,
    /// El llavero está cerrado. Al abrirlo se llama a lo que se pasó a `leer`.
    Cerrado,
}

pub struct Llavero(Connection);

fn ninguno(p: &OwnedObjectPath) -> bool {
    p.as_str() == "/"
}

fn etiquetas(nombre: &str) -> HashMap<&str, &str> {
    HashMap::from([("application", "flexdive"), ("name", nombre)])
}

impl Llavero {
    /// `None`: este escritorio no tiene llavero.
    pub fn abrir() -> Option<Self> {
        let l = Self(Builder::session().ok()?.method_timeout(PLAZO).build().ok()?);
        l.pedir::<OwnedObjectPath>(RAIZ, SERVICIO, "ReadAlias", &("default",)).ok()?;
        Some(l)
    }

    fn pedir<R: DeserializeOwned + Type>(&self, ruta: &str, cara: &str, metodo: &str, con: &(impl serde::Serialize + DynamicType)) -> Result<R> {
        let r = self.0.call_method(Some(NOMBRE), ruta, Some(cara), metodo, con).with_context(|| format!("el llavero no hizo «{metodo}»"))?;
        Ok(r.body().deserialize()?)
    }

    /// Las guardadas con ese nombre: (abiertas, cerradas).
    fn buscar(&self, nombre: &str) -> Result<(Vec<OwnedObjectPath>, Vec<OwnedObjectPath>)> {
        self.pedir(RAIZ, SERVICIO, "SearchItems", &(etiquetas(nombre),))
    }

    /// El valor viaja por el D-Bus de la persona, que solo ven sus propios programas.
    fn sesion(&self) -> Result<OwnedObjectPath> {
        let (_, sesion): (OwnedValue, OwnedObjectPath) = self.pedir(RAIZ, SERVICIO, "OpenSession", &("plain", Value::from("")))?;
        Ok(sesion)
    }

    pub fn leer(&self, nombre: &str, al_abrirse: impl FnOnce() + Send + 'static) -> Result<Leida> {
        let (abiertas, cerradas) = self.buscar(nombre)?;
        if let Some(pieza) = abiertas.first() {
            let (secreto,): (Secreto,) = self.pedir(pieza.as_str(), PIEZA, "GetSecret", &(self.sesion()?,))?;
            return Ok(Leida::Valor(String::from_utf8(secreto.2).context("la clave guardada no es texto")?));
        }
        if cerradas.is_empty() {
            return Ok(Leida::NoEsta);
        }
        self.pedir_que_lo_abra(cerradas, al_abrirse);
        Ok(Leida::Cerrado)
    }

    /// En su hilo: la ventana del escritorio puede tardar lo que tarde la persona.
    fn pedir_que_lo_abra(&self, que: Vec<OwnedObjectPath>, al_abrirse: impl FnOnce() + Send + 'static) {
        if PEDIDO.swap(true, Ordering::SeqCst) {
            return;
        }
        let l = Self(self.0.clone());
        thread::spawn(move || {
            if l.abrir_con_la_persona(&que).unwrap_or(false) {
                al_abrirse();
            }
        });
    }

    fn abrir_con_la_persona(&self, que: &[OwnedObjectPath]) -> Result<bool> {
        let (abiertos, aviso): (Vec<OwnedObjectPath>, OwnedObjectPath) = self.pedir(RAIZ, SERVICIO, "Unlock", &(que,))?;
        Ok(!abiertos.is_empty() || self.preguntar(&aviso)?.is_some())
    }

    /// Muestra la ventana del escritorio y espera la respuesta. `None`: no quiso (o no había nada que preguntar).
    fn preguntar(&self, aviso: &OwnedObjectPath) -> Result<Option<OwnedValue>> {
        if ninguno(aviso) {
            return Ok(None);
        }
        let p = Proxy::new(&self.0, NOMBRE, aviso.as_str(), AVISO)?;
        let mut respuestas = p.receive_signal("Completed")?;
        p.call_method("Prompt", &("",))?;
        let m = respuestas.next().context("el llavero se cerró")?;
        let (descartado, valor): (bool, OwnedValue) = m.body().deserialize()?;
        Ok((!descartado).then_some(valor))
    }

    /// La colección de siempre; si la persona no tiene, se crea (y el escritorio le pide una clave para ella).
    fn coleccion(&self) -> Result<OwnedObjectPath> {
        let c: OwnedObjectPath = self.pedir(RAIZ, SERVICIO, "ReadAlias", &("default",))?;
        if !ninguno(&c) {
            return Ok(c);
        }
        let como = HashMap::from([("org.freedesktop.Secret.Collection.Label", Value::from("Login"))]);
        let (c, aviso): (OwnedObjectPath, OwnedObjectPath) = self.pedir(RAIZ, SERVICIO, "CreateCollection", &(como, "default"))?;
        if !ninguno(&c) {
            return Ok(c);
        }
        let v = self.preguntar(&aviso)?.context("no quisiste crear el llavero")?;
        Ok(ObjectPath::try_from(&*v)?.into())
    }

    /// ¿Se puede guardar ahora mismo, sin preguntarle nada a la persona?
    pub fn listo_para_guardar(&self) -> bool {
        let abierta = || -> Result<bool> {
            let c: OwnedObjectPath = self.pedir(RAIZ, SERVICIO, "ReadAlias", &("default",))?;
            if ninguno(&c) {
                return Ok(false);
            }
            Ok(!Proxy::new(&self.0, NOMBRE, c.as_str(), COLECCION)?.get_property::<bool>("Locked")?)
        };
        abierta().unwrap_or(false)
    }

    /// Puede esperar a la persona: si no está `listo_para_guardar`, en su propio hilo.
    pub fn guardar(&self, nombre: &str, valor: &str) -> Result<()> {
        let c = self.coleccion()?;
        if Proxy::new(&self.0, NOMBRE, c.as_str(), COLECCION)?.get_property::<bool>("Locked")? && !self.abrir_con_la_persona(&[c.clone()])? {
            bail!("el llavero sigue cerrado");
        }
        let titulo = format!("flexDive ({nombre})");
        let como = HashMap::from([
            ("org.freedesktop.Secret.Item.Label", Value::from(titulo)),
            ("org.freedesktop.Secret.Item.Attributes", Value::from(etiquetas(nombre))),
        ]);
        let secreto = (self.sesion()?, Vec::<u8>::new(), valor.as_bytes(), "text/plain");
        let (pieza, aviso): (OwnedObjectPath, OwnedObjectPath) = self.pedir(c.as_str(), COLECCION, "CreateItem", &(como, secreto, true))?;
        if ninguno(&pieza) && self.preguntar(&aviso)?.is_none() {
            bail!("el llavero no la guardó");
        }
        Ok(())
    }

    pub fn borrar(&self, nombre: &str) -> Result<()> {
        let (abiertas, cerradas) = self.buscar(nombre)?;
        for pieza in abiertas.iter().chain(&cerradas) {
            let aviso: OwnedObjectPath = self.pedir(pieza.as_str(), PIEZA, "Delete", &())?;
            if !ninguno(&aviso) {
                let l = Self(self.0.clone());
                thread::spawn(move || l.preguntar(&aviso).map(drop));
            }
        }
        Ok(())
    }
}
