//! Lo que se elige en el panel de ajustes, traducido a la configuración (y de vuelta), sin tocar Windows.

use crate::idioma::Idioma;
use crate::locales;

/// Las voces naturales, en el orden del panel: cinco de mujer y cinco de hombre.
pub const VOCES: [&str; 10] = ["F1", "F2", "F3", "F4", "F5", "M1", "M2", "M3", "M4", "M5"];

/// «Más despacio», «Normal», «Más rápido».
pub const VELOCIDADES: [f32; 3] = [0.9, 1.0, 1.15];

/// Cuánto piensa antes de actuar: «Más rápido» (lo normal: vacío), «Equilibrado», «Más cuidadoso».
/// Lo más rápido es lo normal: con «medium» la primera acción tardaba 4,6 s y con «low» 2,5 s (medido el 20-12).
pub const RAPIDEZ: [&str; 3] = ["", "medium", "high"];

/// La voz guardada, como posición en [`VOCES`] (una desconocida cuenta como la primera).
pub fn indice_de_voz(voz: &str) -> usize {
    let v = voz.trim().to_uppercase();
    VOCES.iter().position(|x| *x == v).unwrap_or(0)
}

/// La velocidad guardada, como la opción más cercana del panel.
pub fn indice_de_velocidad(v: f32) -> usize {
    (0..VELOCIDADES.len())
        .min_by(|a, b| (VELOCIDADES[*a] - v).abs().total_cmp(&(VELOCIDADES[*b] - v).abs()))
        .unwrap_or(1)
}

/// El esfuerzo guardado, como opción del panel.
pub fn indice_de_rapidez(esfuerzo: &str) -> usize {
    match esfuerzo.trim().to_lowercase().as_str() {
        "medium" => 1,
        "high" | "xhigh" | "max" => 2,
        _ => 0,
    }
}

