//! Te llaman por su nombre en mitad de una voz que no para (la tele, una película, gente hablando).
//! El oído junta todo lo que suena seguido en una sola frase, hasta 20 s: «Aura, ¿qué hora es?» quedaba enterrado
//! dentro y ella no contestaba (22-12). Ahora, mientras esa voz sigue, se escuchan sus últimos segundos cada rato
//! (`voz::oido`) y aquí se decide, solo con el texto, si te están llamando y dónde termina lo que pides.

use crate::Idioma;
use crate::atencion::para_mi_con_algo_sonando;
use crate::conversacion::{empieza_con_nombre, frase_incompleta};
use crate::escucha::{Juicio, juzgar, saluda};
use crate::locales::{Intencion, con_su_nombre, intencion, normalizar, pegado};

/// Justo delante del nombre: se habla de ella (o de otra cosa que se llama igual), no se la llama.
const HABLAN_DE_ELLA: &[&str] = &[
    "el", "la", "los", "las", "un", "una", "su", "sus", "tu", "mi", "del", "al", "de", "a", "con", "por", "para", "que", "sin", "como",
    "es", "era", "the", "an", "of", "to", "with", "for", "my", "your", "his", "her", "is", "was", "le", "une", "du", "avec", "pour", "sa",
    "il", "lo", "di", "da", "per", "der", "die", "das", "ein", "eine", "von", "mit", "fur", "o", "um", "uma", "do", "com",
];

/// Justo detrás, sin coma: se cuenta algo de ella («Aura dijo que…»).
const CUENTAN_DE_ELLA: &[&str] = &[
    "dijo", "dice", "decia", "tiene", "tenia", "estaba", "era", "fue", "habia", "iba", "se", "le", "les", "is", "was", "has", "had",
    "said", "says", "a dit", "est", "ist", "war", "hat", "ha",
];

/// Tras una orden ya completa, lo que indica que aún la estás diciendo («abre Paint y dibuja…»).
const SIGUE: &[&str] = &[
    "y", "e", "o", "luego", "despues", "en", "con", "de", "del", "para", "por", "and", "then", "in", "on", "with", "of", "to", "for",
    "et", "puis", "dans", "avec", "poi", "su", "und", "dann", "im", "mit", "em", "com", "depois",
];

/// Sondeos sin nada que pedir tras su nombre: solo la llamabas, y lo que se oye después es la tele.
const SONDEOS_SOLO_NOMBRE: u32 = 2;
/// Palabras de más con las que una orden abierta («abre…») ya no está creciendo por ti.
const PALABRAS_DE_MAS: usize = 5;

/// Su nombre, escrito como otra palabra que suena igual: el oído pone «Ahora» cuando dices «Aura» (22-12). Se corrige
/// solo donde se la puede estar llamando: al empezar una oración y con algo para ella detrás («Ahora, ¿qué hora es?»)
/// o, con `sola`, cuando no se oyó nada más.
pub fn con_su_nombre_bien(texto: &str, asistente: &str, idioma: Idioma, sola: bool) -> String {
    let nombre = normalizar(asistente);
    if nombre.contains(' ') || nombre.chars().count() < 4 || pegado(&nombre) {
        return texto.to_string();
    }
    let suena = como_se_dice(&nombre);
    let palabras: Vec<&str> = texto.split_whitespace().collect();
    let cierra = |p: &str| p.ends_with(['.', '?', '!', '…']);
    let mut salida: Vec<String> = palabras.iter().map(|p| p.to_string()).collect();
    for (i, palabra) in palabras.iter().enumerate() {
        let n = normalizar(palabra);
        if n == nombre || como_se_dice(&n) != suena || (i > 0 && !cierra(palabras[i - 1])) {
            continue;
        }
        let resto = if cierra(palabra) { String::new() } else { palabras[i + 1..].join(" ") };
        let la_llama = if resto.is_empty() {
            sola && palabras.len() == 1
        } else {
            le_pide(&resto, asistente, idioma)
        };
        if la_llama {
            let signo = |c: &char| !c.is_alphanumeric();
            let delante: String = palabra.chars().take_while(signo).collect();
            let detras: Vec<char> = palabra.chars().rev().take_while(signo).collect();
            salida[i] = format!("{delante}{asistente}{}", detras.into_iter().rev().collect::<String>());
        }
    }
    salida.join(" ")
}

