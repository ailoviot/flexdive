//! Los oídos: los modelos que pasan la voz a texto. El instalador ligero no los trae: flexDive baja el del idioma elegido
//! mientras se configura lo demás. Son los mismos archivos que lleva el instalador completo.

use crate::Idioma;

/// La versión de GitHub que los guarda (no cambia con las de flexDive).
pub const VERSION: &str = "oidos-1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Oido {
    /// Parakeet v3: los 25 idiomas europeos, rápido y preciso.
    Europeo,
    /// TinyASR: un archivo pequeño por idioma, varias veces más rápido que Whisper y más preciso (medido el 30-12).
    Ligero(Idioma),
    /// Whisper: ya no se baja ni viene incluido. Quien lo tenía de antes oye con él mientras llega el suyo.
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

/// Se guardan comprimidos: `ligero` los lee así, y ocupan un cuarto menos.
const fn ligera(ruta: &'static str, nombre: &'static str, bytes: u64, sha256: &'static str) -> [Pieza; 1] {
    [Pieza { ruta, nombre, bytes, comprimida: None, sha256 }]
}
/// Los que no cubre Parakeet.
const LIGEROS: &[(Idioma, [Pieza; 1])] = &[
    (Idioma::Ar, ligera("ligero/ar.tzf.gz", "tinyasr-ar.tzf.gz", 31_288_180, "ab77dcb6a17fd2b4b0d0ecf1534f6b1147ab28dbabcd6e5a4c4340bdd5eeb4e3")),
    (Idioma::Hi, ligera("ligero/hi-mr-ur.tzf.gz", "tinyasr-hi-mr-ur.tzf.gz", 31_845_582, "e3e961db0dfb0fc7508b70015280a1e7aae97d5a458840ca08b7d475e59a94ed")),
    (Idioma::Ja, ligera("ligero/ja.tzf.gz", "tinyasr-ja.tzf.gz", 38_764_152, "a45ae9ceefd835f445129186d305162ee40a2c7603b2c8bd762e4a51cbb303d7")),
    (Idioma::Ko, ligera("ligero/ko.tzf.gz", "tinyasr-ko.tzf.gz", 37_771_646, "90628502ceb88b0d06f7d47a0d01f2a2c5be7ff5df940050c8a58837396a24f0")),
    (Idioma::Zh, ligera("ligero/zh.tzf.gz", "tinyasr-zh.tzf.gz", 37_248_428, "533cd1ccf30fc6f4e0308dfa81f80f0323bacc51a927c1850a24e7a8e176bb59")),
];

fn ligero(idioma: Idioma) -> &'static [Pieza] {
    LIGEROS.iter().find(|(i, _)| *i == idioma).map_or(&[], |(_, p)| p)
}

impl Oido {
    /// El que mejor oye ese idioma.
    pub fn de(idioma: Idioma) -> Oido {
        if idioma.europeo() { Oido::Europeo } else { Oido::Ligero(idioma) }
    }

    pub fn piezas(self) -> &'static [Pieza] {
        match self {
            Oido::Europeo => EUROPEO,
            Oido::Ligero(idioma) => ligero(idioma),
            Oido::Universal => &[],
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

/// El que falta por bajar. `None`: está el del idioma.
pub fn pendiente(idioma: Idioma, esta: impl Fn(Oido) -> bool) -> Option<Oido> {
    Some(Oido::de(idioma)).filter(|o| !esta(*o))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn son_los_mismos_archivos_del_instalador_completo() {
        let base = include_str!("../../../instalador/modelos-base.txt");
        for p in EUROPEO {
            assert!(base.lines().any(|l| l == format!("{}  {}", p.sha256, p.ruta)), "{}", p.ruta);
        }
        let ligeros = include_str!("../../../instalador/modelos-ligeros.txt");
        assert!(LIGEROS.iter().flat_map(|(_, p)| p).map(|p| format!("{}  {}", p.sha256, p.ruta)).eq(ligeros.lines().map(str::to_string)));
        assert_eq!(base.lines().filter(|l| l.contains("parakeet/")).count(), EUROPEO.len());
    }

    #[test]
    fn solo_se_baja_el_del_idioma() {
        let hay = |lista: &'static [Oido]| move |o: Oido| lista.contains(&o);
        assert_eq!(pendiente(Idioma::Es, hay(&[])), Some(Oido::Europeo));
        assert_eq!(pendiente(Idioma::Es, hay(&[Oido::Europeo])), None);
        assert_eq!(pendiente(Idioma::Zh, hay(&[Oido::Europeo])), Some(Oido::Ligero(Idioma::Zh)));
        assert_eq!(pendiente(Idioma::Ja, hay(&[Oido::Ligero(Idioma::Ja)])), None);
        // Quien tenía Whisper sigue oyendo mientras llega el suyo.
        assert_eq!(pendiente(Idioma::Ja, hay(&[Oido::Universal])), Some(Oido::Ligero(Idioma::Ja)));
        assert!(se_oye(Idioma::Ja, hay(&[Oido::Universal])) && se_oye(Idioma::Es, hay(&[Oido::Universal])));
        assert!(!se_oye(Idioma::Ja, hay(&[Oido::Europeo])) && !se_oye(Idioma::Ko, hay(&[Oido::Ligero(Idioma::Ja)])));
    }

    #[test]
    fn cada_idioma_tiene_un_oido_con_archivos() {
        for i in Idioma::TODOS {
            assert!(Oido::de(i).bytes() > 0, "{i:?}");
            assert_eq!(Oido::de(i) == Oido::Europeo, i.europeo(), "{i:?}");
        }
    }

    #[test]
    fn se_bajan_de_su_propia_version() {
        assert_eq!(EUROPEO[1].url("https://x/releases"), "https://x/releases/download/oidos-1/parakeet-tokens.txt");
        assert!(EUROPEO.last().is_some_and(|p| EUROPEO.iter().all(|q| q.bytes <= p.bytes)));
    }
}
