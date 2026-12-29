//! Escucha abierta: el micrófono oye todo y solo cuenta lo que es para ella, sin tener que nombrarla. Una explicación,
//! un comentario o una charla con otra persona se dejan pasar; la orden se cumple aunque venga detrás de la charla en
//! la misma parrafada («muy bien, aquí estamos hablando de otra cosa. Abre Paint.»).
//! Se decide aquí, sin la IA (microsegundos). Lo que no queda claro es una `Duda`: solo se le pregunta al cerebro si
//! se acaba de hablar con ella, y en silencio (`Entrada::Duda`).

use crate::Idioma;
use crate::atencion::{necesita_letra_exacta, verbo_con_pronombre, verbos_de};
use crate::conversacion::{Dicho, clasificar, empieza_con_nombre, pide_cerrarse, pide_dormirse};
use crate::locales::{AccionLocal, Intencion, con_su_nombre, intencion, normalizar, paquete};
use crate::paquetes;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Juicio {
    /// Una orden: lo que hay que cumplir, ya sin la charla de delante.
    Orden(String),
    /// Quizá. `pide`: tiene forma de petición o de pregunta para un asistente («quiero oír salsa», «¿qué hora es?»):
    /// vale también sin haber hablado antes con ella.
    Duda { texto: String, pide: bool },
    /// No es para ella.
    Charla,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Parte {
    Orden,
    Pide,
    Duda,
    Charla,
}

/// Más órdenes en español que no están en la lista para cuando suena música (ahí se colarían con las letras).
const VERBOS_ES: &[&str] = &[
    "ejecuta", "ejecutes", "ejecutalo", "corre", "corrige", "corrijas", "corrigelo", "investiga", "investigues", "examina",
    "analiza", "comprueba", "verifica", "confirma", "confirmes", "aplica", "apliques", "prueba", "pruebes", "compila",
    "recompila", "registra", "registrate", "inicia", "navega", "desplaza", "desplazate", "baja", "bajale", "bajalo", "sube",
    "subele", "subelo", "rellena", "completa", "agregues", "agregale", "agregalo", "quitale", "ponle", "hazlo", "hazla", "reemplaza",
    "sustituye", "inserta", "resume", "resumeme", "resalta", "marca", "desmarca", "acerca", "aleja", "amplia", "reduce", "gira",
    "rota", "recorta", "recarga", "refresca", "deshaz", "rehaz", "dale", "metete", "averigua", "averiguame", "consulta",
    "consultame", "encuentra", "encuentrame", "cuentame", "leelo", "traducelo", "publica", "sigueme", "transcribe", "arregla",
    "arreglalo", "termina", "terminalo", "escoge", "clasifica", "compara", "convierte", "dile", "diles", "decile", "exporta", "anota", "apunta",
    "ingresa", "ingreses", "apuntame", "pasame", "pasalo", "salte", "ubica", "ubicate", "enfoca", "oculta", "esconde", "despliega", "utiliza", "usa",
];

/// Lo mismo en los otros idiomas con lista (y las que comparten con el español, que allí solo están en la suya).
const MAS_VERBOS: &[(Idioma, &[&str])] = &[
    (Idioma::Es, VERBOS_ES),
    (Idioma::En, &[
        "check", "fix", "investigate", "confirm", "apply", "test", "try", "build", "compile", "register", "navigate", "fill", "replace", "insert",
        "summarize", "highlight", "zoom", "undo", "redo", "refresh", "reload", "compare", "convert", "export", "import", "hide", "rotate", "crop",
        "enter", "lower", "raise", "increase", "decrease", "clear", "pick", "choose", "give me", "get me", "look up", "log in", "sign in",
    ]),
    (Idioma::Fr, &[
        "execute", "corrige", "verifie", "confirme", "applique", "teste", "essaie", "navigue", "remplis", "remplace", "insere", "resume",
        "selectionne", "clique", "deplace", "change", "augmente", "diminue", "reduis", "agrandis", "actualise", "compare", "convertis", "trouve",
        "donne moi", "ajoute", "commence", "reprends", "continue", "passe", "affiche", "tape",
    ]),
    (Idioma::It, &[
        "copia", "seleziona", "clicca", "sposta", "cambia", "aumenta", "riduci", "ingrandisci", "aggiorna", "correggi", "controlla", "verifica",
        "conferma", "applica", "prova", "esegui", "riempi", "sostituisci", "inserisci", "riassumi", "trova", "dammi", "crea", "calcola", "rispondi",
        "continua", "scorri", "togli", "usa",
    ]),
    (Idioma::De, &[
        "klick", "klicke", "wahle", "wahl", "verschieb", "andere", "erhohe", "reduziere", "aktualisiere", "korrigiere", "prufe", "bestatige",
        "teste", "fuhre", "full", "ersetze", "fuge", "finde", "gib mir", "kopiere", "fasse", "scroll", "navigiere", "markiere", "vergleiche",
    ]),
    (Idioma::Pt, &[
        "abre", "abra", "abrir", "busca", "busque", "mostra", "mostre", "copia", "copie", "seleciona", "selecione", "clica", "clique", "envia", "envie",
        "apaga", "apague", "elimina", "minimiza", "maximiza", "ativa", "desativa", "muda", "mude", "move", "mova", "corrige", "corrija", "verifica",
        "verifique", "confirma", "confirme", "aplica", "testa", "teste", "executa", "execute", "preenche", "preencha", "resume", "insere", "encontra",
        "responde", "responda", "me mostra", "me diz", "calcula", "aumente", "abaixe", "desenhe", "escreva", "coloque", "toque", "ponha", "continua",
    ]),
];

/// Lo que solo se entiende viendo a qué se refiere: «cierra eso» se le dice a cualquiera.
const SENALA: &[&str] = &[
    "eso", "esto", "ese", "esa", "este", "esta", "esos", "esas", "aquello", "ahi", "aqui", "todo", "ya", "por", "favor", "la", "lo", "el", "that", "this",
    "it", "there", "here", "please", "ca", "cela", "questo", "quello", "das", "isso", "isto",
];

/// Palabras de la lista de verbos que casi siempre son otra cosa al empezar una frase («para mí lo mejor…», «programa de
/// televisión», «toma mucho tiempo»): solo valen con una de estas detrás. Las órdenes conocidas («para») van aparte.
const SOLO_CON: &[(&str, &[&str])] = &[
    ("para", &[]),
    ("programa", &["una", "un", "el", "la", "mi"]),
    ("toma", &["nota", "una", "un"]),
    ("captura", &["la", "una", "esta", "esto"]),
    ("sal", &["de", "del"]),
    ("saca", &["una", "un", "la", "el", "esto", "eso"]),
    ("di", &["algo", "hola", "lo", "me"]),
    ("crees", &["una", "un"]),
    ("llama", &["a", "al"]),
    ("lleva", &["el", "la", "eso", "esto"]),
    ("marca", &["la", "el", "esa", "ese", "esta", "todo", "todas"]),
    ("prueba", &["de", "a", "con", "otra", "el", "la", "eso"]),
    ("dale", &["clic", "click", "a", "al", "doble", "enter"]),
    ("sigue", &["con", "bajando", "subiendo", "la", "el", "ahi", "asi"]),
    ("vuelve", &["a", "al"]),
    ("regresa", &["a", "al"]),
    ("resume", &["el", "la", "esto", "eso", "este", "esta"]),
    ("completa", &["el", "la", "los", "las", "eso", "esto"]),
    ("consulta", &["el", "la", "los", "las", "en"]),
    ("entra", &["a", "al", "en"]),
    ("ve", &["a", "al", "hacia", "hasta", "por", "abriendo", "bajando", "examinando", "revisando", "buscando", "de"]),
    ("usa", &["el", "la", "un", "una", "los", "las"]),
    ("cambia", &["el", "la", "los", "las", "a", "al", "de", "ese", "esa", "eso", "mi"]),
    // Inglés
    ("look", &["for", "up"]),
    ("find", &["me", "the", "a", "out", "my"]),
    ("go", &["to", "back", "ahead", "down", "up"]),
    ("make", &["a", "it", "the", "me"]),
    ("set", &["a", "the", "my", "up"]),
    ("run", &["the", "it", "this", "that"]),
    ("tell", &["me"]),
    ("show", &["me", "the"]),
    ("change", &["the", "my", "it", "this"]),
    ("call", &["mom", "dad", "my"]),
];

/// Lo que se dice justo antes de la orden sin cambiarla.
const DELANTE: &[&str] = &[
    // español
    "muy bien", "a ver", "ahora si", "por favor", "vale", "ok", "okay", "bueno", "oye", "ahora", "y", "entonces", "listo", "ya",
    "pues", "bien", "perfecto", "exactamente", "exacto", "genial", "excelente", "super", "claro", "eh", "ah", "luego", "despues",
    "tambien", "mira", "no", "si", "hey", "eso", "gracias", "primero", "por ultimo", "porfa", "pero", "mejor", "mas bien", "por ahora", "o",
    // inglés
    "all right", "alright", "very good", "now", "and", "then", "well", "so", "please", "great", "good", "nice", "next", "also", "first",
    "just", "yes",
    // francés, italiano, alemán, portugués
    "tres bien", "maintenant", "et", "alors", "bon", "ensuite", "puis", "s il te plait", "molto bene", "ora", "adesso", "allora", "poi",
    "e", "per favore", "sehr gut", "gut", "jetzt", "und", "dann", "also", "so", "bitte", "muito bem", "agora", "entao", "depois", "bom", "certo",
];

/// Peticiones completas al empezar la frase, en cada idioma.
const PETICIONES: &[&str] = &[
    "necesito que", "quiero que", "quisiera que", "me gustaria que", "te pido que", "ayudame", "hazme el favor", "me puedes", "me podrias",
    "puedes", "podrias", "puede", "podria", "tienes que", "tenes que", "can you", "could you", "would you", "will you", "i need you to",
    "i want you to", "i d like you to", "help me", "you have to", "peux tu", "pourrais tu", "tu peux", "j ai besoin que", "je veux que",
    "aide moi", "puoi", "potresti", "ho bisogno che", "voglio che", "aiutami", "kannst du", "konntest du", "ich mochte dass du", "hilf mir",
    "voce pode", "pode", "preciso que", "quero que", "me ajuda",
];

/// Peticiones que hablan de «nosotros» o del público, no de ella («quiero que hagamos una segunda prueba»).
const DE_NOSOTROS: &[&str] = &[
    "veamos", "hagamos", "vean", "entiendan", "sepan", "podamos", "usemos", "utilicemos", "vayamos", "hablemos", "probemos", "vengas",
    "ustedes", "we",
    // Diálogos («quiero que me prometas algo», de una película, el 22-12): se le dice a una persona.
    "me prometas", "me jures", "me perdones", "me creas", "me ames", "me beses", "seas feliz",
];

/// Lo mismo en frío; recién atendida, «necesito que se vea más realista» habla de lo que acaba de hacer (28-12).
const DE_LO_HECHO: &[&str] = &["se vea", "esten"];

/// Cómo se pide un cambio a lo recién hecho, sin repetir de qué se habla («más realista», «que sea de noche», «otra vez»).
const CAMBIOS: &[&str] = &[
    "que sea", "que sean", "que tenga", "que tengan", "que se vea", "que se vean", "que quede", "que queden", "que diga", "que salga", "que no se vea",
    "mas", "menos", "un poco mas", "un poco menos", "mucho mas", "otra vez", "de nuevo", "asi no", "no tan", "le falta", "le faltan", "te falto",
    "make it", "more", "less", "a bit more", "a little more", "a bit less", "again", "bigger", "smaller", "try again", "not so", "not that",
    "plus", "moins", "un peu plus", "un peu moins", "encore une fois", "pas si", "piu", "meno", "un po piu", "di nuovo", "un altra volta",
    "mehr", "weniger", "etwas mehr", "noch mal", "nochmal", "nicht so", "mais", "um pouco mais", "de novo", "outra vez", "que fique", "que seja",
];
/// Empiezan igual y son charla.
const NO_CAMBIAN: &[&str] = &["mas o menos", "mas tarde", "mas adelante", "mas de", "menos mal", "menos de", "more or less", "more than", "less than", "plus tard", "piu tardi", "piu o meno", "mais ou menos", "mais tarde", "mehr oder weniger", "que sea lo que"];

/// Peticiones a medias o deseos: podrían ser para ella.
const DESEOS: &[&str] = &[
    "quiero", "quisiera", "me gustaria", "necesito", "i want", "i need", "i d like", "i would like", "je veux", "je voudrais", "j ai besoin",
    "voglio", "vorrei", "ho bisogno", "ich will", "ich mochte", "ich brauche", "quero", "queria", "gostaria", "preciso",
];

/// Preguntas que se le hacen a un asistente.
const PREGUNTAS: &[&str] = &[
    "que hora", "que dia", "que fecha", "a cuanto esta", "cuanto es", "cuanto son", "que tiempo hace", "que clima", "como esta el clima",
    "como esta el tiempo", "va a llover", "cual es la capital", "cuantos grados", "que hay en la pantalla", "que dice ahi",
    "que dice la pantalla", "what time", "what day", "what s the time", "what s the weather", "how s the weather", "how much is",
    "what does it say", "will it rain", "quelle heure", "quel temps", "quel jour", "combien font", "che ore sono", "che ora e", "che tempo",
    "quanto fa", "wie spat", "wie viel uhr", "wie ist das wetter", "wie viel ist", "que horas", "como esta o tempo", "quanto e",
];

/// Hablando ya con ella, lo que solo se le dice a quien te está atendiendo: pedirle su opinión o decirle que no se
/// entendió. («¿Tú crees que esta factura está bien?» se tomó por charla el 22-12 y pareció que se había colgado.)
const LE_PREGUNTA: &[&str] = &[
    "tu crees", "crees", "creerias", "tu creerias", "usted cree", "opinas", "que opinas", "tu que opinas", "que piensas", "tu que piensas", "piensas",
    "que crees", "tu que crees", "te parece", "que te parece", "como ves", "como lo ves", "como la ves", "que me recomiendas", "me recomiendas",
    "que me aconsejas", "que harias", "tu que harias", "sera que", "no entendi", "no entiendo", "no te entendi", "no te entiendo",
    "no me quedo claro", "me explicas", "me puedes explicar", "que significa", "que quiere decir", "a que te refieres", "por que dices",
    "do you think", "what do you think", "you think", "i don t understand", "i didn t understand", "what does it mean", "what do you mean",
    "tu crois", "tu penses", "qu en penses tu", "je ne comprends pas", "je n ai pas compris", "pensi", "credi", "cosa ne pensi", "che ne pensi",
    "non capisco", "non ho capito", "glaubst du", "denkst du", "meinst du", "was denkst du", "was meinst du", "ich verstehe nicht",
    "ich habe das nicht verstanden", "voce acha", "acha que", "o que voce acha", "nao entendi", "nao entendo",
];
/// Lo mismo en mitad de la frase («y esa factura crees que está bien»).
const LE_HABLA: &[&str] = &["crees", "creerias", "opinas", "piensas", "recomiendas", "aconsejas"];

/// Saludarla o comprobar que está («hola», «¿me escuchas?», «¿estás ahí?»), con cualquier relleno alrededor.
const SALUDOS: &[&str] = &[
    "hola", "me escuchas", "me oyes", "escuchas", "oyes", "me estas escuchando", "me estas oyendo", "estas ahi", "sigues ahi", "estas despierta", "estas despierto", "sigues viva",
    "hello", "hi", "can you hear me", "do you hear me", "are you there", "are you listening", "bonjour", "salut", "tu m entends", "tu es la",
    "ciao", "mi senti", "ci sei", "hallo", "horst du mich", "bist du da", "ola", "voce me ouve", "esta me ouvindo", "voce esta ai",
    "مرحبا", "هل تسمعني", "नमस्ते", "こんにちは", "もしもし", "聞こえる", "你好", "你在吗", "听得到吗", "안녕하세요", "들려", "привет", "ты меня слышишь",
];
const RELLENO: &[&str] = &["oye", "hey", "eh", "ey", "alo", "buenas", "y", "pero", "que", "si", "ya", "tu", "bueno", "a ver"];

/// ¿Solo la saluda, la llama o comprueba que sigue ahí? Se contesta en el acto, sin la IA.
pub fn saluda(texto: &str, asistente: &str) -> bool {
    let nombre = normalizar(asistente);
    let n = con_su_nombre(normalizar(texto), &nombre);
    let mut r = n.trim();
    let mut llama = false;
    while !r.is_empty() {
        let quita = |v: &str| r.strip_prefix(v).filter(|q| !v.is_empty() && (q.is_empty() || q.starts_with(' '))).map(str::trim_start);
        if let Some(q) = quita(&nombre).or_else(|| SALUDOS.iter().find_map(|s| quita(s))) {
            (r, llama) = (q, true);
        } else if let Some(q) = RELLENO.iter().find_map(|s| quita(s)) {
            r = q;
        } else {
            return false;
        }
    }
    llama
}

/// Cómo empieza lo que se cuenta a otras personas (o a una cámara).
const NARRA: &[&str] = &[
    // español
    "fijate", "fijense", "vamos a", "vamos", "veamos", "vemos", "tenemos", "estamos", "aqui", "ahi", "alli", "yo", "nosotros", "ustedes", "el",
    "la", "los", "las", "lo", "un", "una", "es", "esto", "esta", "este", "ese", "esa", "esos", "estas", "son", "era", "fue", "hay", "hola", "buenas",
    "buenos", "basicamente", "simplemente", "porque", "pero", "cuando", "como", "con", "en", "de", "por", "para", "si", "que", "se",
    "le", "les", "me", "te", "mi", "mis", "tu", "su", "sus", "nos", "aunque", "incluso", "creo", "pienso", "digamos", "o", "solo", "asi",
    "entonces", "todo", "todos", "cada", "bastante", "muy", "mucho", "ayer", "hoy", "manana", "ella", "ellos", "ha", "he", "habia", "va", "van",
    "voy", "estoy", "estaba", "tengo", "tenia", "dice", "dijo", "dije", "sabes", "sabias", "imaginate", "miren", "oigan", "increible", "obviamente",
    // inglés
    "the", "this", "that", "these", "those", "it", "i", "we", "he", "she", "they", "you", "there", "here", "is", "are", "was", "were", "because",
    "but", "when", "let s", "basically", "in", "on", "at", "for", "with", "my", "your", "our", "if", "as", "hello", "hi", "everyone", "a", "an",
    // francés
    "le", "les", "je", "nous", "il", "elle", "ils", "on", "c est", "ce", "cette", "mais", "parce", "quand", "dans", "pour", "voila", "voici",
    "bonjour", "salut", "une", "des", "du", "au",
    // italiano
    "il", "gli", "io", "noi", "lui", "lei", "loro", "questo", "questa", "sono", "ma", "perche", "quando", "per", "ciao", "ecco", "nel", "c e",
    // alemán
    "der", "die", "das", "ich", "wir", "er", "sie", "es", "ihr", "ist", "sind", "war", "aber", "weil", "wenn", "hier", "da", "ein", "eine", "im", "mit",
    "hallo", "dieser", "diese",
    // portugués
    "os", "as", "eu", "nos", "ele", "eles", "elas", "isso", "isto", "mas", "quando", "aqui", "ola", "um", "uma", "no", "na", "do", "da", "foi",
];

/// Comentarios que se dicen solos.
const COMENTARIOS: &[&str] = &[
    "muy bien", "perfecto", "exactamente", "exacto", "claro", "claro esta", "listo", "sencillo", "genial", "excelente", "increible", "que bueno",
    "que bien", "que chevere", "chevere", "bacano", "que bacano", "super", "ok", "okay", "vale", "bueno", "bien", "a ver", "ya", "si", "no", "oh", "ah",
    "eh", "wow", "uy", "ay", "mmm", "hm", "aja", "ya casi", "ahi va", "eso", "eso es", "entonces", "verdad", "mira", "mire", "oye", "no hay problema", "de nada",
    "very good", "great", "perfect", "nice", "good", "cool", "awesome", "amazing", "right", "exactly", "yeah", "yes", "well", "so", "all right",
    "tres bien", "parfait", "super", "voila", "molto bene", "perfetto", "bene", "sehr gut", "perfekt", "genau", "gut", "muito bem", "perfeito",
    "otimo", "legal",
];

/// En mitad de una frase, señal de que se le pide algo.
const PIDEN: &[&str] = &[
    "necesito", "quiero", "puedes", "podrias", "cierras", "abres", "envias", "guardas", "pones", "quitas", "buscas", "escribes", "avisas", "avisame",
    "dices", "lees", "borras", "cambias", "haces", "enviarlo", "please", "need",
];

/// Se le habla a varias personas (o a una cámara), no a ella.
const PUBLICO: &[&str] = &["ustedes", "han", "hablamos", "suscribanse", "muchachos", "chicos", "amigos", "guys", "everybody"];

/// Verbos de decir: lo que va detrás se cuenta, no se pide («le dije abre la aplicación»).
const CUENTA: &[&str] = &[
    "dije", "dijo", "decir", "diciendo", "decia", "dicho", "decirle", "pedi", "pido", "pedirle", "llamado", "said", "says", "told", "saying",
    "dit", "disant", "detto", "dicendo", "gesagt", "sagte", "disse", "dizendo",
];

/// Cómo empiezan (o acaban) las órdenes en los idiomas que no van por verbos sueltos.
const EMPIEZAN: &[(Idioma, &[&str])] = &[
    (Idioma::Zh, &["打开", "关闭", "关掉", "播放", "搜索", "搜一下", "写", "画", "帮我", "请", "给我", "把", "显示", "暂停", "删除", "保存", "发送", "翻译", "告诉我"]),
    (Idioma::Ar, &["افتح", "اغلق", "أغلق", "شغل", "شغّل", "ابحث", "اكتب", "ارسم", "احفظ", "احذف", "ارسل", "أرسل", "ترجم", "اعرض", "اوقف", "أوقف", "من فضلك", "اريدك", "أريدك", "هل يمكنك"]),
];
const ACABAN: &[(Idioma, &[&str])] = &[
    (Idioma::Ja, &["して", "てください", "て下さい", "てくれ", "てくれる", "てほしい", "開いて", "閉じて", "かけて", "描いて", "書いて", "探して", "見せて", "教えて", "止めて", "消して", "送って"]),
    (Idioma::Ko, &["해 줘", "해줘", "줘", "주세요", "줄래", "주실래요", "열어", "닫아", "틀어", "찾아봐", "그려", "써", "보여줘", "알려줘"]),
    (Idioma::Hi, &["करो", "कर दो", "कर दीजिए", "करें", "कीजिए", "खोलो", "खोल दो", "चलाओ", "चला दो", "लिखो", "बनाओ", "दिखाओ", "बताओ", "ढूंढो", "भेजो"]),
];

/// ¿Qué parte de lo oído es para ella? `reciente`: se acaba de hablar con ella (la conversación sigue abierta).
/// `suena`: hay música o un vídeo sonando. Sin haber hablado con ella no vale lo que se dice a cualquiera y tendría
/// efecto sin más («cierra eso», «siguiente», «ciérrate»): ahí hace falta su nombre.
pub fn juzgar(texto: &str, asistente: &str, idioma: Idioma, reciente: bool, suena: bool) -> Juicio {
    let frases = oraciones(texto);
    // Su nombre al empezar una frase: desde ahí, todo es para ella.
    if let Some(i) = frases.iter().position(|f| empieza_con_nombre(f, asistente)) {
        return Juicio::Orden(frases[i..].join(" "));
    }
    let partes: Vec<(String, Parte)> = frases
        .iter()
        .map(|f| match parte(f, asistente, idioma, reciente, suena) {
            // Una orden tras la última coma («…y ya está cargando, abre la tienda»).
            Parte::Orden | Parte::Pide => (f.clone(), parte(f, asistente, idioma, reciente, suena)),
            otra => match tras_la_coma(f, asistente, idioma, reciente, suena) {
                Some(cola) => (cola, Parte::Orden),
                None => (f.clone(), otra),
            },
        })
        .collect();
    let junta = |desde: usize| {
        // Un dictado va entero; en lo demás, la charla del final sobra («…Muy bien, aquí estamos.»).
        let dictado = necesita_letra_exacta(&partes[desde].0);
        let hasta = if dictado { partes.len() } else { partes.iter().rposition(|p| p.1 != Parte::Charla).map_or(desde, |i| i.max(desde)) + 1 };
        // Lo que va en medio sí («Abre Visual Studio. Tengo una sesión de ventas. Ya está abierta.»), menos los «muy bien».
        let comenta = |f: &str| COMENTARIOS.contains(&normalizar(f).trim());
        let dichas: Vec<&str> = partes[desde..hasta].iter().filter(|p| dictado || !comenta(&p.0)).map(|p| p.0.trim()).collect();
        dichas.join(" ")
    };
    if let Some(i) = partes.iter().position(|p| p.1 == Parte::Orden) {
        return Juicio::Orden(junta(i));
    }
    match partes.iter().position(|p| p.1 == Parte::Pide) {
        Some(i) => Juicio::Duda { texto: junta(i), pide: true },
        // Una duda metida en una explicación larga es parte de la explicación.
        None => match partes.iter().position(|p| p.1 == Parte::Duda) {
            Some(i) if palabras(texto) <= if reciente { 30 } else { 14 } => Juicio::Duda { texto: junta(i), pide: false },
            _ => Juicio::Charla,
        },
    }
}

/// ¿Dice algo que se pueda contestar? «Muy bien», «ajá» y las palabras sueltas, no.
pub fn dice_algo(texto: &str) -> bool {
    let cjk = texto.chars().filter(|&c| crate::locales::es_cjk(c)).count();
    let n = normalizar(texto);
    (palabras(texto) >= 3 || cjk >= 5) && !COMENTARIOS.contains(&n.trim()) && !COMENTARIOS.contains(&sin_delante(n.trim()))
}

fn palabras(texto: &str) -> usize {
    texto.split_whitespace().count()
}

/// Las oraciones de lo oído, con su puntuación (el oído la pone). Un punto entre letras («youtube.com», «3.5») no corta.
fn oraciones(texto: &str) -> Vec<String> {
    let letras: Vec<char> = texto.chars().collect();
    let (mut frases, mut actual) = (Vec::new(), String::new());
    for (i, &c) in letras.iter().enumerate() {
        actual.push(c);
        let corta = match c {
            '。' | '！' | '？' | '।' => true,
            '.' | '!' | '?' | '…' | '؟' | ';' => letras.get(i + 1).is_none_or(|s| s.is_whitespace()),
            _ => false,
        };
        if corta {
            frases.push(std::mem::take(&mut actual));
        }
    }
    frases.push(actual);
    frases.into_iter().map(|f| f.trim().to_string()).filter(|f| f.chars().any(char::is_alphanumeric)).collect()
}

/// La cola de la frase desde la primera coma tras la que hay una orden clara, si lo de delante no cuenta lo que
/// alguien dijo.
fn tras_la_coma(frase: &str, asistente: &str, idioma: Idioma, reciente: bool, suena: bool) -> Option<String> {
    for (i, c) in frase.char_indices().filter(|(_, c)| matches!(c, ',' | ':' | '，' | '、')) {
        let (antes, cola) = (normalizar(&frase[..i]), frase[i + c.len_utf8()..].trim());
        if antes.split(' ').any(|p| CUENTA.contains(&p)) {
            return None;
        }
        if palabras(cola) >= 2 && parte(cola, asistente, idioma, reciente, suena) == Parte::Orden {
            return Some(cola.to_string());
        }
    }
    None
}

/// «Quiero que hagamos…», «necesito que ustedes…»: detrás del «que» no está ella.
fn de_nosotros(r: &str, reciente: bool) -> bool {
    let mut p = r.split(' ').skip_while(|p| *p != "que");
    p.next();
    let detras = p.collect::<Vec<_>>().join(" ");
    empieza(&detras, DE_NOSOTROS) || !reciente && empieza(&detras, DE_LO_HECHO)
}

fn empieza(frase: &str, lista: &[&str]) -> bool {
    lista.iter().any(|v| frase.strip_prefix(v).is_some_and(|r| r.is_empty() || r.starts_with(' ')))
}

/// La frase sin lo que se dice delante de una orden («muy bien, ahora abre…» → «abre…»).
fn sin_delante(n: &str) -> &str {
    let mut r = n;
    while let Some(corta) = DELANTE.iter().filter_map(|d| r.strip_prefix(d)?.strip_prefix(' ')).min_by_key(|r| r.len()) {
        r = corta;
    }
    r
}

fn parte(frase: &str, asistente: &str, idioma: Idioma, reciente: bool, suena: bool) -> Parte {
    let n = normalizar(frase);
    let n = n.trim();
    if n.is_empty() || COMENTARIOS.contains(&n) || COMENTARIOS.contains(&sin_delante(n)) {
        return Parte::Charla;
    }
    if pide_cerrarse(frase, asistente) || pide_dormirse(frase, asistente) {
        return if reciente { Parte::Orden } else { Parte::Charla };
    }
    // «Mira cómo lo hace» comenta; «mira en promociones», «mira si llegó» pide.
    if idioma == Idioma::Es && empieza(n, &["mira en", "mira si", "mira a ver", "mira que hay"]) {
        return Parte::Orden;
    }
    let r = sin_delante(n);
    let cuantas = palabras(r);
    let mut trozos = r.split(' ');
    let (primera, segunda) = (trozos.next().unwrap_or_default(), trozos.next().unwrap_or_default());
    let (cuenta, pregunta) = (r.split(' ').any(|p| CUENTA.contains(&p)), frase.contains(['?', '？', '؟']));

    // Lo que se cumple aquí mismo: abrir, cerrar, buscar, la música y el volumen.
    // («va a ver…» no es «ve a…»: cuenta lo que hace otro.)
    if let Some(i) = intencion(frase, asistente).filter(|_| !matches!(primera, "va" | "van" | "voy" | "se" | "yo") && !empieza(r, &["vamos a ver"])) {
        let ajena = match &i {
            _ if reciente => false,
            Intencion::Local(AccionLocal::Cerrar { nombre } | AccionLocal::CerrarSinGuardar { nombre }) => {
                nombre.split(' ').all(|p| p.is_empty() || SENALA.contains(&p))
            }
            // «Más», «baja un poco»: en frío se le dice a cualquiera.
            Intencion::Local(AccionLocal::Pantalla(g)) => g.es_vago(),
            Intencion::Local(a) if a.es_de_medios() => !suena && r.split(' ').skip(1).all(|p| SENALA.contains(&p)),
            _ => false,
        };
        // «Abre» y «busca» también cuentan lo que hace otro: una orden conocida es corta.
        if !ajena && (cuantas <= 12 || matches!(i, Intencion::Adelanto { .. })) && !(pregunta && empieza(r, NARRA)) {
            return Parte::Orden;
        }
        if ajena {
            return Parte::Charla;
        }
    }
    if matches!(clasificar(frase, asistente, false), Dicho::Frenar | Dicho::Terminar | Dicho::Ruido) {
        return if reciente { Parte::Duda } else { Parte::Charla };
    }
    if let Some((_, o)) = paquetes::activo() {
        let ordenan = [&o.verbos, &o.abrir, &o.cerrar, &o.mostrar, &o.buscar, &o.poner, &o.quitar, &o.pausar];
        let con = |f: &str, l: &[String]| l.iter().any(|v| f.strip_prefix(v.as_str()).is_some_and(|r| r.is_empty() || r.starts_with(' ')));
        if paquete::formas(frase, asistente, o).iter().any(|f| con(f, &o.peticiones) || ordenan.iter().any(|l| con(f, l))) {
            return Parte::Orden;
        }
    }
    let del_idioma = |t: &[(Idioma, &'static [&'static str])]| t.iter().find(|(i, _)| *i == idioma).map(|(_, l)| *l);
    let crudo = frase.trim().trim_end_matches(|c: char| !c.is_alphanumeric());
    if del_idioma(EMPIEZAN).is_some_and(|l| l.iter().any(|v| crudo.starts_with(v)))
        || del_idioma(ACABAN).is_some_and(|l| l.iter().any(|v| crudo.ends_with(v)))
    {
        return Parte::Orden;
    }
    if empieza(r, PETICIONES) {
        return if de_nosotros(r, reciente) { Parte::Charla } else { Parte::Orden };
    }
    let verbo = verbos_de(idioma).iter().any(|v| empieza(r, v)) || del_idioma(MAS_VERBOS).is_some_and(|l| empieza(r, l))
        || (idioma == Idioma::Es && (verbo_con_pronombre(primera, verbos_de(idioma)) || verbo_con_pronombre(primera, &[VERBOS_ES])));
    if verbo && !(pregunta && cuantas > 6) {
        let vale = match SOLO_CON.iter().find(|(p, _)| *p == primera) {
            Some((_, detras)) => detras.contains(&segunda),
            None => true,
        };
        // «Cierra eso», «hazlo», «corre», «ciérrala, ábrela»: en frío se le dice a cualquiera.
        let suelta = |p: &str| SENALA.contains(&p) || (idioma == Idioma::Es && verbo_con_pronombre(p, verbos_de(idioma)));
        if vale && !reciente && r.split(' ').skip(1).all(suelta) {
            return Parte::Charla;
        }
        // Un recado para otra persona («dile a tu hermana que venga»): en frío no es para ella.
        if vale && !reciente && matches!(primera, "dile" | "diles" | "decile" | "explicale" | "explicales") {
            return Parte::Duda;
        }
        if vale {
            return Parte::Orden;
        }
    }
    // «¿Cuánto 12 por 15?», «¿Cuántos 12 por 15?»: el oído se come el «es».
    let empieza_en_cifra = segunda.starts_with(|c: char| c.is_ascii_digit());
    if (primera == "cuanto" && r.chars().any(|c| c.is_ascii_digit())) || (primera == "cuantos" && empieza_en_cifra) {
        return Parte::Pide;
    }
    if PREGUNTAS.iter().any(|p| empieza(r, &[*p])) && cuantas <= 14 {
        return Parte::Pide;
    }
    if reciente && !pregunta && !cuenta && cuantas <= 12 && empieza(r, CAMBIOS) && !empieza(r, NO_CAMBIAN) {
        return Parte::Pide;
    }
    if empieza(r, DESEOS) && cuantas <= 14 && !de_nosotros(r, reciente) {
        return Parte::Pide;
    }
    let publico = r.split(' ').any(|p| PUBLICO.contains(&p));
    if reciente && !publico && !cuenta {
        // En mitad de la frase, solo si no cuenta algo largo.
        if cuantas <= 30 && (empieza(r, LE_PREGUNTA) || empieza(n, LE_PREGUNTA) || (cuantas <= 20 && r.split(' ').any(|p| LE_HABLA.contains(&p)))) {
            return Parte::Pide;
        }
        // Cualquier otra pregunta en mitad de la conversación: que decida el cerebro, nunca callar sin más.
        if pregunta && cuantas <= 30 {
            return Parte::Duda;
        }
    }
    let narra = empieza(r, NARRA) || r.split(' ').any(|p| PUBLICO.contains(&p));
    if cuenta && (narra || !reciente) {
        return Parte::Charla;
    }
    // Una corrección corta sí puede ser para ella («la otra», «el de arriba», «en azul»).
    const SENALAN: &[&str] = &["la", "el", "los", "las", "en", "con", "a", "un", "una", "este", "esta", "ese", "esa", "mas", "the", "in", "on", "this", "that"];
    let corta = cuantas <= 3 && SENALAN.contains(&primera);
    if !reciente {
        return if corta || (!narra && cuantas <= 7) { Parte::Duda } else { Parte::Charla };
    }
    // Hablando con ella, perder una orden molesta más que preguntar de más: solo se deja pasar lo que cuenta algo sin
    // pedir nada por el camino («cuando te avise, lo envías» sí pide).
    let pide = !de_nosotros(r, reciente) && r.split(' ').any(|p| {
        PIDEN.contains(&p) || verbos_de(idioma).iter().any(|l| l.contains(&p) && !SOLO_CON.iter().any(|(v, _)| *v == p))
    });
    if corta || (!narra && cuantas <= 20) || (pide && cuantas <= 30) {
        return Parte::Duda;
    }
    Parte::Charla
}