/// Formas de ser listas para elegir con un toque (después se pueden retocar a mano).
/// Orden: cercano, formal, divertido, directo.
pub fn personalidades(idioma: Idioma) -> [&'static str; 4] {
    if let Some(p) = crate::paquetes::paquete(idioma) {
        return p.personalidades;
    }
    match idioma {
        Idioma::Es => [
            "Cercano y cálido, breve y con humor suave. Tutea.",
            "Formal y respetuoso, claro y preciso. Trata de usted.",
            "Divertido y con chispa, bromea un poco sin perder el foco. Tutea.",
            "Directo y muy breve: hace lo pedido y lo confirma en pocas palabras.",
        ],
        Idioma::En => [
            "Friendly and warm, brief, with a gentle sense of humor.",
            "Formal and respectful, clear and precise.",
            "Fun and lively, jokes a little without losing focus.",
            "Direct and very brief: does what was asked and confirms it in a few words.",
        ],
        Idioma::It => [
            "Cordiale e caloroso, breve e con un umorismo leggero. Dà del tu.",
            "Formale e rispettoso, chiaro e preciso. Dà del Lei.",
            "Divertente e brillante, scherza un po' senza perdere il filo. Dà del tu.",
            "Diretto e molto breve: fa ciò che gli si chiede e lo conferma in poche parole.",
        ],
        Idioma::De => [
            "Herzlich und nahbar, kurz und mit sanftem Humor. Duzt.",
            "Förmlich und respektvoll, klar und präzise. Siezt.",
            "Witzig und spritzig, scherzt ein wenig, ohne den Faden zu verlieren. Duzt.",
            "Direkt und sehr knapp: erledigt das Gewünschte und bestätigt es in wenigen Worten.",
        ],
        Idioma::Hi => [
            "अपनापन और गर्मजोशी भरा अंदाज़, छोटे जवाब और हल्का-सा हास्य। ‘तुम’ कहकर बात करें।",
            "औपचारिक और सम्मान भरा अंदाज़, साफ़ और सटीक जवाब। ‘आप’ कहकर बात करें।",
            "मज़ेदार और चुलबुला अंदाज़, बात से भटके बिना थोड़ा मज़ाक। ‘तुम’ कहकर बात करें।",
            "सीधा और बहुत छोटा: जो कहा जाए वही करें और कुछ शब्दों में पुष्टि करें।",
        ],
        Idioma::Ja => [
            "親しみやすく温かい。短めで、やさしいユーモアを添える。タメ口で話す。",
            "丁寧で礼儀正しく、明確かつ正確。敬語で話す。",
            "楽しく明るい。話の筋をそらさずに少し冗談を言う。タメ口で話す。",
            "率直でごく簡潔。頼まれたことを実行し、ひと言で確認する。",
        ],
        Idioma::Zh => [
            "亲切温暖，简短，带点轻松的幽默。用“你”称呼。",
            "正式有礼，清楚准确。用“您”称呼。",
            "风趣活泼，偶尔开个玩笑，但不跑题。用“你”称呼。",
            "直接、非常简短：完成要求的事，并用几个字确认。",
        ],
        Idioma::Ko => [
            "다정하고 따뜻하며, 짧고 부드러운 유머를 곁들임. 반말을 씀.",
            "격식 있고 정중하며, 명확하고 정확함. 존댓말을 씀.",
            "재미있고 재치 있으며, 초점을 잃지 않고 가볍게 농담함. 반말을 씀.",
            "직설적이고 아주 짧음: 요청받은 일을 하고 몇 마디로 확인함.",
        ],
        Idioma::Pt => [
            "Próximo e caloroso, breve e com humor leve.",
            "Formal e respeitoso, claro e preciso. Trata por senhor ou senhora.",
            "Divertido e animado, brinca um pouco sem perder o foco.",
            "Direto e muito breve: faz o pedido e confirma em poucas palavras.",
        ],
        Idioma::Fr => [
            "Chaleureux et proche, bref, avec un humour léger. Tutoie.",
            "Formel et respectueux, clair et précis. Vouvoie.",
            "Drôle et vif, plaisante un peu sans perdre le fil. Tutoie.",
            "Direct et très bref : fait ce qui est demandé et le confirme en quelques mots.",
        ],
        Idioma::Ar => [
            "ودود ودافئ، موجز مع لمسة دعابة خفيفة.",
            "رسمي ومحترم، واضح ودقيق.",
            "مرح وحيوي، يمزح قليلًا دون أن يفقد التركيز.",
            "مباشر وموجز جدًا: ينفذ المطلوب ويؤكده بكلمات قليلة.",
        ],
        // Los demás viven en su archivo (arriba).
        _ => personalidades(Idioma::En),
    }
}

/// La forma de ser guardada, si es una de las listas (en cualquier idioma).
pub fn indice_de_personalidad(texto: &str) -> Option<usize> {
    let t = texto.trim();
    Idioma::TODOS.iter().find_map(|i| personalidades(*i).iter().position(|p| *p == t))
}

/// El id de una voz de Fish Audio: vale el id solo o el enlace de su página
/// («https://fish.audio/es/m/7f92…/» → «7f92…»).
pub fn id_de_voz_fish(texto: &str) -> String {
    let t = texto.trim();
    if !t.contains('/') {
        return t.to_string();
    }
    let sin_consulta = t.split(['?', '#']).next().unwrap_or(t);
    let partes: Vec<&str> = sin_consulta.split('/').filter(|p| !p.is_empty()).collect();
    match partes.iter().position(|p| *p == "m") {
        Some(i) if i + 1 < partes.len() => partes[i + 1].to_string(),
        _ => partes.last().map(|p| p.to_string()).unwrap_or_default(),
    }
}