/// Cómo suena una palabra dicha deprisa: sin haches, con las vocales y consonantes que se confunden igualadas
/// («ahora» y «aura» quedan igual).
pub(crate) fn como_se_dice(palabra: &str) -> String {
    let mut s = String::with_capacity(palabra.len());
    for c in palabra.chars() {
        let c = match c {
            'h' => continue,
            'o' => 'u',
            'e' | 'y' => 'i',
            'v' => 'b',
            'z' => 's',
            'k' | 'q' => 'c',
            _ => c,
        };
        if !s.ends_with(c) {
            s.push(c);
        }
    }
    s
}

/// Lo oído desde su nombre, si la llaman a media frase. `termino`: la voz ya paró; si no, el nombre en la última
/// palabra no basta (lo que venga detrás dirá si la llaman).
pub fn desde_su_nombre(texto: &str, asistente: &str, termino: bool) -> Option<String> {
    let nombre = normalizar(asistente);
    if nombre.is_empty() {
        return None;
    }
    if pegado(&nombre) {
        let i = texto.find(asistente.trim())?;
        let suelto = texto[..i].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
        return suelto.then(|| texto[i..].to_string());
    }
    let palabras: Vec<&str> = texto.split_whitespace().collect();
    let n: Vec<String> = palabras.iter().map(|p| con_su_nombre(normalizar(p), &nombre)).collect();
    let largo = nombre.split(' ').count();
    (0..(n.len() + 1).saturating_sub(largo)).find_map(|i| {
        if n[i..i + largo].join(" ") != nombre {
            return None;
        }
        let con_signo = palabras[i + largo - 1].chars().next_back().is_some_and(|c| !c.is_alphanumeric());
        let delante = i.checked_sub(1).map(|j| (n[j].as_str(), palabras[j]));
        // «…de la casa. Aura, abre…»: con un signo entre medias, lo de delante es otra frase.
        let de_ella = delante.is_some_and(|(p, tal_cual)| {
            HABLAN_DE_ELLA.contains(&p) && tal_cual.chars().next_back().is_some_and(char::is_alphanumeric)
        });
        let cuentan = match n.get(i + largo) {
            Some(p) => !con_signo && CUENTAN_DE_ELLA.contains(&p.as_str()),
            None => !termino,
        };
        (!de_ella && !cuentan).then(|| palabras[i..].join(" "))
    })
}

/// De una frase terminada, lo que es para ella: desde su nombre si la llamaste tras otra cosa. Lo que ya empieza
/// llamándola o con una orden («escribe hola, Aura») se queda entero.
pub fn recortar(texto: String, asistente: &str) -> String {
    if es_tuya(&texto, asistente) {
        return texto;
    }
    desde_su_nombre(&texto, asistente, true).unwrap_or(texto)
}

/// Dos partes seguidas de lo mismo, transcritas por separado: el oído cierra cada una con punto, y «…al viernes. Y que
/// lleven…» era una sola oración.
pub fn unir(antes: &str, despues: &str) -> String {
    let (antes, despues) = (antes.trim(), despues.trim());
    if antes.is_empty() || despues.is_empty() {
        return format!("{antes}{despues}");
    }
    let primera = despues.split_whitespace().next().unwrap_or("");
    let sigue = normalizar(primera);
    if let Some(sin_punto) = antes.strip_suffix('.').filter(|a| !a.ends_with('.') && (sigue == "que" || sigue == "that" || SIGUE.contains(&sigue.as_str()))) {
        let resto = &despues[primera.len()..];
        return format!("{sin_punto}, {}{resto}", primera.to_lowercase());
    }
    let junto = antes.chars().next_back().is_some_and(sin_espacios) || despues.chars().next().is_some_and(sin_espacios);
    format!("{antes}{}{despues}", if junto { "" } else { " " })
}

/// Letras y signos de los idiomas que no separan las palabras (chino y japonés).
fn sin_espacios(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{30FF}' | '\u{3400}'..='\u{9FFF}' | '\u{FF00}'..='\u{FFEF}')
}

/// ¿Lo que empieza así ya es para ella? Entonces no hay que buscar su nombre dentro ni cortarle nada.
pub fn es_tuya(principio: &str, asistente: &str) -> bool {
    empieza_con_nombre(principio, asistente) || para_mi_con_algo_sonando(principio, asistente, false)
}

