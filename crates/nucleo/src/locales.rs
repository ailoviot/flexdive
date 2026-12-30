//! Órdenes que se cumplen al instante, en el propio PC, sin gastar la IA.
//! Se entienden en los 11 idiomas a la vez (no hace falta saber cuál se habla). El verbo puede ir delante
//! («abre Paint», «apri Paint», «打开记事本»), detrás («Paint खोलो», «メモ帳を開いて», «메모장 열어», «YouTube öffnen»)
//! o alrededor del nombre («mach YouTube auf»); en chino y japonés no hay espacios entre palabras.

pub(crate) mod paquete;

use crate::gestos::{self, Gesto};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccionLocal {
    /// Abre una web, un programa o una búsqueda (`objetivo` es la dirección o el comando; `nombre`, lo que se ve).
    Abrir { objetivo: String, nombre: String },
    /// Abre el programa del menú Inicio que se llame así (cualquiera que tengas instalado). Si no hay ninguno,
    /// la orden la decide el cerebro.
    AbrirPrograma { nombre: String },
    /// Pone ya el primer vídeo de YouTube que encaje con `consulta` (sin la IA). Si no se puede, decide el cerebro.
    ReproducirYouTube { consulta: String },
    /// Trae al frente la ventana que se llame así («ve a Paint», «muéstrame WhatsApp»). Si no hay ninguna abierta,
    /// hace `abrir` (si lo hay); si tampoco, decide el cerebro.
    Mostrar { nombre: String, abrir: Option<Box<AccionLocal>> },
    /// Cierra las ventanas que se llamen así («cierra el WhatsApp»); `nombre` vacío = la ventana de delante.
    /// Si no hay ninguna, decide el cerebro.
    Cerrar { nombre: String },
    /// Como `Cerrar`, y si pregunta por los cambios pulsa «No guardar» («cierra Paint y no guardes nada»).
    /// Si no aparece ningún botón conocido, decide el cerebro.
    CerrarSinGuardar { nombre: String },
    /// Varias órdenes seguidas («cierra WhatsApp y abre mi correo»), todas sin la IA y en orden.
    Serie(Vec<AccionLocal>),
    /// Quita lo que suena («cierra esa canción», «quita ese video»): cierra la pestaña del vídeo o, si suena en un
    /// programa (Spotify), lo pausa.
    QuitarLoQueSuena,
    /// Bajar la página, pestañas, volver, pulsar algo por su nombre… (ver `gestos`). Si no se puede o es dudoso, decide
    /// el cerebro.
    Pantalla(Gesto),
    Pausar,
    Reanudar,
    Siguiente,
    Anterior,
    SubirVolumen,
    BajarVolumen,
    Silenciar,
}

impl AccionLocal {
    /// Pausar, seguir, cambiar de canción o de volumen: lo único que se acepta sin el nombre mientras suena algo.
    pub fn es_de_medios(&self) -> bool {
        matches!(
            self,
            AccionLocal::Pausar
                | AccionLocal::Reanudar
                | AccionLocal::Siguiente
                | AccionLocal::Anterior
                | AccionLocal::SubirVolumen
                | AccionLocal::BajarVolumen
                | AccionLocal::Silenciar
                | AccionLocal::QuitarLoQueSuena
        )
    }
}

/// ¿Letra china, japonesa o coreana? Esas escrituras pegan las palabras (o las partículas) sin espacios.
pub(crate) fn es_cjk(c: char) -> bool {
    matches!(
        c as u32,
        0x1100..=0x11FF
            | 0x3005..=0x3007
            | 0x3040..=0x30FF
            | 0x3130..=0x318F
            | 0x31F0..=0x31FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xAC00..=0xD7AF
            | 0xF900..=0xFAFF
            | 0xFF66..=0xFF9F
            | 0x20000..=0x2FFFF
    )
}

/// ¿Termina en una letra china, japonesa o coreana? Entonces lo que sigue puede ir pegado («打开» + «记事本»).
pub(crate) fn pegado(s: &str) -> bool {
    s.chars().next_back().is_some_and(es_cjk)
}

/// Quita tildes, signos y mayúsculas para comparar frases dichas de mil maneras.
/// También: «ß» → «ss», «ñ» → «n», letras de ancho completo → normales; el devanagari se queda entero (sus vocales
/// y viramas no son «alfanuméricos»), sin nukta ni chandrabindu, y el danda (।) cuenta como punto; y entre lo
/// latino y lo chino, japonés o coreano va un espacio («YouTubeを開いて» → «youtube を開いて»).
pub fn normalizar(texto: &str) -> String {
    /// Escribe una letra; entre lo latino y lo chino, japonés o coreano deja un espacio.
    fn letra(s: &mut String, previa: &mut Option<bool>, c: char) {
        let cjk = es_cjk(c);
        if previa.is_some_and(|p| p != cjk) {
            s.push(' ');
        }
        s.push(c);
        *previa = Some(cjk);
    }
    let mut s = String::with_capacity(texto.len());
    // Si lo último escrito es una letra: ¿es china, japonesa o coreana?
    let mut previa: Option<bool> = None;
    for c in texto.to_lowercase().chars() {
        // Ancho completo (０-９, ａ-ｚ) → normal.
        let c = match c as u32 {
            0xFF10..=0xFF19 | 0xFF41..=0xFF5A => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            _ => c,
        };
        let cambio: &str = match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => "a",
            'é' | 'è' | 'ê' | 'ë' => "e",
            'í' | 'ì' | 'î' | 'ï' => "i",
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => "o",
            'ú' | 'ù' | 'û' | 'ü' => "u",
            'ç' => "c",
            'ñ' => "n",
            'ß' => "ss",
            'œ' => "oe",
            // Los demás idiomas europeos, el griego y el ruso; las tildes sueltas, fuera.
            'ą' | 'ă' | 'ā' | 'å' => "a",
            'ć' | 'č' | 'ċ' => "c",
            'ď' | 'đ' => "d",
            'ę' | 'ě' | 'ē' | 'ė' => "e",
            'ğ' | 'ģ' | 'ġ' => "g",
            'ħ' => "h",
            'ī' | 'į' => "i",
            'ķ' => "k",
            'ł' | 'ľ' | 'ĺ' | 'ļ' => "l",
            'ń' | 'ň' | 'ņ' => "n",
            'ő' | 'ø' | 'ō' => "o",
            'ŕ' | 'ř' => "r",
            'ś' | 'š' | 'ş' | 'ș' => "s",
            'ť' | 'ţ' | 'ț' => "t",
            'ű' | 'ů' | 'ū' | 'ų' => "u",
            'ý' | 'ÿ' => "y",
            'ź' | 'ž' | 'ż' => "z",
            'æ' => "ae",
            'ά' => "α",
            'έ' => "ε",
            'ή' => "η",
            'ί' | 'ϊ' | 'ΐ' => "ι",
            'ό' => "ο",
            'ύ' | 'ϋ' | 'ΰ' => "υ",
            'ώ' => "ω",
            'ς' => "σ",
            'ё' => "е",
            '\u{0300}'..='\u{036F}' => "",
            // Árabe: sin vocales escritas ni alargamientos, y una sola forma de cada letra que se escribe de varias.
            '\u{0640}' | '\u{064B}'..='\u{065F}' | '\u{0670}' => "",
            'أ' | 'إ' | 'آ' | 'ٱ' => "ا",
            'ى' => "ي",
            'ة' => "ه",
            // Devanagari: nukta, ZWNJ y ZWJ fuera; chandrabindu = anusvara; las letras con nukta, sin ella.
            '\u{093C}' | '\u{200C}' | '\u{200D}' => "",
            '\u{0901}' => "\u{0902}",
            '\u{0958}' => "\u{0915}",
            '\u{0959}' => "\u{0916}",
            '\u{095A}' => "\u{0917}",
            '\u{095B}' => "\u{091C}",
            '\u{095C}' => "\u{0921}",
            '\u{095D}' => "\u{0922}",
            '\u{095E}' => "\u{092B}",
            '\u{095F}' => "\u{092F}",
            '\u{0964}' | '\u{0965}' => " ",
            c if c.is_alphanumeric() || ('\u{0900}'..='\u{097F}').contains(&c) => {
                letra(&mut s, &mut previa, c);
                continue;
            }
            _ => " ",
        };
        for c in cambio.chars() {
            if c == ' ' {
                s.push(' ');
                previa = None;
            } else {
                letra(&mut s, &mut previa, c);
            }
        }
    }
    let s = s.split_whitespace().map(como_se_escribe).collect::<Vec<_>>().join(" ");
    // «Cierra» partido en dos, como lo escribe el oído rápido: «si erra al video».
    let mut s = format!(" {s} ").replace(" si erra ", " cierra ");
    // Al empezar la frase y antes de un artículo, «si era» también es «cierra» («si era la ventana de configuración»);
    // en medio de una frase es lo que dice («si era necesario»).
    for articulo in ["la", "el", "los", "las", "esa", "ese", "eso", "esta", "este", "mi", "tu", "al"] {
        let partido = format!(" si era {articulo} ");
        if s.starts_with(&partido) {
            s = format!(" cierra {articulo} {}", &s[partido.len()..]);
            break;
        }
    }
    s.trim().to_string()
}

/// Palabras que el oído rápido (Omnilingual) escribe como suenan: se leen como la palabra de verdad (21-12).
const COMO_SUENA: &[(&str, &str)] =
    &[("youtub", "youtube"), ("yutub", "youtube"), ("qe", "que"), ("siera", "cierra"), ("hsiera", "cierra")];

fn como_se_escribe(p: &str) -> &str {
    COMO_SUENA.iter().find(|(oido, _)| *oido == p).map_or(p, |(_, bien)| bien)
}

/// Lo que se puede hacer sin la IA: entero, o adelantando el primer paso mientras el cerebro sigue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Intencion {
    Local(AccionLocal),
    Adelanto { accion: AccionLocal, resto: String },
}

/// Cómo suena un nombre, sin importar el alfabeto ni la ortografía: «Aura», «Аура» y «Άουρα» dan lo mismo.
pub(crate) fn como_suena(p: &str) -> String {
    let mut s = String::new();
    for c in p.chars() {
        s.push_str(match c {
            'а' | 'α' => "a", 'б' | 'β' => "b", 'в' | 'w' => "v", 'г' | 'ґ' | 'γ' => "g", 'д' | 'δ' => "d", 'е' | 'э' | 'є' | 'ε' => "e",
            'ж' => "zh", 'з' | 'ζ' => "z", 'и' | 'й' | 'і' | 'ї' | 'ы' | 'y' | 'ι' | 'η' => "i", 'к' | 'c' | 'q' | 'κ' => "k", 'л' | 'λ' => "l",
            'м' | 'μ' => "m", 'н' | 'ν' => "n", 'о' | 'ο' | 'ω' => "o", 'п' | 'π' => "p", 'р' | 'ρ' => "r", 'с' | 'σ' => "s",
            'т' | 'τ' => "t", 'у' | 'υ' => "u", 'ф' | 'φ' => "f", 'х' | 'χ' => "h", 'ц' => "ts", 'ч' => "ch", 'ш' | 'щ' => "sh",
            'ю' => "iu", 'я' => "ia", 'ъ' | 'ь' => "", 'x' | 'ξ' => "ks", 'θ' => "t", 'ψ' => "ps",
            'ا' => "a", 'ب' | 'پ' => "b", 'ت' | 'ث' | 'ط' => "t", 'ج' => "j", 'ح' | 'خ' | 'ه' => "h", 'د' | 'ذ' | 'ض' => "d",
            'ر' => "r", 'ز' | 'ظ' => "z", 'س' | 'ص' => "s", 'ش' => "sh", 'غ' => "g", 'ف' | 'ڤ' => "f", 'ق' | 'ك' => "k", 'ل' => "l",
            'م' => "m", 'ن' => "n", 'و' => "u", 'ي' => "i", 'ع' | 'ء' => "",
            otra => {
                s.push(otra);
                continue;
            }
        });
    }
    let mut s = s.replace("dzh", "j").replace("ph", "f").replace("ou", "u").replace("ntz", "j");
    // «anna» → «ana».
    let mut previa = None;
    s.retain(|c| previa.replace(c) != Some(c));
    s
}