/// Frases con las que se piden los ajustes de viva voz («abre los ajustes», «cambia tu voz»), ya normalizadas
/// y sin la cortesía que quita `locales::limpiar` («por favor», «ください», «줘»…).
const PIDE_AJUSTES: &[&str] = &[
    // español
    "ajustes",
    "abre los ajustes",
    "abrir los ajustes",
    "abre ajustes",
    "muestrame los ajustes",
    "configuracion",
    "abre la configuracion",
    "abrir la configuracion",
    "abre tu configuracion",
    "muestrame la configuracion",
    "cambia tu voz",
    "cambiar tu voz",
    "cambia la voz",
    "cambiar la voz",
    "quiero cambiar tu voz",
    "quiero cambiar la voz",
    "quiero otra voz",
    "ponte otra voz",
    // inglés
    "settings",
    "open settings",
    "open the settings",
    "open your settings",
    "change your voice",
    "change the voice",
    // portugués
    "abre as configuracoes",
    "abrir as configuracoes",
    "configuracoes",
    "mude sua voz",
    "muda a tua voz",
    // francés
    "parametres",
    "ouvre les parametres",
    "change ta voix",
    "change de voix",
    // italiano
    "impostazioni",
    "apri le impostazioni",
    "apri impostazioni",
    "aprire le impostazioni",
    "mostrami le impostazioni",
    "cambia la tua voce",
    "cambia la voce",
    "cambia voce",
    "voglio un altra voce",
    "voglio cambiare la tua voce",
    // alemán
    "einstellungen",
    "offne die einstellungen",
    "offne einstellungen",
    "einstellungen offnen",
    "zeig mir die einstellungen",
    "andere deine stimme",
    "andere die stimme",
    "stimme andern",
    "ich will eine andere stimme",
    // hindi
    "सेटिंग्स",
    "सेटिंग्स खोलो",
    "सेटिंग्स खोलिए",
    "सेटिंग्स खोलें",
    "सेटिंग खोलो",
    "सेटिंग्स दिखाओ",
    "आवाज बदलो",
    "आवाज बदलिए",
    "आवाज बदल दो",
    "अपनी आवाज बदलो",
    "अपनी आवाज बदलिए",
    // japonés
    "設定",
    "設定を開いて",
    "設定開いて",
    "設定画面を開いて",
    "設定を見せて",
    "声を変えて",
    "声を変更して",
    "あなたの声を変えて",
    "ボイスを変えて",
    "別の声にして",
    // chino (simplificado y tradicional)
    "设置",
    "打开设置",
    "打开设置界面",
    "换个声音",
    "换声音",
    "换一个声音",
    "更换声音",
    "改变你的声音",
    "打開設定",
    "換個聲音",
    // coreano
    "설정",
    "설정 열어",
    "설정 열기",
    "설정 보여",
    "설정 화면 열어",
    "목소리 바꿔",
    "네 목소리 바꿔",
    "목소리 변경",
    "목소리 변경해",
    "다른 목소리로 바꿔",
];

/// ¿Está pidiendo abrir los ajustes? Acepta el nombre del asistente al inicio y «por favor» al final.
pub fn pide_ajustes(texto: &str, asistente: &str) -> bool {
    let n = locales::limpiar(texto, asistente);
    PIDE_AJUSTES.contains(&n.as_str()) || locales::dicho_en_el_puesto(texto, asistente, |o| &o.ajustes)
}

// ───────────── quién piensa ─────────────

/// Quién piensa, en el orden del panel: tu suscripción de Claude, OpenCode o un servicio con tu clave.
pub const CEREBROS: [&str; 3] = ["claude-code", "opencode", "api"];

/// El cerebro guardado, como posición en [`CEREBROS`] (uno desconocido cuenta como el primero; los agentes de
/// suscripción van con Claude, en «Tu suscripción»).
pub fn indice_de_cerebro(tipo: &str) -> usize {
    CEREBROS.iter().position(|x| *x == tipo.trim()).unwrap_or(0)
}

/// La suscripción a la que se vuelve al tocar «Tu suscripción» (la última elegida; si no, Claude).
pub fn suscripcion(c: &crate::config::Cerebro) -> &'static str {
    crate::agentes::buscar(&c.suscripcion).map(|a| a.id).unwrap_or(crate::agentes::CLAUDE)
}

