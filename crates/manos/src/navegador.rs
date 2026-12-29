//! Las pestañas del navegador. El sistema solo sabe abrir una dirección en una pestaña nueva y solo enseña el título de la que
//! está delante: así «vuelve a la página principal de YouTube» dejaba dos abiertas y «cierra YouTube» no la encontraba (27-12).
//! Aquí se ven todas (sin leer la página) y se va a la que ya hay, se navega en ella o se cierra.

use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, bail};

use crate::dominio::Tecla;
use crate::sistema;
use crate::so::navegador::{Lector, Navegador, Pestana};

/// Lo que tarda en cambiar la barra de direcciones al pasar a otra pestaña o al escribir en ella.
const CAMBIA: Duration = Duration::from_millis(1_500);
/// Pestañas que se cierran, como mucho, en una orden.
const MAX_CIERRES: usize = 12;

// ───────────────────────────── reglas ─────────────────────────────

/// Sitios cuyo título no lleva el nombre de su dirección.
const TITULOS: &[(&str, &str)] = &[
    ("mail.google.com", "gmail"),
    ("google.com/maps", "google maps"),
    ("drive.google.com", "google drive"),
    ("calendar.google.com", "google calendar"),
    ("docs.google.com", "documentos de google"),
    ("outlook.live.com", "outlook"),
    ("primevideo.com", "prime video"),
];

/// Programas dentro de una página: volver a su portada recargaría lo que se está haciendo. Basta con ponerlos delante.
const SON_PROGRAMAS: &[&str] = &[
    "mail.google.com", "web.whatsapp.com", "calendar.google.com", "docs.google.com", "outlook.live.com", "outlook.office.com", "chatgpt.com",
    "claude.ai", "meet.google.com", "teams.microsoft.com", "web.telegram.org", "open.spotify.com", "canva.com",
];

/// La dirección como la enseña el navegador: sin `https://`, sin `www.` ni la barra del final.
fn corta(url: &str) -> String {
    let u = url.trim();
    let u = u.split_once("://").map_or(u, |(_, r)| r);
    let u = u.strip_prefix("www.").or_else(|| u.strip_prefix("m.")).unwrap_or(u);
    u.trim_end_matches('/').to_string()
}

/// El sitio de una dirección: «youtube.com», «google.com/maps». `None` si no es una web.
fn sitio(url: &str) -> Option<String> {
    let c = corta(url);
    let servidor = c.split(['/', '?', '#']).next()?.to_lowercase();
    if !servidor.contains('.') || servidor.contains(' ') || url.trim().starts_with("file:") {
        return None;
    }
    // Cada idioma de Wikipedia tiene su servidor.
    if servidor.ends_with("wikipedia.org") {
        return Some("wikipedia.org".into());
    }
    let mapas = servidor.starts_with("google.") && c[servidor.len()..].starts_with("/maps");
    Some(if mapas { "google.com/maps".into() } else { servidor })
}

fn es_portada(url: &str) -> bool {
    !corta(url).contains(['/', '?', '#'])
}

/// Cómo se llama el sitio en los títulos: «mail.google.com» → «gmail», «mercadolibre.com.co» → «mercadolibre».
fn nombre_del_sitio(sitio: &str) -> String {
    if let Some((_, n)) = TITULOS.iter().find(|(s, _)| *s == sitio) {
        return (*n).into();
    }
    const DELANTE: &[&str] = &["www", "web", "open", "app", "es", "en", "listado", "music"];
    sitio.split('.').find(|p| !DELANTE.contains(p)).unwrap_or(sitio).into()
}

/// ¿Es una pestaña de ese sitio? El navegador pone su nombre como un trozo entero del título («(204) YouTube», «Una canción -
/// YouTube»): «Cómo usar YouTube - Documentos» no lo es.
fn es_de(titulo: &str, nombre: &str) -> bool {
    let junto = |s: &str| sistema::plano(s).replace(' ', "");
    let n = junto(nombre);
    if n.is_empty() {
        return false;
    }
    let t = titulo.trim();
    // «(204) YouTube»: los avisos sin leer.
    let t = match t.strip_prefix('(').and_then(|r| r.split_once(')')) {
        Some((cuantos, r)) if cuantos.chars().all(|c| c.is_ascii_digit() || c == '+') => r,
        _ => t,
    };
    partes(t).iter().any(|x| junto(x) == n)
}