/// La frase (ya normalizada) con el nombre del asistente escrito como en la configuración: el oído lo escribe en el
/// alfabeto que oye («Аура, открой…»).
pub(crate) fn con_su_nombre(n: String, nombre: &str) -> String {
    let del_otro_alfabeto = |t: &str| t.chars().any(|c| matches!(c as u32, 0x0370..=0x052F | 0x0600..=0x06FF));
    if nombre.is_empty() || del_otro_alfabeto(&n) == del_otro_alfabeto(nombre) {
        return n;
    }
    let arabe = n.chars().chain(nombre.chars()).any(|c| ('\u{0600}'..='\u{06FF}').contains(&c));
    // El árabe no tiene «o», «e», «p» ni «v»: «Nova» se escribe «نوفا».
    let como_suena = |p: &str| if arabe { como_suena(p).replace('o', "u").replace('e', "i").replace('p', "b").replace('v', "f") } else { como_suena(p) };
    let suena = como_suena(nombre);
    n.split(' ').map(|p| if del_otro_alfabeto(p) != del_otro_alfabeto(nombre) && como_suena(p) == suena { nombre } else { p }).collect::<Vec<_>>().join(" ")
}

/// Webs que se abren al nombrarlas (con sus nombres en cada idioma).
const WEBS: &[(&[&str], &str, &str)] = &[
    (&["youtube", "यूट्यूब", "ユーチューブ", "油管", "유튜브"], "YouTube", "https://www.youtube.com"),
    (&["google", "गूगल", "グーグル", "谷歌", "구글"], "Google", "https://www.google.com"),
    (
        &[
            "gmail", "correo", "mi correo", "el correo", "email", "mail", "posta", "posta elettronica", "e mail", "जीमेल", "ईमेल",
            "मेल", "メール", "邮箱", "邮件", "谷歌邮箱", "지메일", "메일", "이메일",
        ],
        "Gmail",
        "https://mail.google.com",
    ),
    (
        &[
            "google maps", "maps", "mapas", "el mapa", "mappe", "google mappe", "karten", "google karten", "मैप्स", "गूगल मैप्स",
            "नक्शा", "マップ", "グーグルマップ", "地図", "地图", "谷歌地图", "지도", "구글 지도", "구글 맵",
        ],
        "Google Maps",
        "https://www.google.com/maps",
    ),
    (&["whatsapp", "whatsapp web", "व्हाट्सएप", "व्हाट्सऐप", "ワッツアップ", "왓츠앱"], "WhatsApp", "https://web.whatsapp.com"),
    (&["netflix", "नेटफ्लिक्स", "ネットフリックス", "ネトフリ", "网飞", "奈飞", "넷플릭스"], "Netflix", "https://www.netflix.com"),
    (&["spotify", "स्पॉटिफाई", "スポティファイ", "스포티파이"], "Spotify", "https://open.spotify.com"),
    (&["facebook", "फेसबुक", "フェイスブック", "脸书", "페이스북"], "Facebook", "https://www.facebook.com"),
    (&["instagram", "इंस्टाग्राम", "インスタグラム", "インスタ", "인스타그램", "인스타"], "Instagram", "https://www.instagram.com"),
    (&["x", "twitter", "ツイッター", "推特", "트위터"], "X", "https://x.com"),
    (&["tiktok", "टिकटॉक", "ティックトック", "틱톡"], "TikTok", "https://www.tiktok.com"),
    (&["chatgpt"], "ChatGPT", "https://chatgpt.com"),
    (&["outlook", "hotmail"], "Outlook", "https://outlook.live.com"),
    (&["drive", "google drive", "グーグルドライブ", "구글 드라이브"], "Google Drive", "https://drive.google.com"),
    (
        &[
            "calendario", "google calendar", "calendar", "agenda", "kalender", "google kalender", "कैलेंडर", "カレンダー", "日历",
            "谷歌日历", "캘린더", "달력",
        ],
        "Google Calendar",
        "https://calendar.google.com",
    ),
    (&["amazon", "अमेजन", "アマゾン", "亚马逊", "아마존"], "Amazon", "https://www.amazon.com"),
    (&["mercado libre", "mercadolibre"], "Mercado Libre", "https://www.mercadolibre.com.co"),
    (&["wikipedia", "विकिपीडिया", "ウィキペディア", "维基百科", "위키백과", "위키피디아"], "Wikipedia", "https://www.wikipedia.org"),
    (&["linkedin"], "LinkedIn", "https://www.linkedin.com"),
    (&["github"], "GitHub", "https://github.com"),
];

/// Programas de Windows que se abren al nombrarlos (con sus nombres en cada idioma).
const PROGRAMAS: &[(&[&str], &str, &str)] = &[
    (
        &[
            "calculadora", "calculator", "calculatrice", "calcolatrice", "rechner", "taschenrechner", "कैलकुलेटर", "電卓", "計算機",
            "计算器", "計算器", "계산기",
        ],
        "Calculadora",
        "calc",
    ),
    (
        &["bloc de notas", "notepad", "notas", "bloco de notas", "blocco note", "editor", "नोटपैड", "メモ帳", "记事本", "記事本", "메모장"],
        "Bloc de notas",
        "notepad",
    ),
    (&["paint", "पेंट", "ペイント", "画图", "그림판"], "Paint", "Paint"),
    (
        &[
            "explorador", "explorador de archivos", "archivos", "mis archivos", "file explorer", "explorer", "esplora file",
            "esplora risorse", "datei explorer", "फाइल एक्सप्लोरर", "エクスプローラー", "エクスプローラ", "文件资源管理器", "资源管理器",
            "文件管理器", "파일 탐색기", "탐색기",
        ],
        "Explorador",
        "explorer",
    ),
    (
        &[
            "configuracion", "configuracion de windows", "ajustes", "ajustes de windows", "settings", "windows settings",
            "parametres", "impostazioni", "einstellungen", "सेटिंग्स", "設定", "设置", "설정",
        ],
        "Configuración",
        "ms-settings:",
    ),
    (&["word", "वर्ड", "ワード", "워드"], "Word", "winword"),
    (&["excel", "एक्सेल", "エクセル", "엑셀"], "Excel", "excel"),
    (&["powerpoint", "पावरपॉइंट", "パワーポイント", "パワポ", "파워포인트"], "PowerPoint", "powerpnt"),
    (&["terminal", "consola", "terminale", "टर्मिनल", "ターミナル", "终端", "터미널"], "Terminal", "wt"),
    (
        &[
            "chrome", "google chrome", "navegador", "el navegador", "browser", "क्रोम", "ब्राउजर", "クローム", "ブラウザ", "谷歌浏览器",
            "浏览器", "크롬", "브라우저",
        ],
        "Chrome",
        "chrome",
    ),
    (&["edge", "microsoft edge", "एज", "エッジ", "엣지"], "Edge", "msedge"),
];

/// Sitios donde se puede buscar con una dirección.
const BUSCADORES: &[(&[&str], &str, &str)] = &[
    (&["youtube"], "YouTube", "https://www.youtube.com/results?search_query="),
    (&["google"], "Google", "https://www.google.com/search?q="),
    (&["google maps", "maps", "mapas", "el mapa"], "Google Maps", "https://www.google.com/maps/search/"),
    (&["wikipedia"], "Wikipedia", "https://es.wikipedia.org/w/index.php?search="),
    (&["amazon"], "Amazon", "https://www.amazon.com/s?k="),
    (&["mercado libre", "mercadolibre"], "Mercado Libre", "https://listado.mercadolibre.com.co/"),
    (&["spotify"], "Spotify", "https://open.spotify.com/search/"),
];

const ARTICULOS: &[&str] = &[
    "el ", "la ", "los ", "las ", "mi ", "the ", "le ", "o ", "a ", "il ", "lo ", "l ", "gli ", "der ", "die ", "das ", "den ",
    "dem ", "mein ", "meine ", "meinen ",
];

fn sin_articulo(s: &str) -> &str {
    for a in ARTICULOS {
        if let Some(r) = s.strip_prefix(a) {
            return r;
        }
    }
    s
}

/// Partículas que quedan pegadas al nombre: «YouTubeを», «메모장을», «यूट्यूब को», «把微信».
fn sin_particulas(nombre: &str) -> &str {
    const ANTES: &[&str] = &["把", "将"];
    const DESPUES: &[&str] = &["を", "に", "へ", "は", "が", "을", "를", "은", "는", " को"];
    let mut n = nombre.trim();
    if let Some(r) = ANTES.iter().find_map(|p| n.strip_prefix(p)).map(str::trim) {
        n = r;
    }
    if let Some(r) = DESPUES.iter().find_map(|p| n.strip_suffix(p)).map(str::trim).filter(|r| !r.is_empty()) {
        n = r;
    }
    n
}

fn buscar_en<'a>(tabla: &'a [(&'a [&'a str], &'a str, &'a str)], nombre: &str) -> Option<(&'a str, &'a str)> {
    let n = sin_articulo(nombre.trim());
    tabla.iter().find(|(alias, _, _)| alias.contains(&n) || alias.contains(&nombre.trim())).map(|(_, v, o)| (*v, *o))
}

