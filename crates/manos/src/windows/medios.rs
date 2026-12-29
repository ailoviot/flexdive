//! Los controles multimedia de Windows.

use anyhow::Result;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as SesionMedio,
    GlobalSystemMediaTransportControlsSessionManager as Gestor,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as EstadoMedio,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

use crate::medios::{AccionMedio, Medio, nombre_app, segundo_destino};

fn preparar_hilo() {
    // WinRT necesita COM en el hilo; si ya estaba, Windows lo dice y da igual.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

fn gestor() -> Result<Gestor> {
    preparar_hilo();
    Ok(Gestor::RequestAsync()?.join()?)
}

fn sonando(s: &SesionMedio) -> bool {
    s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|e| e == EstadoMedio::Playing)
}

fn describir(s: &SesionMedio) -> Medio {
    let app = s.SourceAppUserModelId().map(|h| nombre_app(&h.to_string_lossy())).unwrap_or_default();
    let props = s.TryGetMediaPropertiesAsync().ok().and_then(|o| o.join().ok());
    let titulo = props.as_ref().and_then(|p| p.Title().ok()).map(|h| h.to_string_lossy()).unwrap_or_default();
    let artista = props.as_ref().and_then(|p| p.Artist().ok()).map(|h| h.to_string_lossy()).unwrap_or_default();
    Medio { app, titulo, artista, sonando: sonando(s) }
}

pub fn listar() -> Result<Vec<Medio>> {
    let g = gestor()?;
    Ok(g.GetSessions()?.into_iter().filter(|s| !es_flexdive(s)).map(|s| describir(&s)).collect())
}

fn es_flexdive(s: &SesionMedio) -> bool {
    s.SourceAppUserModelId().is_ok_and(|h| h.to_string_lossy().to_lowercase().contains("flexdive"))
}

fn coincide(s: &SesionMedio, filtro: Option<&str>) -> bool {
    if es_flexdive(s) {
        return false;
    }
    let Some(f) = filtro.map(str::to_lowercase).filter(|f| !f.trim().is_empty()) else { return true };
    let m = describir(s);
    m.app.to_lowercase().contains(&f) || m.titulo.to_lowercase().contains(&f)
}

pub fn controlar(accion: AccionMedio, filtro: Option<&str>) -> Result<usize> {
    let g = gestor()?;
    let todas: Vec<SesionMedio> = g.GetSessions()?.into_iter().filter(|s| coincide(s, filtro)).collect();
    let objetivo: Vec<SesionMedio> = match accion {
        // Pausar: todo lo que suena.
        AccionMedio::Pausar => todas.into_iter().filter(sonando).collect(),
        // Reproducir: lo que eligió Windows como actual (lo último que se usó), o la primera.
        AccionMedio::Reproducir => {
            let actual = g.GetCurrentSession().ok().filter(|s| coincide(s, filtro) && !es_flexdive(s));
            actual.or_else(|| todas.into_iter().next()).into_iter().collect()
        }
        // Siguiente y anterior: lo que suena; si nada suena, lo actual.
        AccionMedio::Siguiente | AccionMedio::Anterior => {
            let suenan: Vec<SesionMedio> = todas.iter().filter(|s| sonando(s)).cloned().collect();
            if suenan.is_empty() {
                g.GetCurrentSession().ok().filter(|s| !es_flexdive(s)).into_iter().collect()
            } else {
                suenan
            }
        }
    };
    let mut hechas = 0;
    for s in &objetivo {
        let op = match accion {
            AccionMedio::Pausar => s.TryPauseAsync(),
            AccionMedio::Reproducir => s.TryPlayAsync(),
            AccionMedio::Siguiente => s.TrySkipNextAsync(),
            AccionMedio::Anterior => s.TrySkipPreviousAsync(),
        };
        if op.and_then(|o| o.join()).unwrap_or(false) {
            hechas += 1;
        }
    }
    Ok(hechas)
}

pub fn saltar(segundos: i32) -> Result<bool> {
    /// Windows cuenta el tiempo en décimas de microsegundo.
    const POR_SEGUNDO: f64 = 10_000_000.0;
    let g = gestor()?;
    let suena = g.GetSessions()?.into_iter().find(|s| !es_flexdive(s) && sonando(s));
    let Some(s) = suena.or_else(|| g.GetCurrentSession().ok().filter(|s| !es_flexdive(s))) else { return Ok(false) };
    let t = s.GetTimelineProperties()?;
    let en_segundos = |d: windows::Foundation::TimeSpan| d.duration as f64 / POR_SEGUNDO;
    let dura = en_segundos(t.EndTime()?);
    if dura <= 0.0 {
        return Ok(false);
    }
    // La posición es la de la última vez que el programa la contó: se suma lo que ha sonado desde entonces.
    let mut ahora = en_segundos(t.Position()?);
    if sonando(&s) {
        let contada = t.LastUpdatedTime()?.universal_time;
        let reloj = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs_f64();
        // De 1601 (Windows) a 1970.
        let desde = reloj - (contada as f64 / POR_SEGUNDO - 11_644_473_600.0);
        if (0.0..dura).contains(&desde) {
            ahora += desde;
        }
    }
    let destino = segundo_destino(ahora, segundos, dura);
    Ok(s.TryChangePlaybackPositionAsync((destino * POR_SEGUNDO) as i64)?.join()?)
}
