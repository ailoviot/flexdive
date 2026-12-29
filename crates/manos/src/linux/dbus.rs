//! Las conexiones D-Bus que se comparten. Cada llamada tiene un plazo: un programa colgado no nos cuelga.

use std::sync::Mutex;
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use zbus::Connection;
use zbus::zvariant::OwnedValue;

const PLAZO: Duration = Duration::from_millis(1_500);

static SESION: Mutex<Option<Connection>> = Mutex::new(None);
static ACCESIBLE: Mutex<Option<Connection>> = Mutex::new(None);

/// La guardada si sigue viva; si no, una nueva.
fn viva(donde: &Mutex<Option<Connection>>, abrir: impl FnOnce() -> Result<Connection>) -> Result<Connection> {
    let mut c = donde.lock().map_err(|_| anyhow!("la conexión con el escritorio se perdió"))?;
    let responde = |c: &Connection| zbus::block_on(c.call_method(Some("org.freedesktop.DBus"), "/", Some("org.freedesktop.DBus"), "GetId", &())).is_ok();
    if !c.as_ref().is_some_and(responde) {
        *c = Some(abrir()?);
    }
    c.clone().ok_or_else(|| anyhow!("sin conexión con el escritorio"))
}

/// El canal de la sesión de la persona.
pub fn sesion() -> Result<Connection> {
    viva(&SESION, || {
        let abrir = async { zbus::connection::Builder::session()?.method_timeout(PLAZO).build().await };
        zbus::block_on(abrir).context("no hay un canal D-Bus de sesión")
    })
}

/// El canal donde los programas publican sus controles.
pub fn accesible() -> Result<Connection> {
    let sesion = sesion()?;
    viva(&ACCESIBLE, || {
        zbus::block_on(async {
            const EN: (&str, &str) = ("org.a11y.Bus", "/org/a11y/bus");
            // Muchos programas solo publican sus controles si alguien dice que los va a leer. No se toca el lector de pantalla.
            let dicho = sesion.call_method(Some(EN.0), EN.1, Some("org.freedesktop.DBus.Properties"), "Get", &("org.a11y.Status", "IsEnabled")).await;
            let ya = dicho.ok().and_then(|r| r.body().deserialize::<OwnedValue>().ok()).and_then(|v| bool::try_from(v).ok());
            if ya != Some(true) {
                let si = zbus::zvariant::Value::from(true);
                let _ = sesion.call_method(Some(EN.0), EN.1, Some("org.freedesktop.DBus.Properties"), "Set", &("org.a11y.Status", "IsEnabled", si)).await;
            }
            let r = sesion.call_method(Some(EN.0), EN.1, Some("org.a11y.Bus"), "GetAddress", &()).await?;
            let direccion: String = r.body().deserialize()?;
            zbus::connection::Builder::address(direccion.as_str())?.method_timeout(PLAZO).build().await
        })
        .context("el sistema no deja leer los controles (falta AT-SPI)")
    })
}