fn codificar(consulta: &str) -> String {
    consulta
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            b' ' => "+".to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn busqueda(sitio: &str, consulta: &str) -> Option<AccionLocal> {
    let consulta = consulta.trim();
    if consulta.is_empty() {
        return None;
    }
    let (nombre, base) = buscar_en(BUSCADORES, sitio)?;
    Some(AccionLocal::Abrir { objetivo: format!("{base}{}", codificar(consulta)), nombre: format!("«{consulta}» en {nombre}") })
}

/// "busca X en youtube", "busca en youtube X", "search X on youtube", "cerca X su youtube", "suche nach X auf youtube".
fn reconocer_busqueda(n: &str) -> Option<AccionLocal> {
    const VERBOS: &[&str] = &[
        "busca ", "buscame ", "buscar ", "search for ", "search ", "procura ", "pesquisa ", "cherche ", "cercami ", "cerca ",
        "suche nach ", "such nach ", "suche ", "such ",
    ];
    for verbo in VERBOS {
        let Some(resto) = n.strip_prefix(verbo) else { continue };
        for union in [" en ", " on ", " no ", " na ", " sur ", " su ", " auf ", " bei ", " in "] {
            if let Some((consulta, sitio)) = resto.rsplit_once(union) {
                if let Some(a) = busqueda(sitio, consulta) {
                    return Some(a);
                }
            }
            if let Some(tras) = resto.strip_prefix(union.trim_start()) {
                if let Some((sitio, consulta)) = tras.split_once(' ') {
                    if let Some(a) = busqueda(sitio, consulta) {
                        return Some(a);
                    }
                }
            }
        }
    }
    None
}

/// Lo que se dice antes de pedir algo en YouTube: «abre YouTube y …», «entra a YouTube y …».
const ENTRAR_A_YOUTUBE: &[&str] = &[
    "abre youtube y ", "abras youtube y ", "abra youtube y ", "abreme youtube y ", "entra a youtube y ", "entres a youtube y ",
    "ve a youtube y ", "vayas a youtube y ", "en youtube ", "open youtube and ", "go to youtube and ", "apri youtube e ",
    "offne youtube und ",
];

const VERBOS_REPRODUCIR: &[&str] = &[
    "me reproduzcas ", "reproduzcas ", "me reproduces ", "reproduceme ", "reproduce ", "me pongas ", "pongas ", "ponme ",
    "pon ", "me pones ", "quiero ver ", "quiero escuchar ", "muestrame ", "busca y pon ", "busques y pongas ", "play ",
    "toca ", "coloca ", "joue ", "mets ", "mettimi ", "metti ", "riproduci ", "spiel mir ", "spiele ", "spiel ",
];

/// Lo que sigue a «abre YouTube y …». Lo de antes de «YouTube y» cuenta como entrar aunque el oído lo escriba
/// mal («ahora, YouTube y reproduzcas…», 21-12), si son pocas palabras.
fn tras_entrar_a_youtube(n: &str) -> Option<&str> {
    if let Some(r) = ENTRAR_A_YOUTUBE.iter().find_map(|e| n.strip_prefix(e)) {
        return Some(r);
    }
    ["youtube y ", "youtube and ", "youtube e ", "youtube und "]
        .iter()
        .find_map(|u| n.split_once(u))
        .filter(|(antes, _)| antes.split_whitespace().count() <= 3)
        .map(|(_, despues)| despues)
}

/// "pon X en youtube", "abre youtube y reproduceme X": se pone ya el primer vídeo, sin la IA.
fn reconocer_reproducir(n: &str) -> Option<Intencion> {
    let n = tras_entrar_a_youtube(n).map(|r| format!("{r} en youtube")).unwrap_or_else(|| n.to_string());
    for verbo in VERBOS_REPRODUCIR {
        let Some(resto) = n.strip_prefix(verbo) else { continue };
        for cola in [
            " en youtube en youtube", " en youtube", " de youtube", " on youtube", " no youtube", " sur youtube", " su youtube",
            " auf youtube",
        ] {
            if let Some(consulta) = resto.strip_suffix(cola) {
                // "una canción de diciembre" se busca como "cancion de diciembre".
                let consulta = ["una ", "un ", "alguna ", "algun ", "algo de ", "a ", "el video de ", "un video de ", "el "]
                    .iter()
                    .find_map(|a| consulta.trim().strip_prefix(a))
                    .unwrap_or(consulta.trim())
                    .trim();
                if consulta.is_empty() {
                    return None;
                }
                return Some(Intencion::Local(AccionLocal::ReproducirYouTube { consulta: consulta.to_string() }));
            }
        }
    }
    None
}

/// Uniones tras las que hay otra orden: «pausa el video y abre Spotify» ya no es solo pausar.
const OTRA_ORDEN: &[&str] =
    &[" y ", " and ", " luego ", " despues ", " e ", " et ", " und ", " poi ", " और ", " फिर ", "然后", " 그리고 ", " そして ", " それから "];

/// ¿«resto» es lo que suena? Con el verbo delante, lo que suena va al principio («pausa el video de YouTube»);
/// con el verbo detrás, al final («यूट्यूब का वीडियो रोको», «YouTubeの動画を止めて»).
fn es_lo_que_suena(resto: &str, verbo_delante: bool) -> bool {
    const QUE: &[&str] = &[
        "el video", "el podcast", "la musica", "la cancion", "eso", "youtube", "el youtube", "el audio", "la reproduccion",
        "el sonido", "lo que suena", "la radio", "spotify", "el reproductor", "the video", "the music", "the song", "o video",
        "a musica", "la video", "la musique", "il video", "la canzone", "il podcast", "l audio", "la riproduzione", "il brano",
        "das video", "die musik", "den song", "das lied", "den podcast", "die wiedergabe", "den titel", "गाना", "वीडियो",
        "म्यूजिक", "संगीत", "पॉडकास्ट", "यूट्यूब", "इसे", "音楽", "動画", "曲", "ビデオ", "再生", "ポッドキャスト", "これ", "音乐",
        "视频", "歌", "这首歌", "播放", "播客", "音樂", "視頻", "影片", "음악", "노래", "영상", "동영상", "비디오", "재생", "팟캐스트",
        "유튜브",
    ];
    QUE.iter().any(|q| {
        resto == *q
            || if verbo_delante {
                resto.starts_with(&format!("{q} ")) || (pegado(q) && resto.starts_with(q))
            } else {
                resto.ends_with(&format!(" {q}")) || (pegado(q) && resto.ends_with(q))
            }
    })
}

/// "deten el podcast", "pausa el video", "continua la musica", "暂停音乐", "गाना रोको", "音楽を止めて": los controles
/// de lo que suena, sin la IA.
fn reconocer_medios(n: &str) -> Option<AccionLocal> {
    const PAUSAR: &[&str] = &[
        "pausa", "pausar", "pausalo", "pausala", "pausame", "para", "paralo", "parala", "parame", "deten", "detener", "detenlo",
        "detenla", "detengas", "pares", "pauses", "frena", "congela", "stop", "pause", "arrete", "metti in pausa", "ferma",
        "stoppa", "pausiere", "stoppe", "stopp", "暂停", "停止", "暫停",
    ];
    const SEGUIR: &[&str] = &[
        "continua", "continuar", "reanuda", "reanudar", "sigue", "seguir", "dale play a", "dale play al", "resume", "reprends",
        "riprendi", "fai ripartire", "继续", "接着放", "繼續",
    ];
    const PAUSAR_DETRAS: &[&str] = &[
        " pausieren", " stoppen", " anhalten", " रोको", " रोक दो", " रोकिए", " पॉज करो", " पॉज कर दो", " पॉज", "一時停止して",
        "一時停止", "止めて", "とめて", "停止して", "ストップして", "일시정지해", "일시 정지해", "일시정지", "멈춰", "정지해", "정지",
    ];
    const SEGUIR_DETRAS: &[&str] = &[
        " fortsetzen", " weiterspielen", " abspielen", " फिर से चलाओ", " चलाओ", " चालू करो", " जारी रखो", " प्ले करो", "再開して",
        "再生して", "続けて", "다시 재생해", "재생해", "다시 틀어", "틀어",
    ];
    let hay_mas = |resto: &str| OTRA_ORDEN.iter().any(|u| resto.contains(u));
    for (delante, detras, accion) in [(PAUSAR, PAUSAR_DETRAS, AccionLocal::Pausar), (SEGUIR, SEGUIR_DETRAS, AccionLocal::Reanudar)] {
        for v in delante {
            let Some(r) = n.strip_prefix(v) else { continue };
            // En chino lo que suena va pegado («暂停音乐»); en los demás, tras un espacio.
            let resto = if pegado(v) { r.trim_start() } else if let Some(r) = r.strip_prefix(' ') { r } else { continue };
            // «pausa el video y abre Spotify»: hay más que hacer, lo decide el cerebro.
            if hay_mas(resto) {
                return None;
            }
            // «el video de youtube», «el podcast que está sonando»: basta con que empiece por lo que suena.
            if es_lo_que_suena(resto, true) {
                return Some(accion.clone());
            }
        }
        for v in detras {
            let Some(r) = n.strip_suffix(v) else { continue };
            let resto = sin_particulas(r);
            if resto.is_empty() {
                continue;
            }
            if hay_mas(resto) {
                return None;
            }
            if es_lo_que_suena(resto, false) {
                return Some(accion.clone());
            }
        }
    }
    None
}

/// Cómo va un verbo: delante del nombre («abre Paint», «打开记事本»), detrás («Paint खोलो», «メモ帳を開いて»,
/// «메모장 열어», «YouTube öffnen») o alrededor («mach YouTube auf»). Todo ya normalizado.
struct Verbos {
    delante: &'static [&'static str],
    detras: &'static [&'static str],
    alrededor: &'static [(&'static str, &'static str)],
}

impl Verbos {
    /// Los nombres que quedan al quitar el verbo, en cada forma en que encaja (con su artículo, sin partículas).
    fn nombres<'a>(&self, n: &'a str) -> Vec<&'a str> {
        let mut v: Vec<&'a str> = self.delante.iter().filter_map(|d| n.strip_prefix(d)).map(str::trim).collect();
        v.extend(self.detras.iter().filter_map(|d| n.strip_suffix(d)).map(sin_particulas));
        v.extend(self.alrededor.iter().filter_map(|(a, b)| n.strip_prefix(a)?.strip_suffix(b)).map(str::trim));
        v
    }

    /// El verbo con que empieza («abre », «打开»…), para heredarlo en «abre Word y Excel».
    fn al_principio(&self, n: &str) -> Option<&'static str> {
        self.delante.iter().find(|v| n.starts_with(**v)).copied()
    }
}

const ABRIR: Verbos = Verbos {
    delante: &[
        "abre ", "abreme ", "abrir ", "abras ", "abra ", "abrirme ", "habre ", "habra ", "habras ", "open ", "ouvre ", "lanza ", "inicia ", "ejecuta ",
        "arranca ", "abre o ", "abra o ", "apri ", "aprimi ", "aprire ", "avvia ", "lancia ", "offne mal ", "offne mir ", "offne ",
        "starte mal ", "starte ", "打开", "打開", "启动", "啟動",
    ],
    detras: &[
        " offnen", " starten", " aufmachen", " खोलो", " खोलिए", " खोलिये", " खोलें", " खोल दो", " खोल दीजिए", " खोल दें", " खोल",
        " ओपन करो", " ओपन करें", " ओपन कीजिए", " ओपन कर दो", "開いて", "開く", "開けて", "ひらいて", "起動して", "起動", "立ち上げて",
        "打开", "打開", "열어봐", "열어", "열기", "실행해", "실행", "켜",
    ],
    alrededor: &[("mach mal ", " auf"), ("mach ", " auf")],
};

const CERRAR: Verbos = Verbos {
    delante: &[
        // «sierra»: en el español de América suena igual que «cierra» y Whisper a veces lo escribe así.
        "cierra ", "cierrame ", "cerrar ", "cierre ", "cierres ", "cierralo ", "sierra ", "sierrame ", "sierralo ", "close ", "ferme ", "fecha ", "fechar ", "chiudi ",
        "chiudimi ", "chiuda ", "chiudere ", "schliess mal ", "schliesse ", "schliess ", "beende mal ", "beende ", "关闭", "关掉",
        "关上", "退出", "關閉", "關掉",
    ],
    detras: &[
        " schliessen", " beenden", " zumachen", " बंद करो", " बंद करें", " बंद कीजिए", " बंद कर दो", " बंद कर दीजिए", " बंद कर दें",
        " क्लोज करो", " क्लोज कर दो", " क्लोज करें", "閉じて", "閉じる", "閉めて", "終了して", "关掉", "关了", "关闭", "关上",
        "關掉", "關了", "關閉", "닫아", "닫기", "꺼", "끄기", "종료해", "종료",
    ],
    alrededor: &[("mach mal ", " zu"), ("mach ", " zu")],
};

const MOSTRAR: Verbos = Verbos {
    delante: &[
        "ve a ", "vete a ", "vamos a ", "ir a ", "cambia a ", "cambiate a ", "pasa a ", "pasate a ", "muestrame ", "ensename ",
        "quiero ver ", "trae ", "traeme ", "regresa a ", "vuelve a ", "volver a ", "switch to ", "go to ", "go back to ",
        "show me ", "bring up ", "back to ", "va a ", "montre moi ", "affiche ", "vai para ", "mostre ", "me mostra ", "vai a ",
        "vai su ", "passa a ", "torna a ", "torna su ", "mostrami ", "fammi vedere ", "geh zu ", "gehe zu ", "wechsle zu ",
        "wechsel zu ", "zeig mir ", "zeige mir ", "zuruck zu ", "切换到", "切到", "转到", "回到", "显示", "切換到", "顯示",
    ],
    detras: &[
        " zeigen", " दिखाओ", " दिखाइए", " दिखाएं", " दिखा दो", " पर जाओ", " पर जाइए", " पर चलो", "切り替えて", "表示して", "見せて", "移動して",
        "戻って", "보여", "띄워", "으로 가", "로 가", "으로 전환해", "로 전환해", "으로 돌아가", "로 돌아가",
        "으로 이동해", "로 이동해",
    ],
    alrededor: &[],
};

/// Lo que se dice antes o después del nombre y no es parte de él: «el programa de», «la aplicación», «アプリ».
fn sin_envoltorio(nombre: &str) -> &str {
    const ANTES: &[&str] = &[
        "el programa de ", "el programa ", "la aplicacion de ", "la aplicacion ", "la app de ", "la app ", "el app ",
        "il programma di ", "il programma ", "l applicazione di ", "l applicazione ", "l app di ", "l app ", "das programm ",
        "die anwendung ", "die app ",
    ];
    const DESPUES: &[&str] = &["アプリ", " 앱", " 프로그램", " ऐप", " प्रोग्राम"];
    let mut n = nombre.trim();
    if let Some(r) = ANTES.iter().find_map(|e| n.strip_prefix(e)) {
        n = r;
    }
    if let Some(r) = DESPUES.iter().find_map(|e| n.strip_suffix(e)).map(str::trim).filter(|r| !r.is_empty()) {
        n = r;
    }
    n
}

