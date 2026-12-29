//! Nombres de programas que el oído escribe como suenan en español: «abra Spain» y «cierra pain» son Paint, y el
//! «blog de notas» es el Bloc de notas. Paint solo se corrige justo detrás de abrir o cerrar: «viajo a Spain» se
//! queda igual. Los casos salen del registro de Aura (21 y 22-12) y de `herramientas/comparar_tres_oidos.py`.

use crate::Idioma;
use crate::llamada::como_se_dice;
use crate::locales::normalizar;

const VERBOS: &[&str] = &[
    "abre", "abras", "abra", "abreme", "abrir", "abres", "cierra", "cierres", "cierre", "cierrame", "cerrar", "cierras",
];
/// Cómo sale escrito «Paint» en español.
const PAINT: &[&str] = &["pain", "paine", "pains", "paints", "pein", "peint", "peyn", "pen", "pay", "pai", "spain", "spin", "peinte", "pin", "pint", "paim", "peim"];

/// Cómo sale escrito «Claude»: el 23-12 hizo falta pedirlo cuatro veces. Solo si no sigue otro nombre («Cloud Storage»).
const CLAUDE: &[&str] = &["cloud", "clock", "cloak", "clod", "clot", "klod", "klaud", "claud"];

/// «YouTube» partido en dos palabras inglesas («Abre you two», 26-12): en español no significan otra cosa.
const YOUTUBE: &[(&str, &str)] = &[("you", "two"), ("you", "to"), ("you", "too"), ("you", "tu"), ("you", "tube"), ("yu", "tu"), ("yu", "tub")];

/// «Dibuja un paisaje» se oye «Dibujan paisaje»: así ni se reconocía como dibujo y tardó 20 s (26-12). Solo al empezar.
fn dibuja_un(palabras: &mut Vec<String>) {
    let signo = |c: char| !c.is_alphanumeric();
    if palabras.len() < 2 || normalizar(&palabras[0]) != "dibujan" {
        return;
    }
    let sigue = normalizar(&palabras[1]);
    let articulo = matches!(sigue.as_str(), "un" | "una" | "unos" | "unas" | "el" | "la" | "los" | "las" | "me" | "en");
    palabras[0] = palabras[0].trim_end_matches(signo).trim_end_matches(['n', 'N']).to_string();
    if !articulo {
        palabras.insert(1, "un".into());
    }
}

fn junta_youtube(palabras: &mut Vec<String>) {
    let mut i = 0;
    while i + 1 < palabras.len() {
        let (a, b) = (normalizar(&palabras[i]), normalizar(&palabras[i + 1]));
        if YOUTUBE.contains(&(a.as_str(), b.as_str())) {
            let segunda = palabras.remove(i + 1);
            let cola: String = segunda.chars().skip_while(|c| c.is_alphanumeric()).collect();
            palabras[i] = format!("YouTube{cola}");
        }
        i += 1;
    }
}

/// Con letras latinas lo que el oído escribió en cirílico: Parakeet adivina el idioma por el sonido y, en órdenes cortas,
/// toma el croata, el esloveno o el lituano por ruso («Затвори се» por «Zatvori se»).
fn a_latinas(texto: &str) -> String {
    let mut s = String::with_capacity(texto.len());
    for c in texto.chars() {
        let latina = match c.to_lowercase().next().unwrap_or(c) {
            'а' => "a", 'б' => "b", 'в' => "v", 'г' | 'ґ' => "g", 'д' => "d", 'ђ' => "đ", 'е' | 'э' | 'є' | 'ё' => "e", 'ж' => "ž", 'з' => "z",
            'и' | 'і' | 'ы' => "i", 'й' | 'ј' => "j", 'ї' => "ji", 'к' => "k", 'л' => "l", 'љ' => "lj", 'м' => "m", 'н' => "n", 'њ' => "nj",
            'о' => "o", 'п' => "p", 'р' => "r", 'с' => "s", 'т' => "t", 'ћ' => "ć", 'у' => "u", 'ф' => "f", 'х' => "h", 'ц' => "c", 'ч' => "č",
            'џ' => "dž", 'ш' => "š", 'щ' => "šč", 'ъ' | 'ь' => "", 'ю' => "ju", 'я' => "ja",
            _ => {
                s.push(c);
                continue;
            }
        };
        if c.is_uppercase() { s.push_str(&latina.to_uppercase()) } else { s.push_str(latina) }
    }
    s
}

