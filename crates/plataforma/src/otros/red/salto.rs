//! Las redirecciones: a dónde manda el servidor y qué se le puede llevar allí. WinHTTP las sigue solo; aquí hay que decidirlo.

use crate::red::{Direccion, partir};

/// Más es una vuelta sin fin.
pub(super) const TOPE: usize = 5;

/// ¿Con este código y este método se repite el pedido en otro sitio? Un POST solo si el servidor pide repetirlo igual.
pub(super) fn se_sigue(codigo: u32, metodo: &str) -> bool {
    match codigo {
        307 | 308 => true,
        301..=303 => matches!(metodo, "GET" | "HEAD"),
        _ => false,
    }
}

/// La dirección nueva y la ruta entera. `None`: no se debe ir (de https a http, por ejemplo).
pub(super) fn destino(de: &Direccion, ruta: &str, a: &str) -> Option<(Direccion, String)> {
    let a = a.trim().split('#').next().unwrap_or("");
    let esquema = if de.segura { "https" } else { "http" };
    let entera = if a.starts_with("//") {
        format!("{esquema}:{a}")
    } else if a.to_ascii_lowercase().starts_with("http://") || a.to_ascii_lowercase().starts_with("https://") {
        a.to_string()
    } else if a.is_empty() {
        return None;
    } else {
        // En el mismo servidor.
        let sin_consulta = ruta.split('?').next().unwrap_or("/");
        let carpeta = &sin_consulta[..sin_consulta.rfind('/').map_or(0, |i| i + 1)];
        let nueva = match a.as_bytes()[0] {
            b'/' => a.to_string(),
            b'?' => format!("{sin_consulta}{a}"),
            _ => format!("{carpeta}{a}"),
        };
        return Some((de.clone(), nueva));
    };
    let inicio = entera.find("://")? + 3;
    let corte = entera[inicio..].find(['/', '?']).map_or(entera.len(), |i| inicio + i);
    let d = partir(&entera[..corte]).ok()?;
    if de.segura && !d.segura || d.servidor.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let resto = &entera[corte..];
    Some((d, if resto.starts_with('/') { resto.to_string() } else { format!("/{resto}") }))
}

/// Misma puerta: se le puede llevar la clave. Pasar de http a https en el mismo servidor también vale.
pub(super) fn mismo_dueno(de: &Direccion, a: &Direccion) -> bool {
    let nombre = de.servidor.eq_ignore_ascii_case(&a.servidor);
    let puerto = de.puerto == a.puerto && de.segura == a.segura;
    nombre && (puerto || !de.segura && de.puerto == 80 && a.segura && a.puerto == 443)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn a_donde_manda() {
        let de = partir("https://a.com/v1").unwrap();
        let ir = |a: &str| destino(&de, "/v1/x/y?z=1", a).map(|(d, r)| (d.servidor, d.puerto, r));
        let aqui = |r: &str| Some(("a.com".to_string(), 443, r.to_string()));
        assert_eq!(ir("/v1/x/y/"), aqui("/v1/x/y/"));
        assert_eq!(ir("w"), aqui("/v1/x/w"));
        assert_eq!(ir("?z=2"), aqui("/v1/x/y?z=2"));
        assert_eq!(ir("https://a.com"), aqui("/"));
        assert_eq!(ir("//b.com:8443/p?q#f"), Some(("b.com".into(), 8443, "/p?q".into())));
        for no in ["", "http://a.com/v1", "ftp://a.com//x", "https:///x"] {
            assert!(ir(no).is_none_or(|(s, _, _)| s == "a.com" && no.starts_with("ftp")), "{no}");
        }
    }

    #[test]
    fn a_quien_se_le_lleva_la_clave() {
        let d = |u| partir(u).unwrap();
        assert!(mismo_dueno(&d("https://a.com/1"), &d("https://A.com/2")));
        assert!(mismo_dueno(&d("http://a.com"), &d("https://a.com")));
        for otro in ["https://b.com", "https://a.com:8443", "https://a.com.b.com", "http://a.com"] {
            assert!(!mismo_dueno(&d("https://a.com"), &d(otro)), "{otro}");
        }
    }

    #[test]
    fn que_se_sigue() {
        assert!(se_sigue(302, "GET") && se_sigue(307, "POST") && se_sigue(308, "POST"));
        assert!(!se_sigue(302, "POST") && !se_sigue(304, "GET") && !se_sigue(200, "GET"));
    }
}