/// El título sin lo que el navegador le añade al final en su idioma («…: Uso de memoria: 16.8 MB», «… - Uso de memoria - 18.7 MB»):
/// ese número cambia solo, y con él la misma pestaña parecía otra al ir a cerrarla.
fn sin_memoria(titulo: &str) -> &str {
    let es_tamano = |s: &str| {
        let s = s.trim();
        let unidad = s.trim_start_matches(|c: char| c.is_numeric() || matches!(c, '.' | ',' | ' ' | '\u{a0}' | '\u{202f}'));
        unidad.len() < s.len() && matches!(unidad, "B" | "KB" | "kB" | "MB" | "GB" | "Ko" | "Mo" | "Go" | "КБ" | "МБ" | "ГБ")
    };
    for sep in [": ", " - ", "："] {
        if let Some((resto, tamano)) = titulo.rsplit_once(sep) {
            if es_tamano(tamano) {
                return resto.rsplit_once(sep).map_or(titulo, |(t, _)| t);
            }
        }
    }
    titulo
}

fn partes(titulo: &str) -> Vec<&str> {
    let mut v = vec![titulo];
    for s in [" - ", " – ", " — ", " | ", " · ", " / ", ": "] {
        v = v.into_iter().flat_map(|x| x.split(s)).collect();
    }
    v
}

// ───────────────────────────── acciones ─────────────────────────────

fn elegida(n: &Navegador) -> Option<usize> {
    n.pestanas.iter().position(|p| p.elegida)
}

fn leer(lector: &Lector, ventana: isize) -> Result<Navegador> {
    let mut n = lector.leer(ventana)?;
    for p in &mut n.pestanas {
        p.titulo = sin_memoria(&p.titulo).to_string();
    }
    Ok(n)
}

/// Los navegadores abiertos, el de más arriba primero.
fn abiertos(lector: &Lector) -> Vec<Navegador> {
    let mut v: Vec<_> = sistema::ventanas().into_iter().filter(sistema::es_navegador).collect();
    v.sort_by_key(|v| v.minimizada);
    v.iter().filter_map(|v| leer(lector, v.id).ok()).collect()
}

/// Leer los controles de otra ventana necesita un hilo propio.
fn aparte<T: Send + 'static>(f: impl FnOnce(&Lector) -> Result<T> + Send + 'static) -> Result<T> {
    thread::spawn(move || f(&Lector::nuevo()?)).join().unwrap_or_else(|_| Err(anyhow!("no pude leer las pestañas")))
}

fn espera(plazo: Duration, mut listo: impl FnMut() -> bool) -> bool {
    let fin = Instant::now() + plazo;
    loop {
        if listo() {
            return true;
        }
        if Instant::now() >= fin || sistema::frenado() {
            return false;
        }
        thread::sleep(Duration::from_millis(40));
    }
}

fn elegir(p: &Pestana) -> bool {
    p.elegir() && espera(CAMBIA, || p.esta_elegida().unwrap_or(false))
}

/// Pone delante la pestaña de ese sitio, comprobándolo en la barra de direcciones. `None`: no hay ninguna.
fn poner_delante(lector: &Lector, sitio_buscado: &str) -> Result<Option<Navegador>> {
    let mut todos = abiertos(lector);
    let es = |n: &Navegador| sitio(&n.direccion()).as_deref() == Some(sitio_buscado);
    if let Some(i) = todos.iter().position(es) {
        let n = todos.swap_remove(i);
        sistema::enfocar(n.ventana)?;
        return Ok(Some(n));
    }
    let nombre = nombre_del_sitio(sitio_buscado);
    for n in todos {
        let antes = elegida(&n);
        for p in n.pestanas.iter().filter(|p| !p.elegida && es_de(&p.titulo, &nombre)).take(2) {
            if elegir(p) && espera(CAMBIA, || es(&n)) {
                sistema::enfocar(n.ventana)?;
                return Ok(Some(n));
            }
        }
        // No era: queda como estaba.
        if let Some(p) = antes.and_then(|i| n.pestanas.get(i)) {
            elegir(p);
        }
    }
    Ok(None)
}