/// Los modelos de Claude Code para elegir con un toque (el primero es el normal: el más rápido que sigue acertando).
pub const MODELOS_CLAUDE: [&str; 3] = ["claude-sonnet-5-5", "claude-haiku-5-5", "claude-opus-5-5"];

/// El modelo de OpenCode en «Automático» mientras llega su lista: el más rápido de los gratis (0,8 s por respuesta
/// corta, medido el 21-12).
pub const OPENCODE_POR_DEFECTO: &str = "opencode/deepseek-v4.1-flash-free";

/// Un servicio compatible con OpenAI, para elegirlo con un toque.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Servicio {
    pub nombre: &'static str,
    /// Dirección base (la de `/chat/completions`); vacía en «URL».
    pub url: &'static str,
    /// Dónde se consigue la clave (o se descarga el programa, si corre en este PC).
    pub pagina: &'static str,
    /// Corre en este PC: no pide clave ni manda nada a internet.
    pub local: bool,
}

const fn servicio(nombre: &'static str, url: &'static str, pagina: &'static str, local: bool) -> Servicio {
    Servicio { nombre, url, pagina, local }
}

/// Los servicios del panel; el último, «URL» (se entiende en los 30 idiomas), deja escribir cualquier dirección.
pub const SERVICIOS: [Servicio; 11] = [
    servicio("OpenAI", "https://api.openai.com/v1", "https://platform.openai.com/api-keys", false),
    servicio("Gemini", "https://generativelanguage.googleapis.com/v1beta/openai", "https://aistudio.google.com/apikey", false),
    servicio("Groq", "https://api.groq.com/openai/v1", "https://console.groq.com/keys", false),
    servicio("OpenRouter", "https://openrouter.ai/api/v1", "https://openrouter.ai/keys", false),
    servicio("DeepSeek", "https://api.deepseek.com/v1", "https://platform.deepseek.com/api_keys", false),
    servicio("Mistral", "https://api.mistral.ai/v1", "https://console.mistral.ai/api-keys", false),
    servicio("xAI", "https://api.x.ai/v1", "https://console.x.ai", false),
    servicio("Anthropic", "https://api.anthropic.com/v1", "https://console.anthropic.com/settings/keys", false),
    servicio("Ollama", "http://127.0.0.1:11434/v1", "https://ollama.com/download", true),
    servicio("LM Studio", "http://127.0.0.1:1234/v1", "https://lmstudio.ai", true),
    servicio("URL", "", "", false),
];

/// La dirección sin barra final ni `/chat/completions` (por si la pegaste entera).
pub fn url_limpia(url: &str) -> String {
    let u = url.trim().trim_end_matches('/');
    u.strip_suffix("/chat/completions").unwrap_or(u).trim_end_matches('/').to_string()
}

/// La dirección guardada, como posición en [`SERVICIOS`] (una que no es de la lista es «URL»).
pub fn indice_de_servicio(url: &str) -> usize {
    let u = url_limpia(url).to_lowercase();
    SERVICIOS.iter().position(|s| !s.url.is_empty() && s.url == u).unwrap_or(SERVICIOS.len() - 1)
}

/// El servidor de una dirección («https://api.groq.com/openai/v1» → «api.groq.com»).
fn servidor(url: &str) -> String {
    let u = url.trim();
    let sin_esquema = u.split_once("://").map(|(_, r)| r).unwrap_or(u);
    sin_esquema.split(['/', '?', '#']).next().unwrap_or("").to_lowercase()
}

/// ¿Corre en este PC? (no pide clave ni manda nada a internet).
pub fn es_local(url: &str) -> bool {
    let s = servidor(url);
    let host = s.rsplit_once(':').map(|(h, _)| h).unwrap_or(&s);
    matches!(host, "127.0.0.1" | "localhost" | "[::1]")
}