/// Hasta dónde puede diferir el sonido para abrir un programa del menú Inicio (hay muchos) o para tocar una ventana ya
/// abierta (hay pocas): de 0 (igual) a 1.
pub const ENTRE_PROGRAMAS: f32 = 0.25;
pub const ENTRE_VENTANAS: f32 = 0.4;

/// El nombre que más se parece por sonido a lo oído («payne» → «Paint»), en cualquier idioma y sin listas. `None` si
/// ninguno está cerca o si dos distintos quedan casi empatados: entonces decide la IA.
pub fn el_que_suena<'a>(oido: &str, nombres: impl IntoIterator<Item = &'a str>, tope: f32) -> Option<&'a str> {
    let oido: Vec<char> = como_se_dice(&normalizar(oido)).chars().collect();
    if oido.len() < 3 {
        return None;
    }
    let mut cerca: Vec<(f32, String, &str)> = nombres
        .into_iter()
        .filter_map(|n| {
            let suena = como_se_dice(&normalizar(n));
            let letras: Vec<char> = suena.chars().collect();
            let d = distancia(&oido, &letras) as f32 / oido.len().max(letras.len()) as f32;
            (letras.len() >= 3 && d <= tope).then_some((d, suena, n))
        })
        .collect();
    cerca.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (d, suena, nombre) = cerca.first()?;
    let empate = cerca.iter().any(|(otra, s, _)| s != suena && otra - d < 0.1);
    (!empate).then_some(*nombre)
}

/// Letras que hay que cambiar, poner o quitar para pasar de una palabra a la otra.
pub(crate) fn distancia(a: &[char], b: &[char]) -> usize {
    let mut fila: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut diagonal = std::mem::replace(&mut fila[0], i + 1);
        for (j, y) in b.iter().enumerate() {
            let cambia = diagonal + usize::from(x != y);
            diagonal = fila[j + 1];
            fila[j + 1] = cambia.min(diagonal + 1).min(fila[j] + 1);
        }
    }
    fila[b.len()]
}