/// Escribe la dirección en la barra del navegador y entra. `false` si algo no cuadra: no se pulsa Enter a ciegas.
fn navegar(lector: &Lector, n: &Navegador, url: &str) -> Result<bool> {
    if !n.tiene_barra() || !sistema::ventana_activa().is_some_and(|v| v.id == n.ventana) {
        return Ok(false);
    }
    let en_la_barra = || n.en_la_barra(lector);
    let mut listo = false;
    // Un aviso del navegador puede quedarse el teclado la primera vez: Esc lo quita y se repite.
    for vez in 0..2 {
        if vez > 0 {
            sistema::pulsar(&[Tecla::Esc], 1)?;
        }
        listo = n.ir_a_la_barra() && espera(Duration::from_millis(300), en_la_barra);
        if !listo {
            sistema::pulsar(&[Tecla::Ctrl, Tecla::Caracter('l')], 1)?;
            listo = espera(Duration::from_millis(400), en_la_barra);
        }
        if listo {
            break;
        }
    }
    if !listo {
        sistema::anotar("PESTAÑA", "la barra de direcciones no tomó el teclado");
        return Ok(false);
    }
    // La dirección que había no siempre queda seleccionada: sin esto la nueva se mezclaba con ella.
    sistema::pulsar(&[Tecla::Ctrl, Tecla::Caracter('a')], 1)?;
    sistema::escribir(url)?;
    // Lo que el navegador completa solo («…com/feed») va seleccionado detrás y puede llegar tarde: se borra hasta que quede la
    // dirección exacta dos miradas seguidas.
    let mut exactas = 0;
    let exacta = espera(CAMBIA, || {
        let hay = corta(&n.direccion());
        if hay == corta(url) {
            exactas += 1;
        } else {
            exactas = 0;
            if hay.starts_with(&corta(url)) && en_la_barra() {
                let _ = sistema::pulsar(&[Tecla::Suprimir], 1);
            }
        }
        exactas >= 2
    });
    if !exacta || !en_la_barra() {
        sistema::anotar("PESTAÑA", "la dirección no quedó bien escrita: no entro");
        sistema::pulsar(&[Tecla::Esc], 2)?;
        return Ok(false);
    }
    sistema::pulsar(&[Tecla::Enter], 1)?;
    Ok(true)
}

/// Va a `url` en la pestaña que ya tiene ese sitio, sin abrir otra. `solo_mostrar`: la pone delante y no toca su página («abre
/// YouTube» con un vídeo puesto). `None`: no está abierto (o no se pudo) y toca abrirlo.
pub fn ir(url: &str, solo_mostrar: bool) -> Result<Option<String>> {
    let Some(s) = sitio(url) else { return Ok(None) };
    let url = url.to_string();
    aparte(move |lector| {
        let Some(n) = poner_delante(lector, &s)? else {
            // Una pestaña en blanco delante: se usa esa.
            let ventana = sistema::ventana_activa().filter(sistema::es_navegador);
            if let Some(n) = ventana.and_then(|v| leer(lector, v.id).ok()).filter(|n| n.tiene_barra() && en_blanco(&n.direccion())) {
                if navegar(lector, &n, &url)? {
                    return Ok(Some(format!("Abierto en la pestaña vacía: {url}")));
                }
            }
            return Ok(None);
        };
        let quieta = solo_mostrar || corta(&n.direccion()) == corta(&url) || es_portada(&url) && SON_PROGRAMAS.contains(&s.as_str());
        if quieta {
            sistema::anotar("PESTAÑA", &format!("{s}: ya estaba abierta, la pongo delante"));
            return Ok(Some(format!("{s} ya estaba abierto: puse delante su pestaña")));
        }
        if !navegar(lector, &n, &url)? {
            return Ok(None);
        }
        sistema::anotar("PESTAÑA", &format!("{s}: navego en la que ya estaba abierta"));
        Ok(Some(format!("Abierto en la pestaña que ya tenía {s}: {url}")))
    })
}