/// La variable de usuario donde queda la clave de ese servicio: una por servidor, así cambiar de servicio no
/// borra la clave del otro («api.groq.com» → `FLEXDIVE_CLAVE_API_GROQ_COM`). Nunca va en la configuración.
pub fn variable_de_clave(url: &str) -> Option<String> {
    let s = servidor(url);
    if s.is_empty() || es_local(url) {
        return None;
    }
    let nombre: String = s.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' }).collect();
    Some(format!("FLEXDIVE_CLAVE_{}", nombre.trim_matches('_')))
}

/// Para qué cerebro y servicio es una lista de modelos, su recomendado y sus tiempos («claude-code», «opencode»,
/// «api https://…»).
pub fn origen(c: &crate::config::Cerebro) -> String {
    match c.tipo.trim() {
        "api" => format!("api {}", url_limpia(&c.api_url)),
        "" => CEREBROS[0].to_string(),
        t => t.to_string(),
    }
}

/// El modelo elegido a mano para el cerebro elegido (vacío = «Automático»).
pub fn modelo_elegido(c: &crate::config::Cerebro) -> &str {
    match c.tipo.trim() {
        "opencode" => c.opencode_modelo.trim(),
        "api" => c.api_modelo.trim(),
        "acp" => c.acp_modelo.trim(),
        t if crate::agentes::es_acp(t) => c.modelos.get(t).map(|m| m.trim()).unwrap_or(""),
        _ => c.modelo.trim(),
    }
}

/// Para cambiar el modelo elegido a mano del cerebro elegido (vacío = «Automático»).
pub fn modelo_elegido_mut(c: &mut crate::config::Cerebro) -> &mut String {
    match c.tipo.trim() {
        "opencode" => &mut c.opencode_modelo,
        "api" => &mut c.api_modelo,
        "acp" => &mut c.acp_modelo,
        t if crate::agentes::es_acp(t) => c.modelos.entry(t.to_string()).or_default(),
        _ => &mut c.modelo,
    }
}

/// ¿Elige el modelo solo («Automático»)?
pub fn es_automatico(c: &crate::config::Cerebro) -> bool {
    modelo_elegido(c).is_empty()
}

/// El modelo que está puesto: el elegido a mano o, en «Automático», el recomendado de ese servicio (mientras no
/// llega su lista: Sonnet en Claude, el más rápido de los gratis en OpenCode).
pub fn modelo_vigente(c: &crate::config::Cerebro) -> String {
    let m = modelo_elegido(c);
    if !m.is_empty() {
        return m.to_string();
    }
    if let Some(r) = c.recomendados.get(&origen(c)).map(|r| r.trim()).filter(|r| !r.is_empty()) {
        return r.to_string();
    }
    match c.tipo.trim() {
        "opencode" => OPENCODE_POR_DEFECTO.to_string(),
        "claude-code" | "" => MODELOS_CLAUDE[0].to_string(),
        _ => String::new(),
    }
}

