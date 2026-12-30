//! Los oídos: los modelos que pasan la voz a texto. El instalador ligero no los trae: flexDive baja el del idioma elegido
//! mientras se configura lo demás, y después el de respaldo. Son los mismos archivos que lleva el instalador completo.

use crate::Idioma;

/// La versión de GitHub que los guarda (no cambia con las de flexDive).
pub const VERSION: &str = "oidos-1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Oido {
    /// Parakeet v3: los 25 idiomas europeos, rápido y preciso.
    Europeo,
    /// Whisper: los demás idiomas, y el respaldo de los europeos.
    Universal,
}

/// Un archivo de un oído.
#[derive(Debug, PartialEq, Eq)]
pub struct Pieza {
    /// Dónde va, desde la carpeta de los modelos de voz.
    pub ruta: &'static str,
    /// Cómo se llama donde se baja.
    pub nombre: &'static str,
    pub bytes: u64,
    /// Lo que ocupa comprimido (gzip), si se baja así.
    pub comprimida: Option<u64>,
    pub sha256: &'static str,
}

impl Pieza {
    pub fn url(&self, origen: &str) -> String {
        format!("{origen}/download/{VERSION}/{}", self.nombre)
    }

    /// Lo que se trae de internet.
    pub fn a_bajar(&self) -> u64 {
        self.comprimida.unwrap_or(self.bytes)
    }
}

/// El modelo grande va de último: si está, el oído está entero.
const EUROPEO: &[Pieza] = &[
    Pieza { ruta: "parakeet/README.md", nombre: "parakeet-README.md", bytes: 4_905, comprimida: None, sha256: "701a3375e3fe77308d280c673d34146162d2f1602b44f97d99086e3f537a1119" },
    Pieza { ruta: "parakeet/tokens.txt", nombre: "parakeet-tokens.txt", bytes: 93_939, comprimida: None, sha256: "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d" },
    Pieza { ruta: "parakeet/joiner.int8.onnx", nombre: "parakeet-joiner.int8.onnx", bytes: 6_355_277, comprimida: None, sha256: "cbd02f3696e9944970111fb439d9c3fd365a80374565f13f2b9c7007d253fc98" },
    Pieza { ruta: "parakeet/decoder.int8.onnx", nombre: "parakeet-decoder.int8.onnx", bytes: 11_845_274, comprimida: None, sha256: "0222a86147299d4dee90edf95b6d13827edb42ad8b7c9cf0b2582f030937c0b5" },
    Pieza { ruta: "parakeet/encoder.int8.onnx", nombre: "parakeet-encoder.int8.onnx.gz", bytes: 653_312_901, comprimida: Some(449_608_573), sha256: "269c3819b33395c9a85b68afa6378d76cb52ccb2f38cb9e657285c23e0a1ebe8" },
];
const UNIVERSAL: &[Pieza] =
    &[Pieza { ruta: "ggml-small-q5_1.bin", nombre: "whisper-small-q5_1.bin", bytes: 190_085_487, comprimida: None, sha256: "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb" }];

impl Oido {
    /// El que mejor oye ese idioma.
    pub fn de(idioma: Idioma) -> Oido {
        if idioma.europeo() { Oido::Europeo } else { Oido::Universal }
    }

    pub fn piezas(self) -> &'static [Pieza] {
        match self {
            Oido::Europeo => EUROPEO,
            Oido::Universal => UNIVERSAL,
        }
    }

    /// Lo que se trae de internet para tenerlo.
    pub fn bytes(self) -> u64 {
        self.piezas().iter().map(Pieza::a_bajar).sum()
    }
}

/// ¿Se puede oír ese idioma con lo que hay? El universal los oye todos.
pub fn se_oye(idioma: Idioma, esta: impl Fn(Oido) -> bool) -> bool {
    esta(Oido::Universal) || esta(Oido::de(idioma))
}

/// El que falta por bajar: primero el del idioma y luego el de respaldo. `None`: están todos los que hacen falta.
pub fn pendiente(idioma: Idioma, esta: impl Fn(Oido) -> bool) -> Option<Oido> {
    [Oido::de(idioma), Oido::Universal].into_iter().find(|o| !esta(*o))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn son_los_mismos_archivos_del_instalador_completo() {
        let base = include_str!("../../../instalador/modelos-base.txt");
        for p in EUROPEO.iter().chain(UNIVERSAL) {
            assert!(base.lines().any(|l| l == format!("{}  {}", p.sha256, p.ruta)), "{}", p.ruta);
        }
        assert_eq!(base.lines().filter(|l| l.contains("parakeet/") || l.contains("ggml-small")).count(), EUROPEO.len() + UNIVERSAL.len());
    }

    #[test]
    fn primero_el_del_idioma_y_despues_el_de_respaldo() {
        let hay = |lista: &'static [Oido]| move |o: Oido| lista.contains(&o);
        assert_eq!(pendiente(Idioma::Es, hay(&[])), Some(Oido::Europeo));
        assert_eq!(pendiente(Idioma::Es, hay(&[Oido::Europeo])), Some(Oido::Universal));
        assert_eq!(pendiente(Idioma::Es, hay(&[Oido::Universal])), Some(Oido::Europeo));
        assert_eq!(pendiente(Idioma::Es, hay(&[Oido::Europeo, Oido::Universal])), None);
        // El japonés no usa el europeo: ni se baja.
        assert_eq!(pendiente(Idioma::Ja, hay(&[])), Some(Oido::Universal));
        assert_eq!(pendiente(Idioma::Ja, hay(&[Oido::Universal])), None);
        assert!(!se_oye(Idioma::Ja, hay(&[Oido::Europeo])) && se_oye(Idioma::Es, hay(&[Oido::Europeo])) && se_oye(Idioma::Es, hay(&[Oido::Universal])));
    }

    #[test]
    fn se_bajan_de_su_propia_version() {
        assert_eq!(UNIVERSAL[0].url("https://x/releases"), "https://x/releases/download/oidos-1/whisper-small-q5_1.bin");
        assert!(EUROPEO.last().is_some_and(|p| EUROPEO.iter().all(|q| q.bytes <= p.bytes)));
    }
}