fn en_blanco(direccion: &str) -> bool {
    let d = direccion.trim();
    d.is_empty() || matches!(d, "about:blank" | "chrome://newtab" | "chrome://newtab/" | "edge://newtab" | "edge://newtab/")
}

/// Pone delante la pestaña que se llama así, esté en la ventana que esté. `false`: no hay ninguna.
pub fn mostrar(nombre: &str) -> Result<bool> {
    let nombre = nombre.to_string();
    aparte(move |lector| {
        for n in abiertos(lector) {
            let mejor = n.pestanas.iter().filter(|p| es_de(&p.titulo, &nombre)).max_by_key(|p| p.elegida);
            if let Some(p) = mejor {
                sistema::enfocar(n.ventana)?;
                return Ok(p.elegida || elegir(p));
            }
        }
        Ok(false)
    })
}

/// Cierra las pestañas de ese sitio («cierra YouTube»), también las que no están delante, y deja la que tenías. Dice cuántas.
pub fn cerrar(nombre: &str) -> Result<usize> {
    let nombre = nombre.to_string();
    aparte(move |lector| cerrar_las_que(lector, |t| es_de(t, &nombre), MAX_CIERRES))
}

/// Cierra la única pestaña cuyo título contiene ese texto.
pub fn cerrar_titulo(titulo: &str) -> Result<String> {
    let t = sistema::plano(titulo);
    if t.is_empty() {
        bail!("indica el título de la pestaña");
    }
    aparte(move |lector| {
        let todas: Vec<String> = abiertos(lector).into_iter().flat_map(|n| n.pestanas).map(|p| p.titulo).collect();
        let mut son: Vec<&String> = todas.iter().filter(|x| sistema::plano(x) == t).collect();
        if son.is_empty() {
            son = todas.iter().filter(|x| sistema::plano(x).contains(&t)).collect();
        }
        let elegida = match son.as_slice() {
            [] => bail!("no hay ninguna pestaña con ese título; míralas con ventanas"),
            [una, resto @ ..] if resto.iter().all(|x| x == una) => (*una).clone(),
            varias => bail!("hay {} pestañas que encajan: {}", varias.len(), varias.iter().map(|x| format!("«{x}»")).collect::<Vec<_>>().join(", ")),
        };
        // Dos iguales: se cierra una.
        match cerrar_las_que(lector, |x| x == elegida, 1)? {
            0 => bail!("no pude cerrar «{elegida}»"),
            _ => Ok(elegida),
        }
    })
}

/// Cierra esa pestaña con su propio botón, sin teclado ni traer la ventana delante; si no lo enseña (muchas pestañas, Firefox),
/// la elige y usa Ctrl+W. Solo dice que sí cuando hay una menos.
fn cerrar_una(lector: &Lector, ventana: isize, p: &Pestana) -> Result<bool> {
    let cuantas = || leer(lector, ventana).map_or(0, |n| n.pestanas.len());
    let antes = cuantas();
    if !p.cerrar(lector) {
        if !elegir(p) {
            return Ok(false);
        }
        if !p.cerrar(lector) {
            sistema::enfocar(ventana)?;
            if !elegir(p) {
                return Ok(false);
            }
            sistema::pulsar(&[Tecla::Ctrl, Tecla::Caracter('w')], 1)?;
        }
    }
    Ok(espera(CAMBIA, || cuantas() < antes))
}