/// Una llamada en curso: lo oído desde su nombre, que crece en cada sondeo con lo tuyo y, detrás, lo de la tele.
#[derive(Clone, Debug, Default)]
pub struct Llamada {
    /// Lo último que se oyó desde su nombre.
    texto: String,
    /// Una orden que ya se puede cumplir aquí mismo tal como está («Aura, abre Paint»).
    completa: Option<String>,
    sin_orden: u32,
}

impl Llamada {
    /// Otro sondeo. Devuelve lo que pediste en cuanto se sabe que ya terminaste de pedirlo.
    pub fn oir(&mut self, texto: &str, asistente: &str, idioma: Idioma) -> Option<String> {
        let anterior = std::mem::replace(&mut self.texto, texto.to_string());
        // «Aura, abre la calculadora. Mi hermano…»: el oído puso el punto donde terminaste.
        if let Some(primera) = primera_oracion(texto).filter(|p| le_pide(sin_su_nombre(p, asistente), asistente, idioma)) {
            return Some(primera.to_string());
        }
        // Lo mismo dos veces seguidas: callaste, y la tele no llega a taparlo.
        if normalizar(&anterior) == normalizar(texto) && palabras(texto) > palabras(asistente) && !frase_incompleta(texto) {
            return Some(texto.to_string());
        }
        if let Some(c) = &self.completa {
            match cola(c, texto) {
                // Igual que antes, o ya con la voz de la tele detrás: era eso.
                Some(None) => return Some(c.clone()),
                Some(Some(p)) if !SIGUE.contains(&p.as_str()) && !cumple_aqui(texto, asistente) && !abierta(c, asistente) => return Some(c.clone()),
                // «Abre» vale con cualquier nombre detrás («abre Visual…» → «abre Visual Studio»): no se adivina dónde
                // termina. Si ya creció de más, va entero y el cerebro separa lo tuyo de la tele.
                _ if palabras(texto) >= palabras(c) + PALABRAS_DE_MAS => return Some(texto.to_string()),
                _ if cumple_aqui(texto, asistente) => return None,
                _ => {}
            }
        }
        self.completa = cumple_aqui(texto, asistente).then(|| texto.to_string());
        if self.completa.is_none() && solo_llama(texto, asistente, idioma) {
            self.sin_orden += 1;
            if self.sin_orden >= SONDEOS_SOLO_NOMBRE {
                return Some(asistente.to_string());
            }
        } else {
            self.sin_orden = 0;
        }
        None
    }

    /// En este sondeo ya no se oye su nombre: la tele tapó el resto. Vale lo que se había oído, si pedía algo.
    pub fn perdida(&self, asistente: &str, idioma: Idioma) -> Option<String> {
        le_pide(sin_su_nombre(&self.texto, asistente), asistente, idioma).then(|| self.texto.clone())
    }

    /// Lo último que se oyó, por si en la transcripción final se pierde su nombre.
    pub fn texto(&self) -> &str {
        &self.texto
    }
}

fn palabras(texto: &str) -> usize {
    texto.split_whitespace().count()
}

/// ¿Una orden que admite cualquier cosa detrás («abre…», «busca…»)?
fn abierta(orden: &str, asistente: &str) -> bool {
    cumple_aqui(&format!("{orden} zxq"), asistente)
}

/// La primera oración, si detrás ya hay otra.
fn primera_oracion(texto: &str) -> Option<&str> {
    texto.match_indices(['.', '?', '!']).map(|(i, _)| texto.split_at(i + 1)).find(|(_, resto)| resto.starts_with(' ')).map(|(p, _)| p)
}

fn cumple_aqui(texto: &str, asistente: &str) -> bool {
    matches!(intencion(texto, asistente), Some(Intencion::Local(_)))
}

/// Un saludo, una orden o una petición clara para ella (sin contar lo dudoso).
fn le_pide(resto: &str, asistente: &str, idioma: Idioma) -> bool {
    saluda(resto, asistente)
        || cumple_aqui(resto, asistente)
        || matches!(juzgar(resto, asistente, idioma, false, false), Juicio::Orden(_) | Juicio::Duda { pide: true, .. })
}