/// Un nombre de programa razonable: corto y sin pinta de archivo, carpeta o mensaje.
fn parece_programa(nombre: &str) -> bool {
    const NO: &[&str] = &[
        "archivo", "carpeta", "documento", "pestana", " tab ", "ventana", "informe", "mensaje", "correo de", "chat con", "pagina",
        "enlace", "link", " que ", " para ", " donde ", " con ", "foto de", "video de", " file ", "cartella", "scheda", "finestra",
        "messaggio", " per ", " che ", "foto di", "video di", "datei", "ordner", "dokument", "registerkarte", "fenster", "nachricht",
        "seite", " fur ", " mit ", " dass ", "foto von", "video von", "फाइल", "फोल्डर", "डॉक्यूमेंट", "टैब", "विंडो", "मैसेज", "संदेश",
        "पेज", "लिंक", " के लिए ", " और ", " जो ", " में ", " पर ", "ファイル", "フォルダ", "タブ", "ウィンドウ", "メッセージ", "ページ",
        "リンク", "それから", "文件", "标签", "窗口", "消息", "网页", "页面", "链接", "然后", "并且", "和", "파일", "폴더", "문서",
        "탭", "메시지", "페이지", "링크", " 하고 ", " 그리고 ", "에서",
    ];
    let palabras = nombre.split_whitespace().count();
    // En chino y japonés no hay espacios: se cuentan las letras.
    let pegadas = nombre.chars().filter(|c| es_cjk(*c)).count();
    (1..=4).contains(&palabras) && pegadas <= 10 && !NO.iter().any(|x| format!(" {nombre} ").contains(x))
}

/// Lo conocido (webs y programas de la lista) o, si no, cualquier programa del menú Inicio.
fn accion_abrir(nombre: &str) -> Option<(AccionLocal, String)> {
    let nombre = sin_envoltorio(nombre);
    if let Some((visible, url)) = buscar_en(WEBS, nombre) {
        return Some((AccionLocal::Abrir { objetivo: url.to_string(), nombre: visible.to_string() }, visible.to_string()));
    }
    if let Some((visible, cmd)) = buscar_en(PROGRAMAS, nombre) {
        return Some((AccionLocal::Abrir { objetivo: cmd.to_string(), nombre: visible.to_string() }, visible.to_string()));
    }
    let nombre = sin_articulo(nombre);
    parece_programa(nombre).then(|| (AccionLocal::AbrirPrograma { nombre: nombre.to_string() }, nombre.to_string()))
}

/// El nombre como se ve (el de la tabla si es conocido: «mi correo» → «Gmail»), o el dicho si parece un programa.
fn nombre_visible(nombre: &str) -> Option<(String, bool)> {
    let nombre = sin_articulo(sin_envoltorio(nombre));
    if let Some((visible, _)) = buscar_en(WEBS, nombre).or_else(|| buscar_en(PROGRAMAS, nombre)) {
        return Some((visible.to_string(), true));
    }
    parece_programa(nombre).then(|| (nombre.to_string(), false))
}

/// «ve a Paint», «quiero ver WhatsApp», «muéstrame la calculadora», «पेंट दिखाओ», «切换到画图», «그림판 보여줘»:
/// la ventana al frente (o se abre si no está).
fn reconocer_mostrar(n: &str) -> Option<AccionLocal> {
    MOSTRAR.nombres(n).into_iter().find_map(|nombre| {
        let (visible, _) = nombre_visible(nombre)?;
        let abrir = accion_abrir(nombre).map(|(a, _)| Box::new(a));
        Some(AccionLocal::Mostrar { nombre: visible, abrir })
    })
}

/// Lo que se dice para la ventana de delante: «cierra esto», «cierra esta ventana», «このウィンドウを閉じて».
const ESTA_VENTANA: &[&str] = &[
    "esto", "eso", "esta ventana", "esa ventana", "la ventana", "this", "this window", "the window", "ca", "cette fenetre", "isso",
    "essa janela", "questo", "questa", "questa finestra", "la finestra", "das", "dies", "es", "dieses fenster", "das fenster",
    "इसे", "यह", "ये", "यह विंडो", "इस विंडो को", "विंडो", "खिडकी", "यह खिडकी", "इस खिडकी को", "これ", "それ", "この画面", "このウィンドウ", "ウィンドウ", "ウインドウ", "ウインド", "画面", "这个",
    "这个窗口", "窗口", "它", "这", "이거", "이것", "이 창", "창", "지금 창",
];

/// Frases que solas ya cierran la ventana de delante.
const CERRAR_ESTO: &[&str] = &["cierralo", "sierralo", "close it", "chiudilo", "chiudila", "閉じて", "閉じる", "닫아"];

/// «cierra el WhatsApp», «cierra esta ventana», «व्हाट्सएप बंद करो», «把微信关了»: sin la IA.
fn reconocer_cerrar(n: &str) -> Option<AccionLocal> {
    if CERRAR_ESTO.contains(&n) {
        return Some(AccionLocal::Cerrar { nombre: String::new() });
    }
    CERRAR.nombres(n).into_iter().filter(|nombre| !nombre.is_empty()).find_map(|nombre| {
        if ESTA_VENTANA.contains(&nombre) {
            return Some(AccionLocal::Cerrar { nombre: String::new() });
        }
        let (visible, _) = nombre_visible(nombre)?;
        Some(AccionLocal::Cerrar { nombre: visible })
    })
}

/// Lo que suena, dicho de varias formas (ya normalizado).
const LO_QUE_SUENA: &[&str] = &[
    "esa cancion", "la cancion", "esta cancion", "esa musica", "la musica", "esta musica", "ese video", "el video", "al video",
    "este video", "esa vaina", "eso que suena", "lo que suena", "ese tema", "este tema", "el tema", "eso", "this song",
    "that song", "the song", "this music", "the music", "this video", "that video", "the video", "that", "cette chanson",
    "la chanson", "la musique", "cette video", "la video", "questa canzone", "la canzone", "questo video", "il video",
    "dieses lied", "das lied", "die musik", "dieses video", "das video", "essa musica", "a musica", "esse video", "o video",
];

/// Verbos para quitar lo que suena (cerrar, quitar, apagar; «para» y «pausa» solo pausan).
const QUITAR: &[&str] = &[
    "cierra", "cierre", "cierres", "cierrame", "sierra", "quita", "quite", "quites", "quitame", "apaga", "apague", "apagues", "saca",
    "close", "remove", "turn off", "kill", "ferme", "enleve", "coupe", "chiudi", "togli", "spegni", "schliess", "schliesse",
    "fecha", "feche", "tira", "desliga",
];

/// Lo mismo sin decir qué («quítalo», «quítala»): con algo sonando, es lo que suena.
const QUITALO: &[&str] = &["quitalo", "quitala", "quitamelo", "quitamela", "apagalo", "apagala"];

/// «cierra esa canción (que no me gustó)», «quita ese video», «close this song»: sin la IA. Si detrás viene otra
/// orden («… y pon otra»), no: eso lo decide la serie o el cerebro.
fn reconocer_quitar_lo_que_suena(n: &str) -> Option<AccionLocal> {
    // Whisper a veces junta el verbo con «ese»: «Quítase video porque no me gusta» (21-12).
    const JUNTOS: &[(&str, &str)] =
        &[("quitase ", "quita ese "), ("quitese ", "quita ese "), ("cierrese ", "cierra ese "), ("apagase ", "apaga ese ")];
    let separado = JUNTOS.iter().find_map(|(junto, verbo)| n.strip_prefix(junto).map(|r| format!("{verbo}{r}")));
    let n = separado.as_deref().unwrap_or(n);
    if QUITALO.contains(&n) {
        return Some(AccionLocal::QuitarLoQueSuena);
    }
    for v in QUITAR {
        let Some(resto) = n.strip_prefix(v).and_then(|r| r.strip_prefix(' ')) else { continue };
        let Some(objeto) = LO_QUE_SUENA.iter().filter(|o| resto == **o || resto.starts_with(&format!("{o} "))).max_by_key(|o| o.len())
        else {
            continue;
        };
        let cola = format!(" {}", &resto[objeto.len()..]);
        // «eso» o «that» solos son demasiado vagos si sigue algo más («cierra eso de ahí»).
        if (*objeto == "eso" || *objeto == "that") && !cola.trim().is_empty() {
            return None;
        }
        if OTRA_ORDEN.iter().any(|u| cola.contains(u)) {
            return None;
        }
        return Some(AccionLocal::QuitarLoQueSuena);
    }
    None
}

/// «no guardes (nada)», «sin guardar», «don't save», «ohne zu speichern», «保存しないで»… ya normalizados.
const SIN_GUARDAR: &[&str] = &[
    "sin guardar nada", "sin guardar los cambios", "sin guardar el archivo", "sin guardarlo", "sin guardarla", "sin guardar",
    "sin salvar", "no guardes nada", "no guardes los cambios", "no guardes el archivo", "no guardes", "no lo guardes",
    "no la guardes", "no guarde nada", "no guarde", "no lo guarde", "without saving anything", "without saving",
    "don t save anything", "don t save it", "don t save", "dont save", "do not save", "sans enregistrer", "sans sauvegarder",
    "n enregistre rien", "n enregistre pas", "ne sauvegarde pas", "senza salvare", "non salvare niente", "non salvare nulla",
    "non salvare", "ohne zu speichern", "ohne speichern", "nicht speichern", "speichere nicht", "nichts speichern", "sem salvar",
    "sem guardar", "nao salve nada", "nao salve", "nao guarde nada", "nao guarde", "بدون حفظ", "دون حفظ", "لا تحفظ",
    "बिना सेव किए", "बिना सहेजे", "सेव मत करो", "सेव मत करना", "सेव न करें", "保存しないで", "保存せずに", "保存しない", "不要保存",
    "不保存", "别保存", "저장하지 말고", "저장 안 하고", "저장하지 마", "저장 안 해",
];

/// Uniones que sobran al quitar «no guardes» («cierra Paint y» → «cierra Paint»).
const SOBRAN: &[&str] = &["y", "pero", "and", "but", "e", "et", "mais", "ma", "und", "aber", "mas", "و", "और", "然后", "并且"];

/// «cierra Paint y no guardes nada», «close Word without saving», «메모장 저장하지 말고 닫아»: cierra y pulsa
/// «No guardar», sin la IA.
fn reconocer_cerrar_sin_guardar(n: &str) -> Option<Intencion> {
    let tiene = |m: &str| if m.chars().any(es_cjk) { n.contains(m) } else { format!(" {n} ").contains(&format!(" {m} ")) };
    let marca = SIN_GUARDAR.iter().filter(|m| tiene(m)).max_by_key(|m| m.len())?;
    let quitado = if marca.chars().any(es_cjk) {
        n.replacen(marca, " ", 1)
    } else {
        format!(" {n} ").replacen(&format!(" {marca} "), " ", 1)
    };
    let mut palabras: Vec<&str> = quitado.split_whitespace().collect();
    while palabras.last().is_some_and(|p| SOBRAN.contains(p)) {
        palabras.pop();
    }
    while palabras.first().is_some_and(|p| SOBRAN.contains(p)) {
        palabras.remove(0);
    }
    match reconocer_cerrar(&palabras.join(" "))? {
        AccionLocal::Cerrar { nombre } => Some(Intencion::Local(AccionLocal::CerrarSinGuardar { nombre })),
        _ => None,
    }
}

/// Una sola orden que se cumple sin la IA (sin «y …» que deba seguir el cerebro).
fn una_local(n: &str) -> Option<AccionLocal> {
    if let Some(a) = FRASES.iter().find(|(frases, _)| frases.contains(&n)).map(|(_, a)| a.clone()) {
        return Some(a);
    }
    if let Some(Intencion::Local(a)) = reconocer_reproducir(n) {
        return Some(a);
    }
    if let Some(a) = reconocer_medios(n).or_else(|| reconocer_busqueda(n)) {
        return Some(a);
    }
    if let Some((a, _)) = ABRIR.nombres(n).into_iter().find_map(accion_abrir) {
        return Some(a);
    }
    reconocer_mostrar(n).or_else(|| reconocer_cerrar(n))
}

/// El verbo con que empieza («abre », «cierra », «打开»…), para heredarlo en «abre Word y Excel».
fn verbo_de(n: &str) -> Option<&'static str> {
    [&ABRIR, &CERRAR, &MOSTRAR].into_iter().find_map(|v| v.al_principio(n))
}

/// Uniones entre órdenes; las largas primero («y luego» antes que «y»).
const UNIONES: &[&str] = &[
    " y luego ", " y despues ", " y ", " luego ", " despues ", " and then ", " and ", " then ", " et ", " e poi ", " e ", " poi ",
    " und dann ", " und ", " dann ", " और फिर ", " और ", " फिर ", " そして ", " それから ", "然后", " 和 ", " 그리고 ", " 그 다음 ",
];

