use serde::{Deserialize, Serialize};

/// Idiomas de la interfaz y de la voz. Agregar uno = una variante aquí, su `idiomas/<código>.toml` y su archivo .po.
/// El orden de `TODOS` es el de los menús y el de las columnas de las tablas de textos.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Idioma {
    #[default]
    Es,
    En,
    Fr,
    It,
    De,
    Pt,
    Ar,
    Hi,
    Ja,
    Zh,
    Ko,
    Nl,
    Pl,
    Ru,
    Uk,
    Cs,
    Sk,
    Sl,
    Hr,
    Bg,
    Ro,
    Hu,
    El,
    Da,
    Sv,
    Fi,
    Et,
    Lv,
    Lt,
    Mt,
}

impl Idioma {
    pub const TODOS: [Idioma; 30] = [
        Idioma::Es,
        Idioma::En,
        Idioma::Fr,
        Idioma::It,
        Idioma::De,
        Idioma::Pt,
        Idioma::Ar,
        Idioma::Hi,
        Idioma::Ja,
        Idioma::Zh,
        Idioma::Ko,
        Idioma::Nl,
        Idioma::Pl,
        Idioma::Ru,
        Idioma::Uk,
        Idioma::Cs,
        Idioma::Sk,
        Idioma::Sl,
        Idioma::Hr,
        Idioma::Bg,
        Idioma::Ro,
        Idioma::Hu,
        Idioma::El,
        Idioma::Da,
        Idioma::Sv,
        Idioma::Fi,
        Idioma::Et,
        Idioma::Lv,
        Idioma::Lt,
        Idioma::Mt,
    ];

    pub fn codigo(self) -> &'static str {
        match self {
            Idioma::Es => "es",
            Idioma::En => "en",
            Idioma::Fr => "fr",
            Idioma::It => "it",
            Idioma::De => "de",
            Idioma::Pt => "pt",
            Idioma::Ar => "ar",
            Idioma::Hi => "hi",
            Idioma::Ja => "ja",
            Idioma::Zh => "zh",
            Idioma::Ko => "ko",
            Idioma::Nl => "nl",
            Idioma::Pl => "pl",
            Idioma::Ru => "ru",
            Idioma::Uk => "uk",
            Idioma::Cs => "cs",
            Idioma::Sk => "sk",
            Idioma::Sl => "sl",
            Idioma::Hr => "hr",
            Idioma::Bg => "bg",
            Idioma::Ro => "ro",
            Idioma::Hu => "hu",
            Idioma::El => "el",
            Idioma::Da => "da",
            Idioma::Sv => "sv",
            Idioma::Fi => "fi",
            Idioma::Et => "et",
            Idioma::Lv => "lv",
            Idioma::Lt => "lt",
            Idioma::Mt => "mt",
        }
    }

    /// Acepta "es", "ES" o "es-MX".
    pub fn desde_codigo(codigo: &str) -> Option<Idioma> {
        let base = codigo.trim().split(['-', '_']).next()?.to_lowercase();
        Idioma::TODOS.into_iter().find(|i| i.codigo() == base)
    }

    /// Cómo se llama el idioma en ese mismo idioma (para el menú y para las instrucciones del cerebro).
    pub fn nombre_propio(self) -> &'static str {
        match self {
            Idioma::Es => "español",
            Idioma::En => "English",
            Idioma::Fr => "français",
            Idioma::It => "italiano",
            Idioma::De => "Deutsch",
            Idioma::Pt => "português",
            Idioma::Ar => "العربية",
            Idioma::Hi => "हिन्दी",
            Idioma::Ja => "日本語",
            Idioma::Zh => "中文",
            Idioma::Ko => "한국어",
            Idioma::Nl => "Nederlands",
            Idioma::Pl => "polski",
            Idioma::Ru => "русский",
            Idioma::Uk => "українська",
            Idioma::Cs => "čeština",
            Idioma::Sk => "slovenčina",
            Idioma::Sl => "slovenščina",
            Idioma::Hr => "hrvatski",
            Idioma::Bg => "български",
            Idioma::Ro => "română",
            Idioma::Hu => "magyar",
            Idioma::El => "ελληνικά",
            Idioma::Da => "dansk",
            Idioma::Sv => "svenska",
            Idioma::Fi => "suomi",
            Idioma::Et => "eesti",
            Idioma::Lv => "latviešu",
            Idioma::Lt => "lietuvių",
            Idioma::Mt => "Malti",
        }
    }

    pub fn de_derecha_a_izquierda(self) -> bool {
        self == Idioma::Ar
    }

    /// Escrituras sin espacios entre palabras (japonés y chino): cambia cómo se cuentan y cortan las frases.
    pub fn sin_espacios(self) -> bool {
        matches!(self, Idioma::Ja | Idioma::Zh)
    }

    /// Los que entiende Parakeet, el oído rápido y preciso (los europeos); los demás van con el ligero (TinyASR).
    pub fn europeo(self) -> bool {
        !matches!(self, Idioma::Ar | Idioma::Hi | Idioma::Ja | Idioma::Zh | Idioma::Ko)
    }

    pub fn indice(self) -> usize {
        Idioma::TODOS.iter().position(|i| *i == self).unwrap_or(0)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn reconoce_codigos_con_region() {
        assert_eq!(Idioma::desde_codigo("es-MX"), Some(Idioma::Es));
        assert_eq!(Idioma::desde_codigo("AR"), Some(Idioma::Ar));
        assert_eq!(Idioma::desde_codigo("pt_BR"), Some(Idioma::Pt));
        assert_eq!(Idioma::desde_codigo("zh-CN"), Some(Idioma::Zh));
        assert_eq!(Idioma::desde_codigo("ru-RU"), Some(Idioma::Ru));
        assert_eq!(Idioma::desde_codigo("tr"), None);
    }

    #[test]
    fn treinta_idiomas_con_codigo_unico() {
        assert_eq!(Idioma::TODOS.len(), 30);
        assert_eq!(Idioma::TODOS.iter().filter(|i| i.europeo()).count(), 25, "los de Parakeet");
        for (i, a) in Idioma::TODOS.iter().enumerate() {
            assert_eq!(a.indice(), i);
            assert_eq!(Idioma::desde_codigo(a.codigo()), Some(*a));
        }
    }

    #[test]
    fn solo_el_arabe_va_de_derecha_a_izquierda() {
        assert!(Idioma::Ar.de_derecha_a_izquierda());
        assert!(Idioma::TODOS.iter().filter(|i| i.de_derecha_a_izquierda()).count() == 1);
    }

    #[test]
    fn la_configuracion_guarda_el_codigo() {
        #[derive(Serialize, Deserialize)]
        struct C {
            idioma: Idioma,
        }
        let t = toml::to_string(&C { idioma: Idioma::Ko }).unwrap();
        assert!(t.contains("\"ko\""));
        assert_eq!(toml::from_str::<C>("idioma = \"hi\"").unwrap().idioma, Idioma::Hi);
    }
}