pub fn corregir(texto: &str, idioma: Idioma) -> String {
    if crate::paquetes::paquete(idioma).is_some() {
        let texto = texto.replace("<unk>", "");
        let latino = !matches!(idioma, Idioma::Ru | Idioma::Uk | Idioma::Bg | Idioma::El);
        return if latino { a_latinas(&texto) } else { texto };
    }
    if idioma != Idioma::Es {
        return texto.to_string();
    }
    let mut salida: Vec<String> = Vec::new();
    let mut previas: Vec<String> = Vec::new();
    let mut dichas: Vec<String> = texto.split_whitespace().map(str::to_string).collect();
    dibuja_un(&mut dichas);
    junta_youtube(&mut dichas);
    let mut palabras = dichas.iter().map(String::as_str).peekable();
    while let Some(palabra) = palabras.next() {
        let n = normalizar(palabra);
        // El signo pegado («Paine.») se conserva.
        let cola: String = palabra.chars().rev().take_while(|c| !c.is_alphanumeric()).collect::<Vec<_>>().into_iter().rev().collect();
        // «abra, pain» y «cierra a Paint» también valen.
        let tras_verbo = match previas.last().map(String::as_str) {
            Some("a" | "el") => previas.iter().rev().nth(1),
            _ => previas.last(),
        }
        .is_some_and(|p| VERBOS.contains(&p.as_str()));
        let dos = previas.last().map(String::as_str) == Some("de") && previas.iter().rev().nth(1).map(String::as_str) == Some("blog");
        if tras_verbo && PAINT.contains(&n.as_str()) {
            salida.push(format!("Paint{cola}"));
        } else if tras_verbo && CLAUDE.contains(&n.as_str()) && (!cola.is_empty() || palabras.peek().is_none_or(|p| normalizar(p) == "por")) {
            salida.push(format!("Claude{cola}"));
        } else {
            if dos && n == "notas" {
                let i = salida.len() - 2;
                salida[i] = "Bloc".into();
            }
            salida.push(palabra.to_string());
        }
        previas.push(n);
    }
    salida.join(" ")
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn un_programa_por_como_suena() {
        let hay = ["Paint", "Word", "Excel", "WhatsApp", "Spotify", "Calculadora", "Google Chrome", "Panel de control", "Fotos", "Photoshop"];
        let abre = |t: &str| el_que_suena(t, hay, ENTRE_PROGRAMAS);
        // «Oye, Abre Payne» tardó 5,6 s en la IA (22-12).
        assert_eq!(abre("payne"), Some("Paint"));
        assert_eq!(abre("guatsap"), None);
        assert_eq!(abre("wasap"), Some("WhatsApp"));
        assert_eq!(abre("espotifai"), Some("Spotify"));
        assert_eq!(abre("spotifi"), Some("Spotify"));
        assert_eq!(abre("calculadoda"), Some("Calculadora"));
        for nada in ["la puerta", "pan", "el expediente", "carta", "", "ab"] {
            assert_eq!(abre(nada), None, "{nada}");
        }
        // «Sierra Pay» con Paint abierto: 16 s en la IA.
        assert_eq!(el_que_suena("pay", ["Paint", "Explorador de archivos", "Google Chrome"], ENTRE_VENTANAS), Some("Paint"));
        // Dos que suenan casi igual: no se adivina.
        assert_eq!(el_que_suena("ward", ["Word", "Warp"], ENTRE_VENTANAS), None);
    }

    #[test]
    fn paint_y_el_bloc_como_suenan() {
        let c = |t: &str| corregir(t, Idioma::Es);
        assert_eq!(c("Necesito que abra Spain."), "Necesito que abra Paint.");
        assert_eq!(c("vale bórralo cierra pain"), "vale bórralo cierra Paint");
        assert_eq!(c("Oye, necesito que abras, pai."), "Oye, necesito que abras, Paint.");
        assert_eq!(c("Cierra el blog de notas y no guardes nada."), "Cierra el Bloc de notas y no guardes nada.");
        for igual in ["Busca hoteles en Spain.", "Abre YouTube", "escribe en mi blog de viajes", "Abre el pan", "dibuja un pen"] {
            assert_eq!(c(igual), igual);
        }
        assert_eq!(c("Abre Clock, por favor."), "Abre Claude, por favor.");
        assert_eq!(c("Abre cloud."), "Abre Claude.");
        assert_eq!(c("Abre Cloud Storage"), "Abre Cloud Storage");
        assert_eq!(corregir("open Spain", Idioma::En), "open Spain");
    }

    /// Lo que oyó el 26-12 y acabó en la IA (3 a 20 s) pudiendo cumplirse aquí.
    #[test]
    fn lo_mal_oido_del_26_12() {
        let c = |t: &str| corregir(t, Idioma::Es);
        assert_eq!(c("Abre pin."), "Abre Paint.");
        assert_eq!(c("Abre you two."), "Abre YouTube.");
        assert_eq!(c("Abre you tube y busca salsa"), "Abre YouTube y busca salsa");
        assert_eq!(c("Dibujan paisaje nocturno."), "Dibuja un paisaje nocturno.");
        assert_eq!(c("Dibujan una casa."), "Dibuja una casa.");
        for igual in ["Mis hijos dibujan paisajes.", "Cambia el pin de la tarjeta", "Dibujan", ""] {
            assert_eq!(c(igual), igual);
        }
        assert!(crate::dibujo::es_dibujo(&c("Dibujan paisaje nocturno.")));
        assert!(crate::atencion::parece_orden(&c("Dibujan paisaje nocturno."), "Aura"));
    }
}