/// «cierra WhatsApp y abre mi correo»: todo seguido y sin la IA. Si solo la primera parte es local
/// («cierra WhatsApp y escríbele a Ana»), esa se hace ya y lo demás sigue en el cerebro.
fn reconocer_serie(n: &str) -> Option<Intencion> {
    let mut partes = vec![n.to_string()];
    for u in UNIONES {
        partes = partes.iter().flat_map(|p| p.split(u).map(str::to_string).collect::<Vec<_>>()).collect();
    }
    let partes: Vec<String> = partes.into_iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
    if partes.len() < 2 {
        return None;
    }
    let mut acciones = Vec::new();
    let mut verbo = None;
    for (i, parte) in partes.iter().enumerate() {
        let propia = una_local(parte);
        // Sin verbo propio («y Excel»), hereda el de antes, solo si es un nombre conocido (no «dibuja un sol»).
        let heredada = || {
            let v = verbo?;
            nombre_visible(parte).filter(|(_, conocido)| *conocido)?;
            una_local(&format!("{v}{parte}"))
        };
        match propia.or_else(heredada) {
            Some(a) => {
                verbo = verbo_de(parte).or(verbo);
                acciones.push(a);
            }
            None if i == 0 => return None,
            None => {
                // Lo primero se hace ya; lo demás (abrir y seguir ya lo cubre `reconocer_abrir`) va al cerebro.
                let primera = acciones.remove(0);
                if matches!(primera, AccionLocal::Abrir { .. } | AccionLocal::AbrirPrograma { .. }) || !acciones.is_empty() {
                    return None;
                }
                let resto = partes[i..].join(" y ");
                return Some(Intencion::Adelanto {
                    accion: primera,
                    resto: format!("Ya hice lo primero que pedí ({}). Ahora: {resto}", partes[0]),
                });
            }
        }
    }
    Some(Intencion::Local(AccionLocal::Serie(acciones)))
}

/// Dónde se corta «abre X y …» para abrir ya y dejar lo demás al cerebro: la cabeza (con su verbo) y la cola.
fn cortes(n: &str) -> Vec<(String, &str)> {
    const UNIONES_ABRIR: &[&str] = &[
        " y ", " para ", " and ", " e ", " et ", " und ", " per ", " और ", " फिर ", "然后", " 그리고 ", " そして ", " それから ",
    ];
    // Formas que encadenan con lo siguiente («メモ帳を開いて、…», «메모장 열고 …», «पेंट खोलकर …») y el verbo que
    // las sustituye en la cabeza.
    const ENCADENAN: &[(&str, &str)] = &[
        ("開いて ", "開いて"),
        ("起動して ", "起動して"),
        ("열고 ", " 열어"),
        ("열어서 ", " 열어"),
        (" खोलकर ", " खोलो"),
        (" खोल के ", " खोलो"),
        (" खोलो ", " खोलो"),
    ];
    let mut v: Vec<(String, &str)> =
        UNIONES_ABRIR.iter().filter_map(|u| n.split_once(u)).map(|(cabeza, cola)| (cabeza.to_string(), cola)).collect();
    for (forma, verbo) in ENCADENAN {
        if let Some(i) = n.find(forma) {
            v.push((format!("{}{verbo}", n[..i].trim_end()), n[i + forma.len()..].trim()));
        }
    }
    v
}

/// "abre youtube", "abre la calculadora", "open gmail", "abre clipchamp", "YouTubeを開いて", "유튜브 열어줘";
/// y "abre paint y dibuja un sol": se abre ya y el cerebro sigue con lo demás.
fn reconocer_abrir(n: &str) -> Option<Intencion> {
    if let Some((accion, _)) = ABRIR.nombres(n).into_iter().find_map(accion_abrir) {
        return Some(Intencion::Local(accion));
    }
    // «abre X y …» / «abre X para …»: el programa ya, lo demás al cerebro.
    for (cabeza, cola) in cortes(n) {
        if cola.is_empty() {
            continue;
        }
        let Some((accion, visible)) = ABRIR.nombres(&cabeza).into_iter().find_map(accion_abrir) else { continue };
        let resto = match &accion {
            AccionLocal::AbrirPrograma { .. } => format!(
                "Ya estoy abriendo «{visible}» desde el menú Inicio; aún no lo ves (va sin captura) y quizá no exista con \
ese nombre. Ahora, en ese programa: {cola}"
            ),
            _ => format!("Ya se está abriendo {visible}; aún no lo ves (va sin captura). Ahora: {cola}"),
        };
        return Some(Intencion::Adelanto { accion, resto });
    }
    None
}

const FRASES: &[(&[&str], AccionLocal)] = &[
    (
        &[
            "pausa", "pausar", "pausalo", "pausala", "pausa la musica", "pausa el video", "para la musica", "deten la musica", "pause",
            "pause the music", "stop the music", "pausar a musica", "mets en pause", "metti in pausa", "metti pausa",
            "metti in pausa la musica", "ferma la musica", "pausieren", "pausiere", "anhalten", "musik pausieren", "musik anhalten",
            "musik stoppen", "pausiere die musik", "stopp die musik", "पॉज", "पॉज करो", "पॉज कर दो", "पॉज कीजिए", "गाना रोको",
            "गाना रोक दो", "म्यूजिक रोको", "वीडियो रोको", "一時停止", "一時停止して", "ポーズ", "音楽を止めて", "動画を止めて",
            "再生を止めて", "曲を止めて", "暂停", "暂停一下", "暂停音乐", "暂停播放", "暂停视频", "暫停", "일시정지", "일시 정지",
            "일시정지해", "멈춤", "정지", "노래 멈춰", "음악 멈춰", "영상 멈춰",
        ],
        AccionLocal::Pausar,
    ),
    (
        &[
            "continua", "continuar", "reanuda", "reanudar", "dale play", "play", "sigue", "resume", "continue", "continuar a musica",
            "reprends", "riprendi", "riproduci", "fai ripartire", "riparti", "weiter", "weiterspielen", "fortsetzen", "spiel weiter",
            "wiedergabe fortsetzen", "abspielen", "चलाओ", "फिर से चलाओ", "चालू करो", "जारी रखो", "प्ले करो", "प्ले", "दोबारा चलाओ",
            "再生", "再生して", "再開", "再開して", "続けて", "续播", "继续", "继续播放", "播放", "接着放", "繼續", "繼續播放", "재생",
            "재생해", "다시 재생", "다시 재생해", "계속", "계속 재생해", "다시 틀어",
        ],
        AccionLocal::Reanudar,
    ),
    (
        &[
            "siguiente", "la siguiente", "siguiente cancion", "pasa la cancion", "next", "next song", "skip", "proxima", "suivant",
            "successivo", "successiva", "prossima", "prossima canzone", "canzone successiva", "brano successivo", "salta",
            "nachster", "nachstes", "nachstes lied", "nachster song", "nachster titel", "uberspringen", "अगला", "अगला गाना",
            "अगला वीडियो", "अगला चलाओ", "आगे बढाओ", "स्किप", "स्किप करो", "次", "次へ", "次の曲", "次の動画", "スキップ", "次に進んで",
            "次の曲にして", "下一首", "下一个", "下一曲", "下一首歌", "切歌", "跳过", "다음", "다음 곡", "다음 노래", "다음 영상", "다음 거",
            "넘겨", "스킵",
        ],
        AccionLocal::Siguiente,
    ),
    (
        &[
            "anterior", "la anterior", "cancion anterior", "previous", "previous song", "precedent", "precedente", "canzone precedente",
            "brano precedente", "indietro", "torna indietro", "vorheriger", "vorheriges", "vorheriges lied", "vorheriger song",
            "vorheriger titel", "zuruck", "पिछला", "पिछला गाना", "पिछला वीडियो", "पिछला चलाओ", "前", "前へ", "前の曲", "前の動画",
            "戻って", "前に戻って", "上一首", "上一个", "上一曲", "上一首歌", "이전", "이전 곡", "이전 노래", "이전 영상", "이전 거",
        ],
        AccionLocal::Anterior,
    ),
    (
        &[
            "sube el volumen", "subele", "mas volumen", "subir volumen", "volume up", "louder", "aumenta o volume", "plus fort",
            "alza il volume", "alza", "volume su", "piu forte", "aumenta il volume", "alza l audio", "lauter", "mach lauter",
            "mach es lauter", "dreh lauter", "lautstarke hoch", "lautstarke erhohen", "आवाज बढाओ", "आवाज बढा दो", "वॉल्यूम बढाओ",
            "वॉल्यूम बढा दो", "आवाज तेज करो", "वॉल्यूम अप", "音量を上げて", "音量上げて", "ボリュームを上げて", "ボリューム上げて",
            "音を大きくして", "もっと大きく", "调高音量", "音量调高", "调大音量", "加大音量", "音量大一点", "声音大一点", "大声点",
            "大声一点", "調高音量", "大聲點", "볼륨 올려", "볼륨 높여", "소리 키워", "소리 크게", "더 크게",
        ],
        AccionLocal::SubirVolumen,
    ),
    (
        &[
            "baja el volumen", "bajale", "menos volumen", "bajar volumen", "volume down", "quieter", "diminui o volume", "moins fort",
            "abbassa il volume", "abbassa", "volume giu", "piu piano", "diminuisci il volume", "abbassa l audio", "leiser",
            "mach leiser", "mach es leiser", "dreh leiser", "lautstarke runter", "lautstarke verringern", "आवाज कम करो",
            "आवाज कम कर दो", "वॉल्यूम कम करो", "वॉल्यूम कम कर दो", "आवाज धीमी करो", "वॉल्यूम डाउन", "音量を下げて", "音量下げて",
            "ボリュームを下げて", "ボリューム下げて", "音を小さくして", "もっと小さく", "调低音量", "音量调低", "调小音量", "减小音量",
            "音量小一点", "声音小一点", "小声点", "小声一点", "調低音量", "小聲點", "볼륨 내려", "볼륨 낮춰", "소리 줄여", "소리 작게",
            "더 작게",
        ],
        AccionLocal::BajarVolumen,
    ),
    (
        &[
            "silencio", "silencia", "silenciar", "mute", "mudo", "coupe le son", "muto", "togli l audio", "disattiva l audio",
            "metti il muto", "stumm", "stummschalten", "stumm schalten", "schalte stumm", "ton aus", "mach den ton aus", "म्यूट",
            "म्यूट करो", "म्यूट कर दो", "आवाज बंद करो", "आवाज बंद कर दो", "ミュート", "ミュートして", "消音", "消音して", "音を消して",
            "静音", "关掉声音", "把声音关了", "靜音", "음소거", "음소거해", "소리 꺼", "소리 끄기",
        ],
        AccionLocal::Silenciar,
    ),
];

/// Lo que se dice antes de la orden y no cambia nada («oye», «hoy necesito que», «¿puedes…?»).
const CORTESIAS: &[&str] = &[
    "oye ", "hey ", "hola ", "bueno ", "ok ", "okay ", "vale ", "listo ", "perfecto ", "genial ", "excelente ", "muy bien ",
    "super ", "entonces ", "ahora ", "ahora si ", "hoy ", "ya ",
    "y ", "porfa ", "por favor ", "necesito que ", "quiero que ", "quisiera que ", "te pido que ", "me puedes ", "puedes ",
    "podrias ", "me podrias ", "puede ", "podria ", "me haces el favor de ", "hazme el favor de ", "ayudame a ", "dale ",
    "please ", "can you ", "could you ", "i need you to ", "i want you to ",
    // italiano
    "ehi ", "allora ", "senti ", "per favore ", "mi puoi ", "mi potresti ", "puoi ", "potresti ", "ho bisogno che ", "voglio che ",
    "vorrei che ", "dai ", "bene ", "adesso ", "ora ",
    // alemán
    "hallo ", "also ", "kannst du mir ", "konntest du mir ", "kannst du ", "konntest du ", "ich mochte dass du ", "jetzt ", "gut ",
    "na ",
    // hindi
    "प्लीज ", "अरे ", "सुनो ", "अच्छा ", "ठीक है ", "अब ", "क्या तुम ", "क्या आप ", "मेरे लिए ",
    // japonés (y el «さん» tras el nombre)
    "ねえ ", "ねぇ ", "えっと ", "あの ", "じゃあ ", "では ", "よし ", "ちょっと ", "さん ",
    // chino
    "好的 ", "好 ", "嗯 ", "那 ", "那么 ", "喂 ", "嘿 ",
    // coreano (y el «야» tras el nombre)
    "저기요 ", "저기 ", "야 ", "음 ", "그럼 ", "이제 ", "혹시 ", "자 ",
];

