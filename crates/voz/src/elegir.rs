//! Reglas puras para escoger la voz.

use nucleo::Idioma;

#[derive(Clone, Debug, PartialEq)]
pub struct VozDisponible {
    pub nombre: String,
    /// Etiqueta BCP-47, por ejemplo "es-MX".
    pub idioma: String,
}

fn es_del_idioma(etiqueta: &str, idioma: Idioma) -> bool {
    Idioma::desde_codigo(etiqueta) == Some(idioma)
}

/// La variante que se prefiere si hay varias: el chino se escribe simplificado y se dice en mandarín (zh-CN);
/// las voces de Hong Kong (zh-HK) hablan cantonés.
fn variante_preferida(etiqueta: &str, idioma: Idioma) -> bool {
    match idioma {
        Idioma::Zh => etiqueta.trim().eq_ignore_ascii_case("zh-CN"),
        _ => true,
    }
}

/// La voz del idioma cuyo nombre contenga `preferida`; si no hay, la primera del idioma (en su variante preferida).
pub fn voz(voces: &[VozDisponible], idioma: Idioma, preferida: &str) -> Option<usize> {
    let p = preferida.trim().to_lowercase();
    let del_idioma: Vec<usize> = (0..voces.len()).filter(|&i| es_del_idioma(&voces[i].idioma, idioma)).collect();
    if !p.is_empty() {
        if let Some(&i) = del_idioma.iter().find(|&&i| voces[i].nombre.to_lowercase().contains(&p)) {
            return Some(i);
        }
    }
    del_idioma.iter().find(|&&i| variante_preferida(&voces[i].idioma, idioma)).or(del_idioma.first()).copied()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn voces() -> Vec<VozDisponible> {
        [("Microsoft David", "en-US"), ("Microsoft Sabina", "es-MX"), ("Microsoft Raul", "es-MX")]
            .iter()
            .map(|(n, i)| VozDisponible { nombre: n.to_string(), idioma: i.to_string() })
            .collect()
    }

    #[test]
    fn escoge_por_idioma_y_preferencia() {
        assert_eq!(voz(&voces(), Idioma::Es, ""), Some(1));
        assert_eq!(voz(&voces(), Idioma::Es, "raul"), Some(2));
        assert_eq!(voz(&voces(), Idioma::Es, "Zira"), Some(1));
        assert_eq!(voz(&voces(), Idioma::En, ""), Some(0));
        assert_eq!(voz(&voces(), Idioma::Ar, ""), None);
    }

    #[test]
    fn los_idiomas_nuevos_por_su_etiqueta() {
        let voces: Vec<VozDisponible> = [
            ("Microsoft Tracy", "zh-HK"),
            ("Microsoft Huihui", "zh-CN"),
            ("Microsoft Haruka", "ja-JP"),
            ("Microsoft Heami", "ko-KR"),
            ("Microsoft Kalpana", "hi-IN"),
            ("Microsoft Hedda", "de-DE"),
            ("Microsoft Elsa", "it-IT"),
        ]
        .iter()
        .map(|(n, i)| VozDisponible { nombre: n.to_string(), idioma: i.to_string() })
        .collect();
        assert_eq!(voz(&voces, Idioma::Zh, ""), Some(1));
        assert_eq!(voz(&voces, Idioma::Zh, "tracy"), Some(0));
        assert_eq!(voz(&voces, Idioma::Ja, ""), Some(2));
        assert_eq!(voz(&voces, Idioma::Ko, ""), Some(3));
        assert_eq!(voz(&voces, Idioma::Hi, ""), Some(4));
        assert_eq!(voz(&voces, Idioma::De, ""), Some(5));
        assert_eq!(voz(&voces, Idioma::It, ""), Some(6));
        assert_eq!(voz(&voces[..1], Idioma::Zh, ""), Some(0));
    }
}