/// ¿Le están repitiendo lo mismo? Compara de dos en dos letras, así vale en cualquier idioma, también sin espacios. Quien
/// repite una petición le habla a ella: una película no la repite. Lo muy corto no cuenta («sí, sí»).
pub fn repite(antes: &str, ahora: &str) -> bool {
    let pares = |t: &str| {
        let l: Vec<char> = crate::locales::normalizar(t).chars().filter(|c| c.is_alphanumeric()).collect();
        l.windows(2).map(|p| (p[0], p[1])).collect::<Vec<_>>()
    };
    let (a, mut b) = (pares(antes), pares(ahora));
    let minimo = if ahora.chars().any(crate::locales::es_cjk) { 5 } else { 12 };
    if a.len().min(b.len()) < minimo {
        return false;
    }
    let total = a.len() + b.len();
    let iguales = a.iter().filter(|p| b.iter().position(|q| q == *p).map(|i| b.swap_remove(i)).is_some()).count();
    2 * iguales * 100 >= total * 75
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn un_cambio_a_lo_recien_hecho_no_necesita_contexto() {
        for f in [
            "Necesito que se vea más realista.",
            "Necesito que se vea más realista, que sea mucho más bonito.",
            "Más realista.",
            "Que sea de noche.",
            "Un poco más grande.",
            "No, otra vez.",
            "Le falta una casa.",
        ] {
            let j = juzgar(f, "Aura", Idioma::Es, true, false);
            assert!(matches!(j, Juicio::Orden(_) | Juicio::Duda { pide: true, .. }), "{f}: {j:?}");
        }
        assert!(matches!(juzgar("Make it bigger.", "Aura", Idioma::En, true, false), Juicio::Orden(_) | Juicio::Duda { pide: true, .. }));
        // Charla de esa misma tarde, y lo mismo en frío.
        for f in ["Más o menos.", "Más tarde vamos donde la abuela.", "Yo no sé qué sería. Pues es de pronto molestando.", "O sea le están vendiendo en veinte mil."] {
            let j = juzgar(f, "Aura", Idioma::Es, true, false);
            assert!(!matches!(j, Juicio::Orden(_) | Juicio::Duda { pide: true, .. }), "{f}: {j:?}");
        }
        assert_eq!(juzgar("Ciérrala, ábrela.", "Aura", Idioma::Es, false, false), Juicio::Charla);
        let j = juzgar("Necesito que se vea más realista.", "Aura", Idioma::Es, false, false);
        assert!(!matches!(j, Juicio::Orden(_)), "{j:?}");
    }

    #[test]
    fn dice_algo_que_se_puede_contestar() {
        for t in ["programación de los ciclos de la lavadora.", "the wash cycle schedule", "洗濯機の予定です"] {
            assert!(dice_algo(t), "{t}");
        }
        for t in ["Muy bien.", "ajá", "Bueno, perfecto.", "la lavadora", ""] {
            assert!(!dice_algo(t), "{t}");
        }
    }

    fn es(texto: &str, reciente: bool) -> Juicio {
        juzgar(texto, "Aura", Idioma::Es, reciente, false)
    }

    fn orden(texto: &str) -> Juicio {
        Juicio::Orden(texto.into())
    }

    #[test]
    fn los_gestos_claros_valen_en_frio_y_los_vagos_solo_conversando() {
        for t in ["Baja la página.", "Abre una pestaña nueva.", "Salta el anuncio.", "Abre el video que dice arepas."] {
            assert_eq!(es(t, false), orden(t), "{t}");
        }
        for t in ["Más.", "Baja un poco.", "Otra vez."] {
            assert_ne!(es(t, false), orden(t), "{t}");
            assert_eq!(es(t, true), orden(t), "{t}");
        }
    }

    #[test]
    fn la_orden_se_cumple_sin_nombrarla_ni_haber_hablado_antes() {
        for t in [
            "Abre Paint.", "Escribe Andrés en Paint.", "Pon música de salsa en YouTube.", "Busca vuelos a Cartagena.",
            "Crea una cuenta con datos de prueba.", "Ejecuta la aplicación.", "Ejecuta la aplicación, pero sin depurar.", "Ve a productos.",
            "Agrega un producto al carrito.", "Investiga qué pasó y corrige el error.", "Ahora haz la prueba de nuevo.", "Ahora vuelve a probar.",
            "Pon un punto de interrupción en calcular total.", "Necesito que me abras el correo.", "¿Puedes bajarle un poco al volumen?",
            "Ahora quiero que agregues dos productos al carrito.", "Dibuja un círculo rojo.", "Muy bien, ahora cierra Paint.", "Sube el volumen.",
            "Ve examinando y si encuentras el error, me avisas.", "Dale clic en aceptar.", "Dime qué dice este correo.", "Baja un poco la página.",
        ] {
            assert_eq!(es(t, false), orden(t), "«{t}»");
        }
    }

    #[test]
    fn la_explicacion_y_la_charla_se_dejan_pasar() {
        assert!(!matches!(es("No importa, papito.", true), Juicio::Orden(_)), "una llamada por teléfono, 22-12");
        let mut dudas = 0;
        for t in [
            "Hola a todos, soy Andrés y en este video les voy a mostrar mi asistente.",
            "Básicamente es un programa que controla el computador con la voz.",
            "Fíjate que estoy hablando y no hace nada, porque sabe que esto no es una orden.",
            "Muy bien, sencillo, pero eso ya lo han visto en otros videos.", "Vamos a ver qué hace.", "Mira, está revisando los registros.",
            "Es muy rápido.", "Le dije abre la aplicación y la abrió de una vez.", "Fíjate que le dije, abre la aplicación, y lo hizo.",
            "Para mí lo mejor de esto es que uno puede ir aprendiendo.", "Yo quiero que hagamos una segunda prueba.",
            "Ahora quiero que veamos otro ejemplo.", "Esta parte la voy a adelantar.", "Muy bien.", "Perfecto.", "Exactamente.",
            "Entonces, esto te permite usar la computadora por voz.", "Va a ver los errores y luego los corrige.",
            "Mi mamá llamó ayer y me dijo que venía el domingo.",
            "No tienen prisa porque el partido empieza a las ocho.", "Programa de televisión que veíamos antes en la casa.",
            "Toma mucho tiempo llegar hasta allá con este tráfico.", "El carro lo dejé donde mi hermano.", "Ella dice que va a venir más tarde con los niños.",
        ] {
            assert_eq!(es(t, false), Juicio::Charla, "«{t}» en frío");
            // Hablando con ella, alguna puede quedar en duda (se pregunta en silencio), pero nunca se cumple.
            match es(t, true) {
                Juicio::Charla => {}
                Juicio::Duda { pide: false, .. } => dudas += 1,
                otro => panic!("«{t}» hablando con ella → {otro:?}"),
            }
        }
        assert!(dudas <= 3, "{dudas} dudas: demasiadas preguntas a la IA");
    }

    #[test]
    fn la_orden_sale_sola_de_en_medio_de_la_charla() {
        for (t, o) in [
            ("Muy bien, aquí tenemos Paint. Entonces, fíjate que le estoy hablando a la cámara y no hace nada. Escribe Andrés en Paint.", "Escribe Andrés en Paint."),
            ("Oh, la aplicación dio un error. ¿Qué habrá pasado? Investiga qué pasó y corrige el error.", "Investiga qué pasó y corrige el error."),
            ("Abre la que dice ventas. Muy bien. Aquí estamos en ventas con todos los datos.", "Abre la que dice ventas."),
            ("Tenemos que esperar a que cargue un momento, abre la aplicación tienda.", "abre la aplicación tienda."),
            ("Y básicamente de eso se trata la primera parte. Abre YouTube.", "Abre YouTube."),
        ] {
            assert_eq!(es(t, true), orden(o), "«{t}»");
        }
        assert_eq!(es("Vamos a ver un ejemplo. Abre Paint.", false), orden("Abre Paint."));
        let detalle = "Abre Visual Studio. Tengo una sesión que se llama ventas. Ya está abierta.";
        assert_eq!(es(detalle, false), orden(detalle));
        // Los detalles que van detrás de la orden la acompañan.
        assert_eq!(
            es("Abre Visual Studio. La otra ventana. Muy bien.", true),
            orden("Abre Visual Studio. La otra ventana.")
        );
        // Un dictado va entero, aunque cuente algo.
        let correo = "Escribe un correo a Juan diciendo que llego tarde. Ayer estuve en el médico y me mandaron exámenes.";
        assert_eq!(es(correo, false), orden(correo));
    }

    #[test]
    fn su_nombre_manda_siempre() {
        assert_eq!(es("Estábamos hablando de eso. Aura, qué opinas del clima.", false), orden("Aura, qué opinas del clima."));
        assert_eq!(es("Aura, ciérrate.", false), orden("Aura, ciérrate."));
    }

    #[test]
    fn lo_que_si_le_pediste_sin_nombrarla_sigue_valiendo() {
        // También del registro: estas eran tuyas.
        for t in [
            "Oye ¿ puedes abrir YouTube?", "oye necesito que habra YouTube", "Puedes abrir mi WhatsApp.", "Búscame un vídeo sobre podcast paranormal.",
            "Oye, abre nuevamente la factura que tenía en el correo electrónico, por favor.", "Vale, necesito que cierres Wur.",
            "Necesito que me borre los archivos. zip.", "Ahora necesito que me crees una portada para mi video de YouTube sobre inteligencia artificial.",
            "Borrame los archivos punto zip.", "Ingresa al chat de Vane.", "No, abre Paint.", "Sí, abre Netflix.", "¿Me puedes ayudar con una factura?",
            "¿Podrías decirme la hora?", "Quiero que guardes este archivo.", "Entra a YouTube.",
        ] {
            assert!(matches!(es(t, false), Juicio::Orden(_)), "«{t}» → {:?}", es(t, false));
        }
        for t in ["Quiero ver una película de terror.", "Necesito una foto de un perro.", "Quiero escuchar salsa."] {
            assert!(matches!(es(t, false), Juicio::Orden(_) | Juicio::Duda { pide: true, .. }), "«{t}» → {:?}", es(t, false));
        }
    }

    #[test]
    fn una_pregunta_a_cualquiera_en_frio_no_va_a_ningun_lado() {
        let t = "¿Crees que mañana llueva por la tarde en Bogotá?";
        assert_eq!(es(t, false), Juicio::Charla);
        assert!(matches!(es(t, true), Juicio::Duda { .. }), "hablando con ella, sí se le pregunta");
    }

    #[test]
    fn en_frio_no_vale_lo_que_se_le_dice_a_cualquiera() {
        for t in ["Cierra eso.", "Siguiente.", "Gracias.", "Ciérrate.", "Vete a dormir.", "Para.", "Espera."] {
            assert_eq!(es(t, false), Juicio::Charla, "«{t}»");
        }
        assert!(matches!(es("Cierra eso.", true), Juicio::Orden(_)));
        assert!(matches!(es("Ciérrate.", true), Juicio::Orden(_)));
        assert!(matches!(juzgar("Siguiente.", "Aura", Idioma::Es, false, true), Juicio::Orden(_)), "con música sí");
    }

    #[test]
    fn lo_dudoso_se_le_pregunta_al_cerebro() {
        for t in ["¿Qué hora es?", "¿Cuánto 12 por 15?", "¿Cuántos 12 por 15?", "Quiero oír algo de Shakira.", "¿Cuánto es doce por quince?", "Necesito una foto de un perro."] {
            assert!(matches!(es(t, false), Juicio::Duda { pide: true, .. }), "«{t}» → {:?}", es(t, false));
        }
        // Dichas de verdad a Aura en diciembre, mal oídas o a medias: preguntar antes que perderlas.
        for t in [
            "Escrive un mensajito diciendo que te quiero mucho.", "cuando veas mi pulgar arriba en la cámara, lo envías.", "Por favor, escribis, el siguiente mensaje, viva la libertad.",
            "Todavía no, todavía no, espera.", "agregar imágenes para que sea llamativo y atractivo.",
        ] {
            assert!(matches!(es(t, true), Juicio::Duda { .. }), "«{t}» → {:?}", es(t, true));
        }
        for t in ["Pero dibuja con más detalles.", "Necesito que guarde este diseño como imagen.", "Por ahora quiero que cierres el correo.", "Mira en promociones qué hay."] {
            assert!(matches!(es(t, true), Juicio::Orden(_)), "«{t}» → {:?}", es(t, true));
        }
        for t in ["La otra.", "Confirmar pedido.", "Registrar.", "En azul."] {
            assert!(matches!(es(t, true), Juicio::Duda { pide: false, .. }), "«{t}» → {:?}", es(t, true));
        }
    }

    #[test]
    fn lo_que_se_le_pregunta_en_la_conversacion_nunca_se_calla() {
        for t in [
            "¿Tú crees que esta factura está bien?", "Tú crees que esa factura está bien.", "¿Será que esta factura está bien hecha?",
            "Y esa factura crees que está bien.", "No entendí esa parte.", "¿Qué opinas de esta factura?", "¿Tú creerías que esa factura está correcta?",
        ] {
            assert!(matches!(es(t, true), Juicio::Duda { pide: true, .. }), "«{t}» → {:?}", es(t, true));
        }
        for t in ["¿Esta factura está bien?", "¿La factura es correcta?", "¿Y ese valor de dónde sale?", "¿Ustedes?"] {
            assert_ne!(es(t, true), if t == "¿Ustedes?" { orden(t) } else { Juicio::Charla }, "«{t}»");
        }
        for t in ["Ciérralas, cerra esas ventanas.", "Adelántalo tres veces cada treinta segundos."] {
            assert!(matches!(es(t, true), Juicio::Orden(_)), "«{t}» → {:?}", es(t, true));
        }
    }

    #[test]
    fn un_saludo_o_su_nombre_se_contesta() {
        for t in ["Hola.", "Hola, hola, hola.", "Aura?", "Hola Aura.", "Oye, ¿me escuchas?", "¿Estás ahí, Aura?", "Hello?", "Hola, ¿sigues ahí?"] {
            assert!(saluda(t, "Aura"), "«{t}»");
        }
        for t in ["Hola a todos.", "Oye.", "Hola mamá, ¿cómo estás?", "Aura, abre Paint.", "Ya.", "", "¿Me escuchas lo que te digo de la casa?"] {
            assert!(!saluda(t, "Aura"), "«{t}»");
        }
    }

    #[test]
    fn en_otros_idiomas() {
        let j = |i, t| juzgar(t, "Aura", i, false, false);
        for (i, t) in [
            (Idioma::En, "Okay, now open the calculator."), (Idioma::En, "Write hello in Paint."), (Idioma::Fr, "Ouvre YouTube."),
            (Idioma::It, "Adesso apri Paint."), (Idioma::De, "Öffne Paint."), (Idioma::Pt, "Agora abre o Paint."),
            (Idioma::Ja, "円を描いてください。"), (Idioma::Zh, "帮我画一个圆。"), (Idioma::Ko, "동그라미를 그려 줘."), (Idioma::Hi, "एक गोला बनाओ।"), (Idioma::Ar, "ارسم دائرة."),
        ] {
            assert!(matches!(j(i, t), Juicio::Orden(_)), "«{t}» → {:?}", j(i, t));
        }
        for (i, t) in [
            (Idioma::En, "So this is a really interesting tool that I have been trying."), (Idioma::En, "He told me to open the door."),
            (Idioma::Fr, "C'est vraiment un outil très intéressant pour travailler."), (Idioma::It, "Questo programma è davvero molto interessante per tutti."),
            (Idioma::De, "Das ist wirklich ein sehr interessantes Programm."), (Idioma::Pt, "Isso é uma ferramenta muito interessante para trabalhar."),
        ] {
            assert_eq!(j(i, t), Juicio::Charla, "«{t}»");
        }
    }

    #[test]
    fn repetir_la_peticion_se_nota_en_cualquier_idioma() {
        assert!(repite("Necesito que dibujes un paisaje nocturno.", "Oye, necesito que dibujes un paisaje nocturno."));
        assert!(repite("Zeichne bitte eine Nachtlandschaft.", "Bitte zeichne eine Nachtlandschaft!"));
        assert!(repite("夜の風景を描いてください。", "ねえ、夜の風景を描いてください。"));
        assert!(!repite("Quiero ver el expediente del caso.", "Quería saber si usted sería tan amable."));
        assert!(!repite("Necesito que me digas la verdad.", "Necesito que dibujes un paisaje nocturno."));
        assert!(!repite("Sí, sí.", "Sí, sí."));
    }
}