/// Hasta `max` modelos de la lista que contienen lo escrito (sin distinguir mayúsculas); lo elegido va primero.
pub fn sugerencias(lista: &[String], escrito: &str, max: usize) -> Vec<String> {
    let e = escrito.trim().to_lowercase();
    let mut v: Vec<String> = lista.iter().filter(|m| m.to_lowercase() == e).cloned().collect();
    // Si lo escrito ya es uno de la lista, se muestran todos (para cambiar con un toque).
    let filtro = if v.is_empty() { e.as_str() } else { "" };
    v.extend(lista.iter().filter(|m| m.to_lowercase() != e && m.to_lowercase().contains(filtro)).cloned());
    v.truncate(max);
    v
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn voces_en_su_lugar() {
        assert_eq!(indice_de_voz("F1"), 0);
        assert_eq!(indice_de_voz(" m3 "), 7);
        assert_eq!(indice_de_voz("rara"), 0);
        assert_eq!(VOCES[indice_de_voz("M5")], "M5");
    }

    #[test]
    fn velocidad_y_rapidez_van_y_vuelven() {
        for (i, v) in VELOCIDADES.iter().enumerate() {
            assert_eq!(indice_de_velocidad(*v), i);
        }
        assert_eq!(indice_de_velocidad(1.05), 1);
        assert_eq!(indice_de_velocidad(1.4), 2);
        for (i, e) in RAPIDEZ.iter().enumerate() {
            assert_eq!(indice_de_rapidez(e), i);
        }
        assert_eq!(indice_de_rapidez("medium"), 1);
        assert_eq!(indice_de_rapidez("low"), 0);
        assert_eq!(indice_de_rapidez("xhigh"), 2);
    }

    #[test]
    fn la_personalidad_de_fabrica_es_una_de_las_listas() {
        let fabrica = crate::Config::default().personalidad;
        assert_eq!(indice_de_personalidad(&fabrica), Some(0));
        assert_eq!(indice_de_personalidad(personalidades(Idioma::Fr)[2]), Some(2));
        assert_eq!(indice_de_personalidad("Habla como un pirata"), None);
    }

    #[test]
    fn el_id_de_fish_sale_del_enlace() {
        let id = "7f92f8afb8ec43bf81429cc1c9199cb1";
        assert_eq!(id_de_voz_fish(id), id);
        assert_eq!(id_de_voz_fish(&format!(" https://fish.audio/m/{id}/ ")), id);
        assert_eq!(id_de_voz_fish(&format!("https://fish.audio/es/m/{id}?ref=x")), id);
        assert_eq!(id_de_voz_fish(""), "");
    }

    #[test]
    fn reconoce_cuando_pide_los_ajustes() {
        for f in ["Abre los ajustes", "Nova, cambia tu voz por favor", "Open settings", "configuración", "Ouvre les paramètres"] {
            assert!(pide_ajustes(f, "Nova"), "{f}");
        }
        for f in ["abre Paint", "cambia la voz del video a español", "ajusta el brillo"] {
            assert!(!pide_ajustes(f, "Nova"), "{f}");
        }
    }

    #[test]
    fn pide_los_ajustes_en_los_idiomas_nuevos() {
        for f in [
            "Apri le impostazioni, per favore",
            "Nova, cambia la tua voce",
            "Öffne die Einstellungen",
            "Ändere deine Stimme bitte",
            "सेटिंग्स खोलो",
            "अपनी आवाज़ बदलो",
            "設定を開いてください",
            "Nova、声を変えて",
            "请打开设置",
            "换个声音吧",
            "설정 열어 줘",
            "목소리 바꿔줘",
        ] {
            assert!(pide_ajustes(f, "Nova"), "{f}");
        }
        for f in ["Apri Paint", "Öffne YouTube", "यूट्यूब खोलो", "メモ帳を開いて", "打开记事本", "유튜브 열어줘"] {
            assert!(!pide_ajustes(f, "Nova"), "{f}");
        }
    }

    #[test]
    fn cada_idioma_tiene_sus_cuatro_formas_de_ser() {
        let mut vistas = std::collections::HashSet::new();
        for i in Idioma::TODOS {
            for (n, p) in personalidades(i).iter().enumerate() {
                assert!(vistas.insert(*p), "{i:?} repite «{p}»");
                assert_eq!(indice_de_personalidad(p), Some(n), "{i:?}");
            }
        }
        assert_eq!(vistas.len(), 4 * Idioma::TODOS.len());
    }

    #[test]
    fn las_frases_de_ajustes_ya_estan_normalizadas() {
        for f in PIDE_AJUSTES {
            assert_eq!(locales::normalizar(f), *f);
        }
    }

    #[test]
    fn quien_piensa_y_sus_servicios() {
        assert_eq!(indice_de_cerebro("opencode"), 1);
        assert_eq!(indice_de_cerebro("antigravity-acp"), 0);
        let mut g = crate::config::Cerebro { tipo: "antigravity-acp".into(), ..Default::default() };
        assert_eq!(suscripcion(&g), "claude-code");
        g.suscripcion = "antigravity-acp".into();
        assert_eq!(suscripcion(&g), "antigravity-acp");
        assert!(es_automatico(&g));
        assert_eq!(modelo_vigente(&g), "");
        *modelo_elegido_mut(&mut g) = "gemini-3.5-flash".into();
        assert_eq!(modelo_vigente(&g), "gemini-3.5-flash");
        assert_eq!(g.modelos.get("antigravity-acp").map(String::as_str), Some("gemini-3.5-flash"));
        assert_eq!(g.modelo, "");
        assert_eq!(indice_de_cerebro("raro"), 0);
        assert_eq!(indice_de_servicio("https://api.groq.com/openai/v1/"), 2);
        assert_eq!(indice_de_servicio("https://api.groq.com/openai/v1/chat/completions"), 2);
        assert_eq!(indice_de_servicio("https://mi-servidor.com/v1"), SERVICIOS.len() - 1);
        assert_eq!(variable_de_clave("https://api.groq.com/openai/v1").as_deref(), Some("FLEXDIVE_CLAVE_API_GROQ_COM"));
        assert_eq!(variable_de_clave("http://127.0.0.1:11434/v1"), None);
        assert_eq!(variable_de_clave("http://localhost:1234/v1"), None);
        assert!(es_local(SERVICIOS[8].url) && !es_local(SERVICIOS[0].url));
        assert!(SERVICIOS.iter().all(|s| s.url == url_limpia(s.url)));
    }

    #[test]
    fn modelo_del_cerebro_elegido() {
        let mut c = crate::config::Cerebro::default();
        assert_eq!(modelo_vigente(&c), "claude-sonnet-5-5");
        c.tipo = "opencode".into();
        assert_eq!(modelo_vigente(&c), OPENCODE_POR_DEFECTO);
        c.tipo = "api".into();
        c.api_modelo = "llama-4".into();
        assert_eq!(modelo_vigente(&c), "llama-4");
        assert!(!es_automatico(&c));
    }

    #[test]
    fn automatico_usa_el_recomendado_de_cada_servicio() {
        let mut c = crate::config::Cerebro::default();
        assert!(es_automatico(&c));
        assert_eq!(origen(&c), "claude-code");
        c.recomendados.insert("claude-code".into(), "claude-haiku-5-5".into());
        assert_eq!(modelo_vigente(&c), "claude-haiku-5-5");
        // Otro servicio sin lista aún: nada que usar hasta que llegue.
        c.tipo = "api".into();
        c.api_url = "https://api.groq.com/openai/v1/".into();
        assert_eq!(origen(&c), "api https://api.groq.com/openai/v1");
        assert_eq!(modelo_vigente(&c), "");
        c.recomendados.insert(origen(&c), "llama-3.3-70b-versatile".into());
        assert_eq!(modelo_vigente(&c), "llama-3.3-70b-versatile");
        // Elegido a mano manda; vaciarlo vuelve a «Automático».
        *modelo_elegido_mut(&mut c) = "qwen/qwen3-32b".into();
        assert_eq!(modelo_vigente(&c), "qwen/qwen3-32b");
        modelo_elegido_mut(&mut c).clear();
        assert_eq!(modelo_vigente(&c), "llama-3.3-70b-versatile");
    }

    #[test]
    fn sugerencias_por_lo_escrito() {
        let lista: Vec<String> = ["a/deepseek-flash", "b/kimi", "c/deepseek-pro"].iter().map(|s| s.to_string()).collect();
        assert_eq!(sugerencias(&lista, "deepseek", 5), vec!["a/deepseek-flash", "c/deepseek-pro"]);
        assert_eq!(sugerencias(&lista, "b/kimi", 2), vec!["b/kimi", "a/deepseek-flash"]);
    }
}
