//! Por qué proxy se sale a internet: el de las variables `https_proxy`, `http_proxy`, `all_proxy` y `no_proxy`, o, si no
//! hay ninguna, el de los ajustes de GNOME. Los servidores de este PC y de tu red van siempre directos.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::red::Direccion;

/// Sin `Debug`: lleva la contraseña.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Proxy {
    pub(super) servidor: String,
    pub(super) puerto: u16,
    /// «usuario:contraseña» en base64.
    credencial: Option<String>,
}

#[derive(Clone, Default)]
struct Ajustes {
    https: Option<String>,
    http: Option<String>,
    /// Servidores a los que se va directo, separados por comas.
    sin: String,
}

impl Proxy {
    /// `[http://][usuario:contraseña@]servidor[:puerto]`.
    pub(super) fn leer(texto: &str) -> Result<Proxy, String> {
        let t = texto.trim().trim_end_matches('/');
        let resto = match t.split_once("://") {
            Some((e, r)) if e.eq_ignore_ascii_case("http") => r,
            Some((e, _)) => return Err(format!("flexDive todavía no usa proxies «{e}://»: pon uno «http://»")),
            None => t,
        };
        let (usuario, lugar) = resto.rsplit_once('@').map_or((None, resto), |(u, l)| (Some(u), l));
        let d = crate::red::partir(&format!("http://{lugar}")).map_err(|_| "la dirección del proxy no es válida".to_string())?;
        if d.servidor.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return Err("la dirección del proxy no es válida".into());
        }
        let con_puerto = lugar.rsplit_once(':').is_some_and(|(_, p)| p.parse::<u16>().is_ok());
        Ok(Proxy {
            servidor: d.servidor,
            // El de siempre, el mismo que usa curl.
            puerto: if con_puerto { d.puerto } else { 1080 },
            credencial: usuario.map(|u| base64(&sin_porcientos(u))),
        })
    }

    /// La cabecera con la que se presenta, si pide usuario.
    pub(super) fn cabecera(&self) -> String {
        self.credencial.as_ref().map(|c| format!("Proxy-Authorization: Basic {c}\r\n")).unwrap_or_default()
    }
}

/// El que toca para esa dirección.
pub(super) fn para(d: &Direccion) -> Result<Option<Proxy>, String> {
    if d.es_de_casa() {
        return Ok(None);
    }
    elegir(&ajustes(), d)
}

fn elegir(a: &Ajustes, d: &Direccion) -> Result<Option<Proxy>, String> {
    let cual = if d.segura { &a.https } else { &a.http };
    match cual.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) if !directo(&a.sin, d) => Proxy::leer(p).map(Some),
        _ => Ok(None),
    }
}

/// «empresa.com», «.empresa.com» y «*.empresa.com» valen también para lo que cuelga; «*», para todo.
fn directo(lista: &str, d: &Direccion) -> bool {
    let servidor = d.servidor.to_ascii_lowercase();
    lista.split([',', ' ']).map(|n| n.trim().to_ascii_lowercase()).filter(|n| !n.is_empty()).any(|n| {
        let (n, puerto) = match n.rsplit_once(':') {
            Some((a, p)) if !a.contains(':') && p.parse::<u16>().is_ok() => (a.to_string(), p.parse::<u16>().ok()),
            _ => (n, None),
        };
        let base = n.trim_start_matches('*').trim_start_matches('.');
        let suyo = n == "*" || servidor == base || !base.is_empty() && servidor.strip_suffix(base).is_some_and(|s| s.ends_with('.'));
        suyo && puerto.is_none_or(|p| p == d.puerto)
    })
}

/// Los de ahora. Preguntar a GNOME cuesta unos milisegundos: se recuerda un minuto.
fn ajustes() -> Ajustes {
    static ULTIMOS: Mutex<Option<(Instant, Ajustes)>> = Mutex::new(None);
    let Ok(mut u) = ULTIMOS.lock() else { return Ajustes::default() };
    if let Some((cuando, a)) = u.as_ref()
        && cuando.elapsed() < Duration::from_secs(60)
    {
        return a.clone();
    }
    let a = del_entorno(|n| std::env::var(n).ok()).or_else(de_gnome).unwrap_or_default();
    *u = Some((Instant::now(), a.clone()));
    a
}

fn del_entorno(ver: impl Fn(&str) -> Option<String>) -> Option<Ajustes> {
    let una = |nombres: &[&str]| nombres.iter().filter_map(|n| ver(n)).find(|v| !v.trim().is_empty());
    let todas = una(&["all_proxy", "ALL_PROXY"]);
    let https = una(&["https_proxy", "HTTPS_PROXY"]).or_else(|| todas.clone());
    // En mayúsculas no: en un servidor web, `HTTP_PROXY` puede venir de una cabecera de fuera (curl tampoco la usa).
    let http = una(&["http_proxy"]).or(todas);
    (https.is_some() || http.is_some()).then(|| Ajustes { https, http, sin: una(&["no_proxy", "NO_PROXY"]).unwrap_or_default() })
}

fn de_gnome() -> Option<Ajustes> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let s = std::process::Command::new("gsettings").args(["list-recursively", "org.gnome.system.proxy"]).stderr(std::process::Stdio::null()).output().ok()?;
    leer_gnome(&String::from_utf8_lossy(&s.stdout))
}