/// Lo que viene detrás de su nombre (el texto empieza por él).
fn sin_su_nombre<'a>(texto: &'a str, asistente: &str) -> &'a str {
    if pegado(&normalizar(asistente)) {
        return texto.trim_start().strip_prefix(asistente.trim()).unwrap_or(texto);
    }
    (0..palabras(asistente)).fold(texto, |r, _| r.trim_start().split_once(char::is_whitespace).map_or("", |(_, x)| x))
}

/// ¿Detrás de su nombre no hay nada que le pidas?
fn solo_llama(texto: &str, asistente: &str, idioma: Idioma) -> bool {
    let resto = sin_su_nombre(texto, asistente);
    resto.is_empty() || juzgar(resto, asistente, idioma, true, false) == Juicio::Charla
}

/// Si `texto` empieza por `orden`: la palabra que viene detrás (o ninguna).
fn cola(orden: &str, texto: &str) -> Option<Option<String>> {
    let (o, t) = (normalizar(orden), normalizar(texto));
    let resto = t.trim().strip_prefix(o.trim())?;
    (resto.is_empty() || resto.starts_with(' ')).then(|| resto.split_whitespace().next().map(String::from))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn las_partes_de_una_orden_larga_se_unen() {
        assert_eq!(unir("", "Abre Paint."), "Abre Paint.");
        assert_eq!(unir("Pásala al viernes.", "Y diles que vengan."), "Pásala al viernes, y diles que vengan.");
        assert_eq!(unir("Abre Paint.", "Dibuja un sol."), "Abre Paint. Dibuja un sol.");
        assert_eq!(unir("¿Qué hora es?", "Y pon música."), "¿Qué hora es? Y pon música.");
        assert_eq!(unir("打开记事本。", "写一封信。"), "打开记事本。写一封信。");
        assert_eq!(unir("메모장 열어 줘.", "그리고 써 줘."), "메모장 열어 줘. 그리고 써 줘.");
    }

    #[test]
    fn oye_su_nombre_en_mitad_de_la_tele() {
        let d = |t: &str| desde_su_nombre(t, "Aura", false);
        assert_eq!(d("y nos sentamos frente al fuego Aura, ¿qué hora es?").as_deref(), Some("Aura, ¿qué hora es?"));
        assert_eq!(d("volvió de la casa. Aura abre Paint").as_deref(), Some("Aura abre Paint"));
        assert_eq!(d("todo iba bien, oye Aura, pausa").as_deref(), Some("Aura, pausa"));
        assert_eq!(desde_su_nombre("所以我们走吧。小新打开画图", "小新", false).as_deref(), Some("小新打开画图"));
    }

    #[test]
    fn entiende_su_nombre_escrito_como_suena() {
        let c = |t: &str, sola: bool| con_su_nombre_bien(t, "Aura", Idioma::Es, sola);
        assert_eq!(c("Ahora.", true), "Aura.");
        assert_eq!(c("Ahora.", false), "Ahora.");
        assert_eq!(c("¿Ahora qué hora es?", true), "¿Aura qué hora es?");
        assert_eq!(c("Entre los árboles. Ahora abre la calculadora.", true), "Entre los árboles. Aura abre la calculadora.");
        // Contar algo sigue siendo contar algo, y otro nombre no se toca.
        for t in ["Ahora vivimos en otra casa.", "Y ahora abre la puerta despacio.", "La hora de salir."] {
            assert_eq!(c(t, true), t);
        }
        assert_eq!(con_su_nombre_bien("Ahora abre Paint", "Nova", Idioma::Es, true), "Ahora abre Paint");
    }

    #[test]
    fn se_sabe_cuando_terminaste_aunque_la_tele_siga() {
        // Medido con una película de fondo (herramientas/probar_tele.sh).
        let oir = |l: &mut Llamada, t: &str| l.oir(t, "Aura", Idioma::Es);
        let mut l = Llamada::default();
        assert_eq!(oir(&mut l, "Aura, ¿qué hora es?"), None);
        assert_eq!(oir(&mut l, "Aura, ¿qué hora es? Sentamos frente al fuego y es.").as_deref(), Some("Aura, ¿qué hora es?"));
        let mut l = Llamada::default();
        assert_eq!(oir(&mut l, "Aura necesito que me ayudes con"), None);
        assert_eq!(oir(&mut l, "Aura necesito que me ayudes con"), None, "quedó a medias: aún hablas");
        assert_eq!(oir(&mut l, "Aura necesito que me ayudes con una factura."), None);
        assert!(oir(&mut l, "Aura necesito que me ayudes con una factura.").is_some());
        let mut l = Llamada::default();
        assert_eq!(oir(&mut l, "Aura me escuchas."), None);
        assert_eq!(l.perdida("Aura", Idioma::Es).as_deref(), Some("Aura me escuchas."));
    }

    #[test]
    fn hablar_de_ella_no_es_llamarla() {
        for t in ["tenía el aura de un rey antiguo", "le dije a Aura que viniera", "y Aura dijo que no", "nadie quería hablar de eso"] {
            assert_eq!(desde_su_nombre(t, "Aura", false), None, "{t}");
        }
        // En la última palabra, aún no se sabe; si la voz paró ahí, sí te llaman.
        assert_eq!(desde_su_nombre("todo iba bien Aura", "Aura", false), None);
        assert_eq!(desde_su_nombre("todo iba bien Aura", "Aura", true).as_deref(), Some("Aura"));
    }

    #[test]
    fn una_frase_que_ya_es_para_ella_no_se_corta() {
        for t in ["Escribe hola, Aura, cómo estás", "Aura, abre Paint", "Oye, Aura, abre Paint"] {
            assert_eq!(recortar(t.into(), "Aura"), t);
        }
        assert_eq!(recortar("Seguía mirando por la ventana. Aura, abre Paint.".into(), "Aura"), "Aura, abre Paint.");
    }

    #[test]
    fn la_orden_termina_aunque_la_tele_siga() {
        let mut l = Llamada::default();
        assert_eq!(l.oir("Aura, abre la calculadora", "Aura", Idioma::Es), None);
        assert_eq!(l.oir("Aura, abre la calculadora. Mi hermano seguía", "Aura", Idioma::Es).as_deref(), Some("Aura, abre la calculadora."));
        let mut l = Llamada::default();
        assert_eq!(l.oir("Aura, sube el volumen", "Aura", Idioma::Es), None);
        assert_eq!(l.oir("Aura, sube el volumen mi hermano seguía", "Aura", Idioma::Es).as_deref(), Some("Aura, sube el volumen"));
    }

    #[test]
    fn el_nombre_de_un_programa_no_se_corta_a_medias() {
        let mut l = Llamada::default();
        assert_eq!(l.oir("Aura, abre Visual", "Aura", Idioma::Es), None);
        assert_eq!(l.oir("Aura, abre Visual Studio Code", "Aura", Idioma::Es), None);
        let todo = "Aura, abre Visual Studio Code mi hermano seguía mirando";
        assert_eq!(l.oir(todo, "Aura", Idioma::Es).as_deref(), Some(todo));
    }

    #[test]
    fn una_orden_que_sigue_no_se_corta() {
        let mut l = Llamada::default();
        assert_eq!(l.oir("Aura, abre Paint", "Aura", Idioma::Es), None);
        assert_eq!(l.oir("Aura, abre Paint y dibuja una casa", "Aura", Idioma::Es), None);
        assert_eq!(l.oir("Aura, abre Paint y dibuja una casa con jardín", "Aura", Idioma::Es), None);
    }

    #[test]
    fn llamarla_sin_pedir_nada_tambien_se_contesta() {
        let mut l = Llamada::default();
        assert_eq!(l.oir("Aura, mi hermano seguía mirando", "Aura", Idioma::Es), None);
        assert_eq!(l.oir("Aura, mi hermano seguía mirando por la ventana", "Aura", Idioma::Es).as_deref(), Some("Aura"));
    }
}

#[cfg(test)]
mod prueba_charla_larga {
    /// 20 s de charla del 26-12 que le cerraron el navegador; y una petición larga de verdad.
    #[test]
    fn la_charla_ajena_no_empieza_siendo_para_ella() {
        assert!(!super::es_tuya("no cierra esa ventana siempre conveni no es que ya es muy tarde para ir si uno no claro la hora buena", "Aura"));
        assert!(super::es_tuya("Vale, necesito que busques un vídeo de cocina y luego me hagas un resumen con los pasos", "Aura"));
    }
}