/// Lo mismo, pegado a la orden (chino y japonés no ponen espacios): «请打开…», «帮我打开…», «ちょっとメモ帳…».
const CORTESIAS_PEGADAS: &[&str] = &[
    "请", "請", "你能不能", "你可以", "你能", "能不能", "可以", "麻烦你", "麻烦", "帮我", "幫我", "给我", "帮忙", "ねえ", "ちょっと",
    "えっと",
];

/// Lo que se dice al final y no cambia nada («por favor», «ください», «줘», «吧»…).
const COLAS: &[&str] = &[
    " por favor", " porfa", " porfavor", " please", " por favor nova", " ya", " ahora", " s il te plait", " s il vous plait",
    " per favore", " per piacere", " bitte", " प्लीज", " सकते हो", " सकते हैं", " सकती हो", " सकती हैं", " सकोगे", "ください",
    "下さい", "お願いします", "おねがいします", "お願い", "くれますか", "くれない", "くれる", "くれ", "ちょうだい", "もらえますか",
    "もらえる", "好不好", "好吗", "可以吗", "吗", "吧", "呗", "呀", "啊", "一下", "谢谢", " 주실래요", "주실래요", " 줄래요", "줄래요",
    " 줄래", "줄래", " 주세요", "주세요", " 줘", "줘",
];

/// Palabras sueltas que solo son cortesía, estén donde estén («öffne bitte YouTube», «메모장 좀 열어줘»).
const SUELTAS: &[&str] = &["bitte", "좀", "कृपया", "जरा"];

pub(crate) fn limpiar(texto: &str, asistente: &str) -> String {
    let nombre = normalizar(asistente);
    let n = con_su_nombre(normalizar(texto), &nombre);
    let mut n = n.split(' ').filter(|p| !SUELTAS.contains(p)).collect::<Vec<_>>().join(" ");
    // Se quitan una y otra vez («oye Nova, hoy necesito que…», «请帮我…»).
    loop {
        let antes = n.len();
        if !nombre.is_empty() {
            if let Some(resto) = n.strip_prefix(&format!("{nombre} ")) {
                n = resto.to_string();
            } else if let Some(resto) = n.strip_prefix(nombre.as_str()).filter(|_| pegado(&nombre)) {
                // Un nombre en chino, japonés o coreano va pegado a la orden («小新打开记事本»).
                n = resto.trim_start().to_string();
            }
        }
        for c in CORTESIAS {
            if let Some(resto) = n.strip_prefix(c) {
                n = resto.to_string();
            }
        }
        for c in CORTESIAS_PEGADAS {
            if let Some(resto) = n.strip_prefix(c).filter(|r| !r.is_empty()) {
                n = resto.trim_start().to_string();
            }
        }
        for cola in COLAS {
            if let Some(resto) = n.strip_suffix(cola).filter(|r| !r.trim().is_empty()) {
                n = resto.trim_end().to_string();
            }
        }
        if n.len() == antes {
            break;
        }
    }
    n
}

/// Reconoce una orden local. Acepta el nombre del asistente al inicio y "por favor" al final.
pub fn reconocer(texto: &str, asistente: &str) -> Option<AccionLocal> {
    let n = limpiar(texto, asistente);
    FRASES.iter().find(|(frases, _)| frases.contains(&n.as_str())).map(|(_, a)| a.clone()).or_else(|| reconocer_medios(&n))
}

/// «abre la calculadora, multiplica 125 por 48 y dime el resultado»: sin la coma, «calculadora multiplica 125x48»
/// sería el programa que se busca en el menú Inicio (y no existe). Si cortar también en las comas da otro programa,
/// vale ese.
fn abrir_con_comas(texto: &str, asistente: &str, n: &str) -> Option<Intencion> {
    let sin = reconocer_abrir(n);
    let suelto = matches!(
        &sin,
        None | Some(Intencion::Local(AccionLocal::AbrirPrograma { .. }))
            | Some(Intencion::Adelanto { accion: AccionLocal::AbrirPrograma { .. }, .. })
    );
    if suelto && texto.contains([',', ';']) {
        let con = limpiar(&texto.replace([',', ';'], " y "), asistente);
        if let Some(otra) = reconocer_abrir(&con) {
            return Some(otra);
        }
    }
    // El oído rápido no pone comas: «abre la calculadora multiplica 125 por 48 y dime…». Si el «programa» empieza
    // con uno conocido, se corta justo después de él.
    if !suelto {
        return sin;
    }
    let mut nombres: Vec<String> = ABRIR.nombres(n).into_iter().map(str::to_string).collect();
    for (cabeza, _) in cortes(n) {
        nombres.extend(ABRIR.nombres(&cabeza).into_iter().map(str::to_string));
    }
    for nombre in &nombres {
        let palabras: Vec<&str> = sin_articulo(sin_envoltorio(nombre)).split_whitespace().collect();
        for k in (1..palabras.len()).rev() {
            let prefijo = palabras[..k].join(" ");
            if !matches!(accion_abrir(&prefijo), Some((AccionLocal::Abrir { .. }, _))) {
                continue;
            }
            let cortado = n.replacen(&format!("{prefijo} "), &format!("{prefijo} y "), 1);
            if let Some(otra @ Intencion::Adelanto { .. }) = reconocer_abrir(&cortado) {
                return Some(otra);
            }
        }
    }
    sin
}

/// ¿Dice la frase (sin el nombre ni la cortesía) algo de esa lista del idioma puesto?
pub(crate) fn dicho_en_el_puesto(
    texto: &str,
    asistente: &str,
    lista: impl Fn(&crate::paquetes::Ordenes) -> &Vec<String>,
) -> bool {
    let Some((_, o)) = crate::paquetes::activo() else { return false };
    paquete::formas(texto, asistente, o).iter().any(|f| lista(o).contains(f))
}

/// Lo que se puede cumplir o adelantar sin la IA; `None` = todo va al cerebro.
const FECHA_DE: &[&str] = &["de", "del", "y", "en", "para", "es", "limite", "exacta", "actual", "maxima"];