fn cerrar_las_que(lector: &Lector, es: impl Fn(&str) -> bool, tope: usize) -> Result<usize> {
    let mut cerradas = 0;
    for n in abiertos(lector) {
        let mia = n.pestanas.iter().find(|p| p.elegida && !es(&p.titulo));
        // De la última a la primera, y las de detrás antes que la de delante.
        let mut van: Vec<&Pestana> = n.pestanas.iter().filter(|p| es(&p.titulo)).collect();
        van.sort_by_key(|p| p.elegida);
        for p in van {
            if cerradas >= tope || sistema::frenado() {
                break;
            }
            // Entre que se leyó y ahora pudo cambiar de página: se cierra solo si sigue siendo esa.
            if p.titulo_ahora().is_some_and(|t| es(sin_memoria(&t))) && cerrar_una(lector, n.ventana, p)? {
                sistema::anotar("PESTAÑA", "cerrada");
                crate::aperturas::olvidar(|que| que.starts_with("http"));
                cerradas += 1;
            }
        }
        if let Some(p) = mia {
            if !p.esta_elegida().unwrap_or(true) {
                elegir(p);
            }
        }
    }
    Ok(cerradas)
}

/// Los títulos de las pestañas de cada ventana de navegador, con `true` en la que está delante.
pub fn lista() -> Vec<(isize, Vec<(String, bool)>)> {
    aparte(|lector| {
        Ok(abiertos(lector).into_iter().map(|n| (n.ventana, n.pestanas.into_iter().map(|p| (p.titulo, p.elegida)).collect())).collect())
    })
    .unwrap_or_default()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_sitio_de_una_direccion() {
        for (u, s) in [
            ("https://www.youtube.com", "youtube.com"),
            ("youtube.com/watch?v=abc", "youtube.com"),
            ("https://www.google.com/maps/search/x", "google.com/maps"),
            ("https://www.google.com/search?q=maps", "google.com"),
            ("https://mail.google.com/mail/u/0/#inbox", "mail.google.com"),
            ("https://es.wikipedia.org/wiki/Bogotá", "wikipedia.org"),
        ] {
            assert_eq!(sitio(u).as_deref(), Some(s), "{u}");
        }
        for u in ["", "chrome://settings", "buscar algo.", "file:///C:/a.html"] {
            assert_eq!(sitio(u).filter(|s| s.contains(".com")), None, "{u}");
        }
        assert_eq!(corta("https://www.youtube.com/"), corta("youtube.com"));
        assert!(es_portada("https://www.youtube.com/") && !es_portada("https://www.youtube.com/watch?v=a"));
    }

    #[test]
    fn reconoce_la_pestana_por_su_titulo() {
        for (t, s) in [
            ("(204) YouTube", "youtube.com"),
            ("Una canción - YouTube", "youtube.com"),
            ("Una canción - YouTube - Reproduciendo audio", "youtube.com"),
            ("Recibidos (3) - yo@correo.com - Gmail", "mail.google.com"),
            ("Mercado Libre Colombia: Mercado Libre", "mercadolibre.com.co"),
            ("Bogotá - Wikipedia", "wikipedia.org"),
            ("(2) Inicio / X", "x.com"),
            ("WhatsApp", "web.whatsapp.com"),
        ] {
            assert!(es_de(t, &nombre_del_sitio(s)), "{t}");
        }
        for t in ["Cómo usar YouTube - Documentos de Google", "YouTube Music", "Trucos de YouTube", ""] {
            assert!(!es_de(t, "youtube"), "{t}");
        }
        assert!(!es_de("Algo", ""));
    }

    #[test]
    fn el_titulo_sin_la_memoria() {
        for (t, q) in [
            ("Una canción - YouTube: Uso de memoria: 16.8 MB", "Una canción - YouTube"),
            ("Una canción - YouTube - Uso de memoria - 1,2 GB", "Una canción - YouTube"),
            ("YouTube", "YouTube"),
            ("Vídeo: parte 2", "Vídeo: parte 2"),
            ("Disco de 500 GB", "Disco de 500 GB"),
        ] {
            assert_eq!(sin_memoria(t), q);
        }
    }

    #[test]
    fn la_pestana_vacia() {
        assert!(en_blanco("") && en_blanco("chrome://newtab/") && !en_blanco("youtube.com"));
    }
}
