//! Lo que suena, por el servicio del sistema que alimenta el widget «Ahora suena» (MediaRemote). Desde macOS 15.4 solo deja
//! leerlo a los programas de Apple: se lee con `osascript`, que lo es. Mandar (pausa, siguiente…) lo puede hacer cualquiera.
//! Hay una sola fuente: la última que sonó.

use std::ffi::{c_char, c_int, c_void};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use anyhow::{Context, Result, anyhow};
use serde_json::Value;

use crate::medios::{AccionMedio, Medio, nombre_app, segundo_destino};

const LEER: &str = r"function run() {
  $.NSBundle.bundleWithPath('/System/Library/PrivateFrameworks/MediaRemote.framework/').load;
  const R = $.NSClassFromString('MRNowPlayingRequest');
  const t = (x) => { try { const v = ObjC.unwrap(x); return v === undefined ? null : v; } catch (e) { return null; } };
  const quien = R.localNowPlayingPlayerPath, cosa = R.localNowPlayingItem;
  if (!quien.js && !t(quien.client.displayName)) return '{}';
  // Sin nada puesto no hay de qué preguntar.
  const d = cosa ? cosa.nowPlayingInfo : undefined;
  if (!d || !d.valueForKey) return '{}';
  const v = (n) => t(d.valueForKey('kMRMediaRemoteNowPlayingInfo' + n));
  return JSON.stringify({ app: t(quien.client.displayName), id: t(quien.client.bundleIdentifier), titulo: v('Title'),
    artista: v('Artist'), ritmo: v('PlaybackRate'), dura: v('Duration'), va: t(cosa.metadata.calculatedPlaybackPosition) });
}";

struct Fuente {
    medio: Medio,
    dura: f64,
    va: Option<f64>,
}

fn leida(j: &Value) -> Option<Fuente> {
    let t = |c: &str| j[c].as_str().unwrap_or_default().trim().to_string();
    let app = Some(t("app")).filter(|a| !a.is_empty()).unwrap_or_else(|| t("id"));
    let sonando = j["ritmo"].as_f64().is_some_and(|r| r > 0.0);
    let medio = Medio { app: nombre_app(&app), titulo: t("titulo"), artista: t("artista"), sonando };
    (!app.is_empty() && (sonando || !medio.titulo.is_empty())).then(|| Fuente { medio, dura: j["dura"].as_f64().unwrap_or(0.0), va: j["va"].as_f64() })
}

fn fuente() -> Result<Option<Fuente>> {
    let s = Command::new("/usr/bin/osascript").args(["-l", "JavaScript", "-e", LEER]).stdin(Stdio::null()).output().context("no pude preguntar qué suena")?;
    if !s.status.success() {
        return Err(anyhow!("no pude saber qué suena: {}", String::from_utf8_lossy(&s.stderr).trim()));
    }
    Ok(leida(&serde_json::from_slice(&s.stdout).unwrap_or_default()))
}

pub fn listar() -> Result<Vec<Medio>> {
    Ok(fuente()?.into_iter().map(|f| f.medio).collect())
}

type Mandar = unsafe extern "C" fn(u32, *const c_void) -> u8;
type IrA = unsafe extern "C" fn(f64);

unsafe extern "C" {
    fn dlopen(ruta: *const c_char, modo: c_int) -> *mut c_void;
    fn dlsym(biblioteca: *mut c_void, nombre: *const c_char) -> *mut c_void;
}

/// Las dos órdenes de MediaRemote; `None` si este macOS ya no las trae.
fn ordenes() -> Option<(Mandar, IrA)> {
    static ORDENES: OnceLock<Option<(Mandar, IrA)>> = OnceLock::new();
    *ORDENES.get_or_init(|| {
        const AHORA: c_int = 2;
        // SAFETY: los nombres terminan en cero; si la biblioteca o la función no están, devuelve nulo. Las firmas son las que
        // usa el propio sistema: orden y opciones, y el segundo al que ir.
        unsafe {
            let b = dlopen(c"/System/Library/PrivateFrameworks/MediaRemote.framework/MediaRemote".as_ptr(), AHORA);
            if b.is_null() {
                return None;
            }
            let (m, i) = (dlsym(b, c"MRMediaRemoteSendCommand".as_ptr()), dlsym(b, c"MRMediaRemoteSetElapsedTime".as_ptr()));
            if m.is_null() || i.is_null() {
                return None;
            }
            Some((std::mem::transmute::<*mut c_void, Mandar>(m), std::mem::transmute::<*mut c_void, IrA>(i)))
        }
    })
}

fn se_aplica(m: &Medio, accion: AccionMedio, filtro: Option<&str>) -> bool {
    let f = filtro.map(str::to_lowercase).filter(|f| !f.trim().is_empty());
    let coincide = f.is_none_or(|f| m.app.to_lowercase().contains(&f) || m.titulo.to_lowercase().contains(&f));
    coincide && (accion != AccionMedio::Pausar || m.sonando)
}

pub fn controlar(accion: AccionMedio, filtro: Option<&str>) -> Result<usize> {
    let Some(f) = fuente()?.filter(|f| se_aplica(&f.medio, accion, filtro)) else { return Ok(0) };
    let (mandar, _) = ordenes().ok_or_else(|| anyhow!("este macOS no deja controlar lo que suena («{}»)", f.medio.app))?;
    let cual = match accion {
        AccionMedio::Reproducir => 0,
        AccionMedio::Pausar => 1,
        AccionMedio::Siguiente => 4,
        AccionMedio::Anterior => 5,
    };
    // SAFETY: sin opciones vale un puntero nulo.
    Ok(usize::from(unsafe { mandar(cual, std::ptr::null()) } != 0))
}

pub fn saltar(segundos: i32) -> Result<bool> {
    let Some(f) = fuente()? else { return Ok(false) };
    let (Some(va), Some((_, ir_a))) = (f.va, ordenes()) else { return Ok(false) };
    // SAFETY: recibe un número.
    unsafe { ir_a(segundo_destino(va, segundos, f.dura)) };
    Ok(true)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lo_que_cuenta_el_sistema() {
        let f = leida(&serde_json::json!({"app": "Spotify", "titulo": "Una", "artista": "Alguien", "ritmo": 1, "dura": 200.5, "va": 10})).unwrap();
        assert_eq!((f.medio.app.as_str(), f.medio.sonando, f.dura, f.va), ("Spotify", true, 200.5, Some(10.0)));
        assert!(leida(&serde_json::json!({})).is_none());
        assert!(leida(&serde_json::json!({"app": "Music", "titulo": null, "ritmo": 0})).is_none());
        assert!(se_aplica(&f.medio, AccionMedio::Pausar, Some("spot")) && !se_aplica(&f.medio, AccionMedio::Pausar, Some("vlc")));
        let parada = Medio { sonando: false, ..f.medio };
        assert!(!se_aplica(&parada, AccionMedio::Pausar, None) && se_aplica(&parada, AccionMedio::Reproducir, None));
    }

    /// En un Mac sin nada puesto no hay fuentes, pero preguntar y las órdenes tienen que existir.
    #[test]
    fn el_sistema_contesta() {
        let t = std::time::Instant::now();
        println!("suena: {:?} ({} ms)", listar().unwrap(), t.elapsed().as_millis());
        assert!(ordenes().is_some());
    }
}