pub fn intencion(texto: &str, asistente: &str) -> Option<Intencion> {
    // Un gesto de pantalla encaja entero o no es: no le quita frases a lo demás.
    let gesto = gestos::reconocer(texto, asistente);
    let pantalla = |g| Some(Intencion::Local(AccionLocal::Pantalla(g)));
    // «Pulsa pausa» es pausar, no un botón que se llame «pausa»: pulsar por el nombre va después de los medios.
    let (gesto, por_nombre) = match gesto {
        Some(g @ Gesto::Pulsar { .. }) => (None, Some(g)),
        otro => (otro, None),
    };
    if let Some(g) = gesto {
        return pantalla(g);
    }
    // Luego, en el idioma puesto (si es uno de los que viven en su archivo).
    if let Some(i) = paquete::intencion(texto, asistente) {
        return Some(i);
    }
    let n = limpiar(texto, asistente);
    // «Fecha de creación…» habla de una fecha; «fecha o Paint» es «cierra» en portugués.
    if n.strip_prefix("fecha ").and_then(|r| r.split(' ').next()).is_some_and(|p| FECHA_DE.contains(&p)) {
        return None;
    }
    if let Some(a) = reconocer(texto, asistente) {
        return Some(Intencion::Local(a));
    }
    if let Some(g) = por_nombre {
        return pantalla(g);
    }
    reconocer_reproducir(&n)
        .or_else(|| reconocer_busqueda(&n).map(Intencion::Local))
        .or_else(|| reconocer_quitar_lo_que_suena(&n).map(Intencion::Local))
        .or_else(|| reconocer_cerrar_sin_guardar(&n))
        .or_else(|| reconocer_serie(&n))
        .or_else(|| abrir_con_comas(texto, asistente, &n))
        .or_else(|| reconocer_mostrar(&n).map(Intencion::Local))
        .or_else(|| reconocer_cerrar(&n).map(Intencion::Local))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn una_fecha_no_es_cerrar_en_portugues() {
        assert_eq!(intencion("fecha de creación y fecha de vencimiento veintiuno del doce. ¿Me puedes explicar?", "Aura"), None);
        assert_eq!(intencion("Fecha límite del pago", "Aura"), None);
        assert!(matches!(intencion("fecha o Paint", "Aura"), Some(Intencion::Local(AccionLocal::Cerrar { .. }))));
    }

    #[test]
    fn abrir_y_seguir_tambien_corta_en_la_coma() {
        let Some(Intencion::Adelanto { accion, resto }) =
            intencion("Abre la calculadora, multiplica 125x48 y dime el resultado.", "Luna")
        else {
            panic!("debía abrir ya la calculadora");
        };
        let nombre = match &accion {
            AccionLocal::Abrir { nombre, .. } | AccionLocal::AbrirPrograma { nombre } => nombre.to_lowercase(),
            otra => panic!("{otra:?}"),
        };
        assert!(nombre.contains("calculadora") && !nombre.contains("multiplica"), "{nombre}");
        assert!(resto.contains("multiplica 125x48 y dime el resultado"), "{resto}");
        let Some(Intencion::Adelanto { accion: AccionLocal::Abrir { objetivo, .. }, .. }) =
            intencion("Abre la configuración de Windows, entra en Sistema y luego en Sonido", "Luna")
        else {
            panic!("debía abrir ya la configuración");
        };
        assert_eq!(objetivo, "ms-settings:");
        // Como lo escribe el oído rápido, sin comas.
        let Some(Intencion::Adelanto { accion: AccionLocal::Abrir { nombre, .. }, resto }) = intencion(
            "abre la calculadora multiplica cinto veinticinco por cuarentayocho y di mel resultado",
            "Luna",
        ) else {
            panic!("debía abrir ya la calculadora");
        };
        assert_eq!(nombre, "Calculadora");
        assert!(resto.contains("multiplica cinto veinticinco por cuarentayocho y di mel resultado"), "{resto}");
        // Sin coma, igual que antes.
        assert!(matches!(intencion("abre paint y dibuja un sol", "Luna"), Some(Intencion::Adelanto { .. })));
    }

    #[test]
    fn cierra_como_lo_escribe_el_oido_rapido() {
        assert_eq!(normalizar("si era la ventana de configuración"), "cierra la ventana de configuracion");
        assert_eq!(normalizar("hsiera la calculadora y el bloc de nota"), "cierra la calculadora y el bloc de nota");
        assert_eq!(normalizar("si era necesario, ábrelo"), "si era necesario abrelo");
        assert_eq!(normalizar("dime si era la ventana correcta"), "dime si era la ventana correcta");
    }

    #[test]
    fn frases_comunes_en_espanol() {
        assert_eq!(reconocer("Pausa", "Nova"), Some(AccionLocal::Pausar));
        assert_eq!(reconocer("Nova, pausa la música por favor.", "Nova"), Some(AccionLocal::Pausar));
        assert_eq!(reconocer("¡Súbele!", "Nova"), Some(AccionLocal::SubirVolumen));
        assert_eq!(reconocer("siguiente canción", "Nova"), Some(AccionLocal::Siguiente));
        assert_eq!(reconocer("Oye Nova, silencio", "Nova"), Some(AccionLocal::Silenciar));
    }

    #[test]
    fn otros_idiomas() {
        assert_eq!(reconocer("Next song", "Nova"), Some(AccionLocal::Siguiente));
        assert_eq!(reconocer("Plus fort", "Nova"), Some(AccionLocal::SubirVolumen));
    }

    fn abrir(objetivo: &str, nombre: &str) -> Option<Intencion> {
        Some(Intencion::Local(AccionLocal::Abrir { objetivo: objetivo.into(), nombre: nombre.into() }))
    }

    #[test]
    fn abrir_webs_y_programas_al_instante() {
        assert_eq!(intencion("Abre YouTube", "Nova"), abrir("https://www.youtube.com", "YouTube"));
        assert_eq!(intencion("Nova, abre mi correo", "Nova"), abrir("https://mail.google.com", "Gmail"));
        assert_eq!(intencion("abre la calculadora", "Nova"), abrir("calc", "Calculadora"));
        assert_eq!(intencion("open notepad", "Nova"), abrir("notepad", "Bloc de notas"));
        // Archivos, carpetas y frases largas los decide el cerebro.
        assert_eq!(intencion("abre el informe de ventas", "Nova"), None);
        assert_eq!(intencion("abre la carpeta de descargas", "Nova"), None);
    }

    #[test]
    fn como_se_dice_de_verdad() {
        // Tal como lo dijiste en la prueba del 20-12.
        assert_eq!(intencion("Hoy necesito que abra Paint.", "Nova"), abrir("Paint", "Paint"));
        assert_eq!(intencion("Oye Nova, ¿puedes abrir YouTube?", "Nova"), abrir("https://www.youtube.com", "YouTube"));
        assert_eq!(intencion("Ábreme la calculadora, porfa", "Nova"), abrir("calc", "Calculadora"));
        assert_eq!(reconocer("Nova, por favor sube el volumen", "Nova"), Some(AccionLocal::SubirVolumen));
    }

    #[test]
    fn cualquier_programa_del_menu_inicio() {
        assert_eq!(
            intencion("abre Clipchamp", "Nova"),
            Some(Intencion::Local(AccionLocal::AbrirPrograma { nombre: "clipchamp".into() }))
        );
        assert_eq!(
            intencion("abre el programa de DaVinci Resolve", "Nova"),
            Some(Intencion::Local(AccionLocal::AbrirPrograma { nombre: "davinci resolve".into() }))
        );
    }

    #[test]
    fn abrir_y_seguir() {
        let Some(Intencion::Adelanto { accion, resto }) = intencion("Abre Paint y dibuja un círculo rojo", "Nova") else {
            panic!("debía abrir ya y seguir")
        };
        assert_eq!(accion, AccionLocal::Abrir { objetivo: "Paint".into(), nombre: "Paint".into() });
        assert!(resto.ends_with("Ahora: dibuja un circulo rojo"), "{resto}");
        let Some(Intencion::Adelanto { accion, .. }) = intencion("abre clipchamp y crea un video nuevo", "Nova") else {
            panic!("debía abrir ya y seguir")
        };
        assert_eq!(accion, AccionLocal::AbrirPrograma { nombre: "clipchamp".into() });
    }

    #[test]
    fn buscar_al_instante() {
        assert_eq!(
            intencion("Busca recetas de natilla en YouTube", "Nova"),
            abrir("https://www.youtube.com/results?search_query=recetas+de+natilla", "«recetas de natilla» en YouTube")
        );
        assert_eq!(
            intencion("busca en google clima en Medellín", "Nova"),
            abrir("https://www.google.com/search?q=clima+en+medellin", "«clima en medellin» en Google")
        );
        assert_eq!(
            intencion("Suche nach Katzen auf YouTube", "Nova"),
            abrir("https://www.youtube.com/results?search_query=katzen", "«katzen» en YouTube")
        );
    }

    fn youtube(consulta: &str) -> Option<Intencion> {
        Some(Intencion::Local(AccionLocal::ReproducirYouTube { consulta: consulta.into() }))
    }

    #[test]
    fn poner_en_youtube_es_inmediato() {
        assert_eq!(intencion("Abre YouTube y reprodúceme una canción de diciembre", "Nova"), youtube("cancion de diciembre"));
        assert_eq!(intencion("pon villancicos en YouTube", "Nova"), youtube("villancicos"));
        // Como lo dijiste en tu prueba (y como lo escribió el oído).
        assert_eq!(
            intencion("Perfecto, ahora necesito que abras YouTube y me reproduzcas el podcast paranormal.", "Nova"),
            youtube("podcast paranormal")
        );
        assert_eq!(intencion("Quiero ver el video de la canción Feliz Navidad en YouTube", "Nova"), youtube("la cancion feliz navidad"));
        assert!(!matches!(intencion("abre YouTube y pon", "Nova"), Some(Intencion::Local(AccionLocal::ReproducirYouTube { .. }))));
        assert_eq!(intencion("Metti musica natalizia su YouTube", "Nova"), youtube("musica natalizia"));
    }

    #[test]
    fn youtube_como_lo_dijiste_el_21_12() {
        assert_eq!(
            intencion("Oye, necesito que abras YouTube y reproduzcas un reguetón bacano.", "Aura"),
            youtube("regueton bacano")
        );
        // Como lo escribió el oído con el ruido: sin «abras», pero con YouTube y «reproduzcas».
        assert_eq!(
            intencion("Oye, necesito que ahora, YouTube y reproduzcas un raguetombin bacán.", "Aura"),
            youtube("raguetombin bacan")
        );
        assert_eq!(intencion("Pon una canción de Shakira en YouTube.", "Aura"), youtube("cancion de shakira"));
        assert_eq!(intencion("Cierra el video.", "Aura"), Some(Intencion::Local(AccionLocal::QuitarLoQueSuena)));
    }

    #[test]
    fn controles_de_lo_que_suena() {
        assert_eq!(reconocer("Deten, el podcast.", "Nova"), Some(AccionLocal::Pausar));
        assert_eq!(reconocer("Nova, para el video", "Nova"), Some(AccionLocal::Pausar));
        assert_eq!(reconocer("pausa el video de YouTube", "Nova"), Some(AccionLocal::Pausar));
        assert_eq!(reconocer("continúa el podcast", "Nova"), Some(AccionLocal::Reanudar));
        assert_eq!(reconocer("para de hablar", "Nova"), None);
        assert!(AccionLocal::Pausar.es_de_medios());
        assert!(!AccionLocal::AbrirPrograma { nombre: "paint".into() }.es_de_medios());
    }

    #[test]
    fn traer_y_cerrar_ventanas_sin_la_ia() {
        // Como lo dijiste el 20-12 (iban al cerebro: 4 s y 11,8 s).
        let Some(Intencion::Local(AccionLocal::Mostrar { nombre, abrir })) = intencion("Quiero ver a Paint", "Nova") else {
            panic!("debía traer Paint")
        };
        assert_eq!(nombre, "Paint");
        assert_eq!(abrir.as_deref(), Some(&AccionLocal::Abrir { objetivo: "Paint".into(), nombre: "Paint".into() }));
        assert_eq!(
            intencion("cierra el WhatsApp y abre mi correo", "Nova"),
            Some(Intencion::Local(AccionLocal::Serie(vec![
                AccionLocal::Cerrar { nombre: "WhatsApp".into() },
                AccionLocal::Abrir { objetivo: "https://mail.google.com".into(), nombre: "Gmail".into() },
            ])))
        );
        assert_eq!(intencion("Nova, cierra esta ventana", "Nova"), Some(Intencion::Local(AccionLocal::Cerrar { nombre: String::new() })));
        // «abre Word y Excel»: el verbo se hereda.
        assert_eq!(
            intencion("abre Word y Excel", "Nova"),
            Some(Intencion::Local(AccionLocal::Serie(vec![
                AccionLocal::Abrir { objetivo: "winword".into(), nombre: "Word".into() },
                AccionLocal::Abrir { objetivo: "excel".into(), nombre: "Excel".into() },
            ])))
        );
        // Cerrar ya y seguir con el cerebro.
        let Some(Intencion::Adelanto { accion, resto }) = intencion("cierra Spotify y escríbele a Ana que ya llegué", "Nova") else {
            panic!("debía cerrar ya y seguir")
        };
        assert_eq!(accion, AccionLocal::Cerrar { nombre: "Spotify".into() });
        assert!(resto.ends_with("Ahora: escribele a ana que ya llegue"), "{resto}");
        // Abrir y seguir lo sigue haciendo `reconocer_abrir`, con su mensaje.
        assert!(matches!(intencion("abre Paint y dibuja un sol", "Nova"), Some(Intencion::Adelanto { .. })));
        // Las pestañas y lo que no es un programa siguen yendo al cerebro.
        assert_eq!(intencion("cierra la pestaña de facebook", "Nova"), None);
    }

    #[test]
    fn lo_demas_va_al_cerebro() {
        assert_eq!(reconocer("pausa el video y abre Spotify", "Nova"), None);
        assert_eq!(reconocer("abre YouTube y reprodúceme una canción de diciembre", "Nova"), None);
        assert_eq!(intencion("pon a sonar algo tranquilo", "Nova"), None);
        assert_eq!(reconocer("", "Nova"), None);
    }

    #[test]
    fn quitar_lo_que_suena_sin_la_ia() {
        let quitar = Some(Intencion::Local(AccionLocal::QuitarLoQueSuena));
        // Lo que dijiste el 21-12 con el vídeo sonando.
        assert_eq!(intencion("Cierra esa canción que no me gustó.", "Aura"), quitar);
        assert_eq!(intencion("Cierra esa canción.", "Aura"), quitar);
        assert_eq!(intencion("Quita ese video porque no me gusta", "Aura"), quitar);
        assert_eq!(intencion("Quítase video porque no me gusta.", "Aura"), quitar);
        // Como lo escriben los oídos con «cierra»: «Sierra» (Whisper y Omnilingual).
        assert_eq!(intencion("sierra esa canción que no me gustó", "Aura"), quitar);
        assert_eq!(intencion("quítala", "Aura"), quitar);
        assert_eq!(intencion("close this song", "Aura"), quitar);
        // Con otra orden detrás, no es solo quitar.
        assert_ne!(intencion("quita esa canción y pon otra de Shakira", "Aura"), quitar);
        // «cierra Paint» sigue siendo cerrar Paint.
        assert_eq!(intencion("cierra Paint", "Aura"), Some(Intencion::Local(AccionLocal::Cerrar { nombre: "Paint".into() })));
    }

    #[test]
    fn cerrar_sin_guardar_sin_la_ia() {
        let sin_guardar = |nombre: &str| Some(Intencion::Local(AccionLocal::CerrarSinGuardar { nombre: nombre.into() }));
        // Como lo dijiste el 20-12 (la IA tardó 15 s en pulsar «No guardar»).
        assert_eq!(intencion("Perfecto, cierra Paint y no guardes nada", "Nova"), sin_guardar("Paint"));
        assert_eq!(intencion("cierra el bloc de notas sin guardar", "Nova"), sin_guardar("Bloc de notas"));
        assert_eq!(intencion("no guardes nada y cierra Paint", "Nova"), sin_guardar("Paint"));
        // Lo que oyó Whisper el 20-12 con «cierra»: «Sierra».
        assert_eq!(intencion("Perfecto, Sierra Paint, y no guardes nada.", "Nova"), sin_guardar("Paint"));
        assert_eq!(intencion("cierra esto sin guardar", "Nova"), sin_guardar(""));
        assert_eq!(intencion("Close Word without saving", "Nova"), sin_guardar("Word"));
        assert_eq!(intencion("close Paint and don't save", "Nova"), sin_guardar("Paint"));
        // Lo que no es cerrar sigue su camino.
        assert_eq!(intencion("no guardes nada", "Nova"), None);
        assert!(!matches!(intencion("guarda el archivo y cierra Paint", "Nova"), Some(Intencion::Local(AccionLocal::CerrarSinGuardar { .. }))));
    }

    // ───────────── los idiomas nuevos ─────────────

    fn cerrar(nombre: &str) -> Option<Intencion> {
        Some(Intencion::Local(AccionLocal::Cerrar { nombre: nombre.into() }))
    }

    fn mostrar(nombre: &str) -> String {
        match intencion(nombre, "Nova") {
            Some(Intencion::Local(AccionLocal::Mostrar { nombre, .. })) => nombre,
            otra => panic!("«{nombre}» debía traer una ventana: {otra:?}"),
        }
    }

    #[test]
    fn normaliza_cada_escritura() {
        assert_eq!(normalizar("Öffne den Straßenplan!"), "offne den strassenplan");
        assert_eq!(normalizar("Più forte, perché sì"), "piu forte perche si");
        assert_eq!(normalizar("Enséñame la pestaña"), "ensename la pestana");
        // El devanagari se queda entero; la nukta y el chandrabindu no cuentan; el danda es un punto.
        assert_eq!(normalizar("आवाज़ बढ़ाओ।"), "आवाज बढाओ");
        assert_eq!(normalizar("आवा\u{095B} बढ\u{093C}ाओ"), "आवाज बढाओ");
        assert_eq!(normalizar("हाँ"), "हां");
        assert_eq!(normalizar("क्या"), "क्या");
        // Entre lo latino y lo chino, japonés o coreano va un espacio; los signos de ancho completo se van.
        assert_eq!(normalizar("Nova、YouTubeを開いて。"), "nova youtube を開いて");
        assert_eq!(normalizar("打开ＹｏｕＴｕｂｅ！"), "打开 youtube");
        assert_eq!(normalizar("YouTube를 열어 줘"), "youtube 를 열어 줘");
    }

    #[test]
    fn italiano() {
        assert_eq!(intencion("Apri YouTube", "Nova"), abrir("https://www.youtube.com", "YouTube"));
        assert_eq!(intencion("Nova, mi puoi aprire la calcolatrice?", "Nova"), abrir("calc", "Calculadora"));
        assert_eq!(intencion("chiudi WhatsApp", "Nova"), cerrar("WhatsApp"));
        assert_eq!(intencion("Chiudi questa finestra, per favore", "Nova"), cerrar(""));
        assert_eq!(reconocer("Metti in pausa", "Nova"), Some(AccionLocal::Pausar));
        assert_eq!(reconocer("Ferma il video", "Nova"), Some(AccionLocal::Pausar));
        assert_eq!(reconocer("Riprendi la musica", "Nova"), Some(AccionLocal::Reanudar));
        assert_eq!(reconocer("Canzone successiva", "Nova"), Some(AccionLocal::Siguiente));
        assert_eq!(reconocer("Alza il volume", "Nova"), Some(AccionLocal::SubirVolumen));
        assert_eq!(mostrar("vai su Paint"), "Paint");
        assert!(matches!(intencion("Apri Paint e disegna un sole", "Nova"), Some(Intencion::Adelanto { .. })));
    }

    #[test]
    fn aleman() {
        assert_eq!(intencion("Öffne YouTube", "Nova"), abrir("https://www.youtube.com", "YouTube"));
        assert_eq!(intencion("Mach bitte den Rechner auf", "Nova"), abrir("calc", "Calculadora"));
        assert_eq!(intencion("Kannst du den Editor öffnen?", "Nova"), abrir("notepad", "Bloc de notas"));
        assert_eq!(intencion("Schließ WhatsApp", "Nova"), cerrar("WhatsApp"));
        assert_eq!(intencion("Spotify beenden", "Nova"), cerrar("Spotify"));
        assert_eq!(intencion("Schließe das Fenster", "Nova"), cerrar(""));
        assert_eq!(reconocer("Pausieren", "Nova"), Some(AccionLocal::Pausar));
        assert_eq!(reconocer("Pausiere das Video", "Nova"), Some(AccionLocal::Pausar));
        assert_eq!(reconocer("Die Musik stoppen", "Nova"), Some(AccionLocal::Pausar));
        assert_eq!(reconocer("Nächstes Lied", "Nova"), Some(AccionLocal::Siguiente));
        assert_eq!(reconocer("Lauter, bitte", "Nova"), Some(AccionLocal::SubirVolumen));
        assert_eq!(reconocer("Stummschalten", "Nova"), Some(AccionLocal::Silenciar));
        assert_eq!(mostrar("Zeig mir Paint"), "Paint");
    }

    #[test]
    fn hindi() {
        assert_eq!(intencion("यूट्यूब खोलो", "Nova"), abrir("https://www.youtube.com", "YouTube"));
        assert_eq!(intencion("YouTube खोलिए", "Nova"), abrir("https://www.youtube.com", "YouTube"));
        assert_eq!(intencion("कृपया कैलकुलेटर खोल दो", "Nova"), abrir("calc", "Calculadora"));
        assert_eq!(intencion("व्हाट्सएप बंद करो", "Nova"), cerrar("WhatsApp"));
        assert_eq!(intencion("इसे बंद कर दो।", "Nova"), cerrar(""));
        assert_eq!(reconocer("गाना रोको", "Nova"), Some(AccionLocal::Pausar));
        assert_eq!(reconocer("पॉज़ करो", "Nova"), Some(AccionLocal::Pausar));
        assert_eq!(reconocer("यूट्यूब का वीडियो रोको", "Nova"), Some(AccionLocal::Pausar));
        assert_eq!(reconocer("फिर से चलाओ", "Nova"), Some(AccionLocal::Reanudar));
        assert_eq!(reconocer("अगला गाना", "Nova"), Some(AccionLocal::Siguiente));
        assert_eq!(reconocer("आवाज़ बढ़ाओ", "Nova"), Some(AccionLocal::SubirVolumen));
        assert_eq!(reconocer("म्यूट करो", "Nova"), Some(AccionLocal::Silenciar));
        assert_eq!(mostrar("पेंट दिखाओ"), "Paint");
        let Some(Intencion::Adelanto { accion, resto }) = intencion("पेंट खोलो और एक सूरज बनाओ", "Nova") else {
            panic!("debía abrir ya y seguir")
        };
        assert_eq!(accion, AccionLocal::Abrir { objetivo: "Paint".into(), nombre: "Paint".into() });
        assert!(resto.ends_with("Ahora: एक सूरज बनाओ"), "{resto}");
    }

    #[test]
    fn japones() {
        assert_eq!(intencion("YouTubeを開いて", "Nova"), abrir("https://www.youtube.com", "YouTube"));
        assert_eq!(intencion("電卓を開いてください。", "Nova"), abrir("calc", "Calculadora"));
        assert_eq!(intencion("Nova、メモ帳を起動して", "Nova"), abrir("notepad", "Bloc de notas"));
        assert_eq!(intencion("LINEを閉じて", "Nova"), cerrar("line"));
        assert_eq!(intencion("このウィンドウを閉じて", "Nova"), cerrar(""));
        assert_eq!(intencion("ウインドを閉じて。", "Nova"), cerrar(""));
        assert_eq!(intencion("खिड़की बंद करो", "Nova"), cerrar(""));
        assert_eq!(intencion("閉じて", "Nova"), cerrar(""));
        assert_eq!(reconocer("一時停止", "Nova"), Some(AccionLocal::Pausar));
        assert_eq!(reconocer("音楽を止めてください", "Nova"), Some(AccionLocal::Pausar));
        assert_eq!(reconocer("YouTubeの動画を止めて", "Nova"), Some(AccionLocal::Pausar));
        assert_eq!(reconocer("再生して", "Nova"), Some(AccionLocal::Reanudar));
        assert_eq!(reconocer("次の曲", "Nova"), Some(AccionLocal::Siguiente));
        assert_eq!(reconocer("音量を上げて", "Nova"), Some(AccionLocal::SubirVolumen));
        assert_eq!(reconocer("ミュートして", "Nova"), Some(AccionLocal::Silenciar));
        assert_eq!(mostrar("ペイントに切り替えて"), "Paint");
        assert!(matches!(intencion("ペイントを開いて、太陽を描いて", "Nova"), Some(Intencion::Adelanto { .. })));
    }

    #[test]
    fn chino() {
        assert_eq!(intencion("打开记事本", "Nova"), abrir("notepad", "Bloc de notas"));
        assert_eq!(intencion("打开YouTube", "Nova"), abrir("https://www.youtube.com", "YouTube"));
        assert_eq!(intencion("请帮我打开计算器。", "Nova"), abrir("calc", "Calculadora"));
        assert_eq!(intencion("Nova打开谷歌", "Nova"), abrir("https://www.google.com", "Google"));
        assert_eq!(intencion("打开微信", "Nova"), Some(Intencion::Local(AccionLocal::AbrirPrograma { nombre: "微信".into() })));
        assert_eq!(intencion("关闭微信", "Nova"), cerrar("微信"));
        assert_eq!(intencion("把微信关了", "Nova"), cerrar("微信"));
        assert_eq!(intencion("关闭这个窗口", "Nova"), cerrar(""));
        assert_eq!(reconocer("暂停", "Nova"), Some(AccionLocal::Pausar));
        assert_eq!(reconocer("暂停一下吧", "Nova"), Some(AccionLocal::Pausar));
        assert_eq!(reconocer("暂停这首歌", "Nova"), Some(AccionLocal::Pausar));
        assert_eq!(reconocer("继续播放", "Nova"), Some(AccionLocal::Reanudar));
        assert_eq!(reconocer("下一首", "Nova"), Some(AccionLocal::Siguiente));
        assert_eq!(reconocer("上一首", "Nova"), Some(AccionLocal::Anterior));
        assert_eq!(reconocer("调高音量", "Nova"), Some(AccionLocal::SubirVolumen));
        assert_eq!(reconocer("静音", "Nova"), Some(AccionLocal::Silenciar));
        assert_eq!(mostrar("切换到画图"), "Paint");
        assert_eq!(
            intencion("关闭微信然后打开记事本", "Nova"),
            Some(Intencion::Local(AccionLocal::Serie(vec![
                AccionLocal::Cerrar { nombre: "微信".into() },
                AccionLocal::Abrir { objetivo: "notepad".into(), nombre: "Bloc de notas".into() },
            ])))
        );
        assert!(matches!(intencion("打开画图然后画一个太阳", "Nova"), Some(Intencion::Adelanto { .. })));
    }

    #[test]
    fn coreano() {
        assert_eq!(intencion("유튜브 열어줘", "Nova"), abrir("https://www.youtube.com", "YouTube"));
        assert_eq!(intencion("YouTube를 열어 줘", "Nova"), abrir("https://www.youtube.com", "YouTube"));
        assert_eq!(intencion("계산기 열어 주세요", "Nova"), abrir("calc", "Calculadora"));
        assert_eq!(intencion("Nova야, 메모장 좀 열어줘", "Nova"), abrir("notepad", "Bloc de notas"));
        assert_eq!(intencion("카카오톡 닫아 줘", "Nova"), cerrar("카카오톡"));
        assert_eq!(intencion("이 창 닫아", "Nova"), cerrar(""));
        assert_eq!(reconocer("일시정지", "Nova"), Some(AccionLocal::Pausar));
        assert_eq!(reconocer("음악 멈춰 줘", "Nova"), Some(AccionLocal::Pausar));
        assert_eq!(reconocer("유튜브 영상 멈춰", "Nova"), Some(AccionLocal::Pausar));
        assert_eq!(reconocer("다시 재생해 줘", "Nova"), Some(AccionLocal::Reanudar));
        assert_eq!(reconocer("다음 곡", "Nova"), Some(AccionLocal::Siguiente));
        assert_eq!(reconocer("볼륨 좀 올려줘", "Nova"), Some(AccionLocal::SubirVolumen));
        assert_eq!(reconocer("음소거해 줘", "Nova"), Some(AccionLocal::Silenciar));
        assert_eq!(mostrar("그림판 보여줘"), "Paint");
    }

    #[test]
    fn en_otros_idiomas_lo_demas_tambien_va_al_cerebro() {
        assert_eq!(intencion("Apri il file del progetto", "Nova"), None);
        assert_eq!(intencion("Öffne den Ordner Downloads", "Nova"), None);
        assert_eq!(intencion("डाउनलोड फोल्डर खोलो", "Nova"), None);
        assert_eq!(intencion("ダウンロードフォルダを開いて", "Nova"), None);
        assert_eq!(intencion("打开下载文件夹", "Nova"), None);
        assert_eq!(intencion("다운로드 폴더 열어줘", "Nova"), None);
        assert_eq!(reconocer("暂停音乐然后打开记事本", "Nova"), None);
        assert_eq!(reconocer("今日の天気は？", "Nova"), None);
        // Palabras con dos sentidos: «消して» también es borrar, «出して» también es enviar, «avanti» es «adelante».
        assert_eq!(intencion("これを消して", "Nova"), None);
        assert_eq!(intencion("メールを出して", "Nova"), None);
        assert_eq!(reconocer("Avanti", "Nova"), None);
    }

    #[test]
    fn las_listas_ya_estan_normalizadas() {
        let mut todas: Vec<&str> = Vec::new();
        for (alias, _, _) in WEBS.iter().chain(PROGRAMAS).chain(BUSCADORES) {
            todas.extend(alias.iter());
        }
        for (frases, _) in FRASES {
            todas.extend(frases.iter());
        }
        for v in [&ABRIR, &CERRAR, &MOSTRAR] {
            todas.extend(v.delante.iter().chain(v.detras));
            todas.extend(v.alrededor.iter().flat_map(|(a, b)| [*a, *b]));
        }
        for lista in [ARTICULOS, ESTA_VENTANA, CERRAR_ESTO, UNIONES, OTRA_ORDEN, CORTESIAS, CORTESIAS_PEGADAS, COLAS, SUELTAS] {
            todas.extend(lista.iter());
        }
        for f in todas {
            assert_eq!(normalizar(f), f.trim(), "«{f}» no está normalizada");
        }
    }
}
