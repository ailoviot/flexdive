//! Lo que suena, por MPRIS: lo publican los navegadores, Spotify, VLC y casi todos los reproductores de Linux.

use std::collections::HashMap;

use anyhow::{Result, anyhow};
use zbus::Connection;
use zbus::zvariant::{DynamicType, OwnedValue};

use super::dbus;
use crate::medios::{AccionMedio, Medio, nombre_app, segundo_destino};

const DELANTE: &str = "org.mpris.MediaPlayer2.";
const RUTA: &str = "/org/mpris/MediaPlayer2";
const REPRODUCTOR: &str = "org.mpris.MediaPlayer2.Player";
/// MPRIS cuenta en millonésimas de segundo.
const POR_SEGUNDO: f64 = 1_000_000.0;

struct Fuente {
    canal: String,
    medio: Medio,
    dura: f64,
}

async fn propiedad(c: &Connection, canal: &str, interfaz: &str, cual: &str) -> Option<OwnedValue> {
    let r = c.call_method(Some(canal), RUTA, Some("org.freedesktop.DBus.Properties"), "Get", &(interfaz, cual)).await.ok()?;
    r.body().deserialize().ok()
}

async fn mandar(c: &Connection, canal: &str, que: &str, con: &(impl serde::Serialize + DynamicType)) -> bool {
    c.call_method(Some(canal), RUTA, Some(REPRODUCTOR), que, con).await.is_ok()
}

fn texto(v: &OwnedValue) -> Option<String> {
    if let Ok(s) = <&str>::try_from(v) {
        return Some(s.into());
    }
    // Los artistas van en una lista.
    let lista = <Vec<String>>::try_from(v.try_clone().ok()?).ok()?;
    Some(lista.join(", "))
}

fn numero(v: &OwnedValue) -> Option<f64> {
    i64::try_from(v).map(|n| n as f64).or_else(|_| u64::try_from(v).map(|n| n as f64)).or_else(|_| f64::try_from(v)).ok()
}

async fn fuentes(c: &Connection) -> Result<Vec<Fuente>> {
    let r = c.call_method(Some("org.freedesktop.DBus"), "/", Some("org.freedesktop.DBus"), "ListNames", &()).await?;
    let nombres: Vec<String> = r.body().deserialize()?;
    let mut v = Vec::new();
    for canal in nombres.into_iter().filter(|n| n.starts_with(DELANTE) && !n.to_lowercase().contains("flexdive")) {
        let Some(estado) = propiedad(c, &canal, REPRODUCTOR, "PlaybackStatus").await.and_then(|v| texto(&v)) else { continue };
        let datos = propiedad(c, &canal, REPRODUCTOR, "Metadata").await.and_then(|v| HashMap::<String, OwnedValue>::try_from(v).ok()).unwrap_or_default();
        let dato = |n: &str| datos.get(n).and_then(texto).unwrap_or_default();
        let nombre = propiedad(c, &canal, "org.mpris.MediaPlayer2", "Identity").await.and_then(|v| texto(&v));
        // «firefox.instance_1_23»: lo de después del punto es de ese arranque.
        let corto = canal[DELANTE.len()..].split('.').next().unwrap_or_default();
        let app = nombre_app(corto);
        let app = if app == corto { nombre.unwrap_or(app) } else { app };
        let medio = Medio { app, titulo: dato("xesam:title"), artista: dato("xesam:artist"), sonando: estado == "Playing" };
        let dura = datos.get("mpris:length").and_then(numero).unwrap_or(0.0) / POR_SEGUNDO;
        v.push(Fuente { canal, medio, dura });
    }
    // Lo que suena, primero; una fuente parada y sin nada puesto no cuenta.
    v.retain(|f| f.medio.sonando || !f.medio.titulo.is_empty());
    v.sort_by_key(|f| !f.medio.sonando);
    Ok(v)
}

pub fn listar() -> Result<Vec<Medio>> {
    let c = dbus::sesion()?;
    Ok(zbus::block_on(fuentes(&c))?.into_iter().map(|f| f.medio).collect())
}

/// A cuáles se aplica: pausar, a todo lo que suena; siguiente y anterior, a lo que suena o a la primera; reproducir, a una.
fn objetivo(fuentes: Vec<Fuente>, accion: AccionMedio, filtro: Option<&str>) -> Vec<Fuente> {
    let f = filtro.map(str::to_lowercase).filter(|f| !f.trim().is_empty());
    let coincide = |m: &Medio| f.as_ref().is_none_or(|f| m.app.to_lowercase().contains(f) || m.titulo.to_lowercase().contains(f));
    let mut v: Vec<Fuente> = fuentes.into_iter().filter(|x| coincide(&x.medio)).collect();
    match accion {
        AccionMedio::Pausar => v.retain(|x| x.medio.sonando),
        AccionMedio::Reproducir => {
            v.sort_by_key(|x| x.medio.sonando);
            v.truncate(1);
        }
        AccionMedio::Siguiente | AccionMedio::Anterior if v.iter().any(|x| x.medio.sonando) => v.retain(|x| x.medio.sonando),
        _ => v.truncate(1),
    }
    v
}

pub fn controlar(accion: AccionMedio, filtro: Option<&str>) -> Result<usize> {
    let c = dbus::sesion()?;
    zbus::block_on(async {
        let que = match accion {
            AccionMedio::Pausar => "Pause",
            AccionMedio::Reproducir => "Play",
            AccionMedio::Siguiente => "Next",
            AccionMedio::Anterior => "Previous",
        };
        let mut hechas = 0;
        for f in objetivo(fuentes(&c).await?, accion, filtro) {
            hechas += usize::from(mandar(&c, &f.canal, que, &()).await);
        }
        Ok(hechas)
    })
}

pub fn saltar(segundos: i32) -> Result<bool> {
    let c = dbus::sesion()?;
    zbus::block_on(async {
        let Some(f) = fuentes(&c).await?.into_iter().next() else { return Ok(false) };
        let puede = propiedad(&c, &f.canal, REPRODUCTOR, "CanSeek").await.and_then(|v| bool::try_from(v).ok());
        if puede != Some(true) {
            return Ok(false);
        }
        let ahora = propiedad(&c, &f.canal, REPRODUCTOR, "Position").await.and_then(|v| numero(&v)).ok_or_else(|| anyhow!("no dice por dónde va"))? / POR_SEGUNDO;
        // Se pide cuánto moverse: pasarse del final saltaría a la siguiente canción.
        let salto = segundo_destino(ahora, segundos, f.dura) - ahora;
        Ok(mandar(&c, &f.canal, "Seek", &((salto * POR_SEGUNDO) as i64)).await)
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn f(app: &str, sonando: bool) -> Fuente {
        Fuente { canal: app.into(), medio: Medio { app: app.into(), titulo: "x".into(), artista: String::new(), sonando }, dura: 0.0 }
    }

    #[test]
    fn a_quien_se_le_manda() {
        let van = |a, filtro| {
            let v = objetivo(vec![f("Spotify", true), f("VLC", true), f("Firefox", false)], a, filtro);
            v.into_iter().map(|x| x.canal).collect::<Vec<_>>()
        };
        assert_eq!(van(AccionMedio::Pausar, None), ["Spotify", "VLC"]);
        assert_eq!(van(AccionMedio::Reproducir, None), ["Firefox"]);
        assert_eq!(van(AccionMedio::Siguiente, Some("vlc")), ["VLC"]);
        assert_eq!(van(AccionMedio::Pausar, Some("firefox")), Vec::<String>::new());
    }
}