/// Un renglón por ajuste: «org.gnome.system.proxy.https host 'proxy.empresa'».
fn leer_gnome(texto: &str) -> Option<Ajustes> {
    let ver = |esquema: &str, clave: &str| {
        let l = texto.lines().find_map(|l| l.strip_prefix(&format!("org.gnome.system.proxy{esquema} {clave} ")))?;
        Some(l.trim().trim_matches('\'').to_string())
    };
    // «auto» (un archivo que decide) no se usa.
    if ver("", "mode")? != "manual" {
        return None;
    }
    let uno = |cual: &str| {
        let (servidor, puerto) = (ver(cual, "host").filter(|h| !h.is_empty())?, ver(cual, "port").filter(|p| p != "0")?);
        let quien = (ver(".http", "use-authentication").as_deref() == Some("true"))
            .then(|| Some(format!("{}:{}@", con_porcientos(&ver(".http", "authentication-user")?), con_porcientos(&ver(".http", "authentication-password")?))))
            .flatten()
            .unwrap_or_default();
        Some(format!("http://{quien}{servidor}:{puerto}"))
    };
    let http = uno(".http");
    let https = if ver("", "use-same-proxy").as_deref() == Some("true") && uno(".https").is_none() { http.clone() } else { uno(".https") };
    let sin = ver("", "ignore-hosts").unwrap_or_default().replace(['[', ']', '\''], "");
    Some(Ajustes { https, http, sin })
}

fn con_porcientos(t: &str) -> String {
    t.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn sin_porcientos(t: &str) -> Vec<u8> {
    let b = t.as_bytes();
    let (mut v, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| b.get(i + 1..i + 3)).flatten().and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        v.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    v
}

fn base64(datos: &[u8]) -> String {
    const LETRAS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(datos.len().div_ceil(3) * 4);
    for t in datos.chunks(3) {
        let n = (0..3).fold(0u32, |n, i| n << 8 | u32::from(*t.get(i).unwrap_or(&0)));
        for i in 0..4 {
            s.push(if i <= t.len() { LETRAS[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    s
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::red::partir;

    fn cual(a: &Ajustes, url: &str) -> Option<(String, u16)> {
        elegir(a, &partir(url).unwrap()).unwrap().map(|p| (p.servidor, p.puerto))
    }

    #[test]
    fn el_del_entorno() {
        let con = |v: &'static [(&'static str, &'static str)]| del_entorno(move |n| v.iter().find(|(k, _)| *k == n).map(|(_, v)| v.to_string()));
        assert!(con(&[]).is_none());
        assert!(con(&[("HTTP_PROXY", "http://malo:1")]).is_none());
        let a = con(&[("https_proxy", "http://p.empresa:3128/"), ("no_proxy", "interno.com, .nube.com,otro.com:8443")]).unwrap();
        assert_eq!(cual(&a, "https://api.openai.com/v1"), Some(("p.empresa".into(), 3128)));
        assert_eq!(cual(&a, "http://api.openai.com/v1"), None);
        for directa in ["https://interno.com", "https://ia.interno.com", "https://x.nube.com", "https://otro.com:8443"] {
            assert_eq!(cual(&a, directa), None, "{directa}");
        }
        for pasa in ["https://falsointerno.com", "https://otro.com"] {
            assert!(cual(&a, pasa).is_some(), "{pasa}");
        }
        assert_eq!(cual(&con(&[("ALL_PROXY", "p:8080")]).unwrap(), "http://a.com"), Some(("p".into(), 8080)));
        assert!(elegir(&con(&[("all_proxy", "socks5://p:1")]).unwrap(), &partir("https://a.com").unwrap()).is_err());
        assert!(para(&partir("http://127.0.0.1:1234").unwrap()).unwrap().is_none());
    }

    #[test]
    fn el_de_gnome() {
        let t = "org.gnome.system.proxy autoconfig-url ''\norg.gnome.system.proxy ignore-hosts ['localhost', '*.interno.com']\norg.gnome.system.proxy mode 'MODO'\norg.gnome.system.proxy use-same-proxy true\norg.gnome.system.proxy.http authentication-password 'a:b@c'\norg.gnome.system.proxy.http authentication-user 'ana'\norg.gnome.system.proxy.http enabled false\norg.gnome.system.proxy.http host 'proxy.uni.edu'\norg.gnome.system.proxy.http port 8080\norg.gnome.system.proxy.http use-authentication true\norg.gnome.system.proxy.https host ''\norg.gnome.system.proxy.https port 0\n";
        assert!(leer_gnome(&t.replace("MODO", "none")).is_none());
        let a = leer_gnome(&t.replace("MODO", "manual")).unwrap();
        assert_eq!(cual(&a, "https://a.com"), Some(("proxy.uni.edu".into(), 8080)));
        assert_eq!(cual(&a, "https://b.interno.com"), None);
        let p = elegir(&a, &partir("https://a.com").unwrap()).unwrap().unwrap();
        assert_eq!(p.cabecera(), "Proxy-Authorization: Basic YW5hOmE6YkBj\r\n");
    }

    #[test]
    fn base64_de_siempre() {
        for (t, b) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg==")] {
            assert_eq!(base64(t.as_bytes()), b);
        }
    }
}
