//! La conversación por voz: el micrófono queda abierto y cada frase que dices es una orden más.
//! Aquí van las reglas puras: qué frase frena lo que está haciendo, cuál termina la conversación,
//! cuál contesta a una pregunta de Sí o No y cuál es una orden.

use crate::locales::{con_su_nombre, dicho_en_el_puesto, es_cjk, normalizar, pegado};
use crate::locales::paquete;
use crate::paquetes::{self, en_lista};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dicho {
    /// «Para», «detente», «espera»…: frena lo que está haciendo (y sigue escuchando).
    Frenar,
    /// «Gracias», «eso es todo», «vete a dormir»…: deja de escuchar (y queda atenta a su nombre).
    Terminar,
    /// «Ciérrate», «apágate», «cierra Aura»: se cierra ella misma, sin pasar por la IA (que no se ve en la pantalla y
    /// el 22-12 fue pulsando iconos ajenos hasta cerrar otro programa).
    Cerrarse,
    /// «Sí», «dale», «no», «mejor no»: respuesta a una pregunta de permiso.
    Respuesta(bool),
    /// Una orden más.
    Orden(String),
    /// Nada que hacer (una muletilla, un carraspeo transcrito).
    Ruido,
}

// Las listas van ya normalizadas (sin tildes ni signos; «ß» → «ss», sin nukta en hindi) y sin la cortesía
// que quita `sin_muletillas` («por favor», «ください», «줘», «吧»).

const FRENAR: &[&str] = &[
    "para", "paralo", "parala", "pare", "detente", "deten", "detenlo", "alto", "basta", "ya basta", "cancela",
    "cancelalo", "cancelar", "espera", "esperate", "no sigas", "stop", "wait", "cancel", "hold on", "pare", "espere",
    "arrete", "attends", "annule",
    // italiano
    "fermati", "ferma", "fermo", "aspetta", "annulla", "smettila", "alt",
    // alemán
    "halt", "stopp", "warte", "warte mal", "abbrechen", "hor auf", "aufhoren", "moment", "moment mal",
    // hindi
    "रुको", "रुकिए", "रुक जाओ", "ठहरो", "बस", "बस करो", "रोको", "रोक दो", "रद्द करो", "स्टॉप", "एक मिनट",
    // japonés
    "止めて", "とめて", "やめて", "止まって", "ストップ", "待って", "まって", "ちょっと待って", "キャンセル", "中止", "中止して",
    // chino
    "停", "停下", "停下来", "停止", "等", "等等", "取消", "别做了", "不要做了", "停下來", "別做了",
    // coreano
    "멈춰", "그만", "그만해", "잠깐", "잠깐만", "취소", "스톱", "기다려",
];

const TERMINAR: &[&str] = &[
    "gracias", "muchas gracias", "mil gracias", "eso es todo", "eso es todo gracias", "eso seria todo", "eso seria todo gracias",
    "ya esta", "ya esta gracias", "listo gracias", "nada mas", "nada mas gracias", "adios", "chao", "hasta luego",
    "deja de escuchar", "deja de escucharme", "ya no te necesito", "thanks", "thank you", "that s all", "that is all",
    "that s all thanks", "goodbye", "bye", "stop listening", "obrigado", "obrigada", "e isso", "tchau", "merci",
    "c est tout", "merci c est tout", "au revoir",
    // italiano
    "grazie", "grazie mille", "e tutto", "e tutto grazie", "per ora e tutto", "basta cosi", "a posto cosi", "niente altro",
    "nient altro", "arrivederci", "smetti di ascoltare",
    // alemán
    "danke", "danke schon", "vielen dank", "das wars", "das war s", "das war s danke", "das ist alles", "das war alles",
    "tschuss", "auf wiedersehen", "hor auf zuzuhoren", "nichts mehr",
    // hindi
    "धन्यवाद", "शुक्रिया", "बहुत धन्यवाद", "बहुत शुक्रिया", "बस इतना ही", "बस इतना ही धन्यवाद", "और कुछ नहीं", "अलविदा",
    "सुनना बंद करो", "थैंक यू", "ठीक है धन्यवाद",
    // japonés
    "ありがとう", "ありがとうございます", "ありがとうございました", "どうもありがとう", "以上", "以上です", "それだけ", "それだけです",
    "もういいよ", "もう大丈夫", "さようなら", "バイバイ", "終わり", "おしまい", "聞かなくていいよ",
    // chino
    "谢谢", "谢谢你", "多谢", "谢谢啦", "就这些", "就这样", "没事了", "再见", "拜拜", "好了 谢谢", "就这些 谢谢", "别听了", "謝謝",
    "謝謝你", "就這樣", "再見", "沒事了",
    // coreano
    "고마워", "고마워요", "고맙습니다", "감사합니다", "감사해요", "됐어", "됐어요", "이제 됐어", "그게 다야", "그게 다예요", "이상이야",
    "이상입니다", "안녕", "잘 가", "그만 들어", "수고했어", "끝",
];

const SI: &[&str] = &[
    "si", "si hazlo", "si dale", "dale", "hazlo", "claro", "claro que si", "adelante", "de acuerdo", "ok", "okay", "vale",
    "si por favor", "yes", "yes go ahead", "go ahead", "do it", "sure", "sim", "pode", "pode fazer", "oui", "vas y",
    // italiano
    "si fallo", "fallo", "fallo pure", "certo", "va bene", "procedi", "vai", "avanti", "si grazie", "d accordo",
    // alemán
    "ja", "ja bitte", "ja mach", "ja mach das", "mach", "mach es", "mach das", "klar", "na klar", "gerne", "in ordnung", "los",
    // hindi
    "हां", "हां करो", "हां कर दो", "जी हां", "जी", "ठीक है", "बिल्कुल", "बिलकुल", "करो", "कर दो", "ओके",
    // japonés
    "はい", "お願いします", "うん", "いいよ", "いいですよ", "どうぞ", "やって", "オーケー", "了解", "ええ", "そうして",
    // chino
    "是", "是的", "好", "好的", "可以", "行", "对", "嗯", "做", "去做", "没问题", "好的 去做",
    // coreano
    "네", "예", "응", "그래", "좋아", "좋아요", "해", "네 해", "그렇게 해", "오케이", "알겠어", "그래요", "물론",
];

const NO: &[&str] = &[
    "no", "no gracias", "mejor no", "no mejor no", "no lo hagas", "no hagas nada", "no espera", "nope", "no thanks", "don t", "nao",
    "melhor nao", "non", "non merci",
    // italiano
    "meglio di no", "no meglio di no", "non farlo", "lascia stare", "lascia perdere",
    // alemán
    "nein", "nein danke", "lieber nicht", "lass es", "lass das", "mach das nicht", "nicht", "bloss nicht",
    // hindi
    "नहीं", "नहीं धन्यवाद", "नहीं रहने दो", "रहने दो", "मत करो", "ना", "जी नहीं",
    // japonés
    "いいえ", "いや", "やめて", "だめ", "ダメ", "いらない", "結構です", "大丈夫です", "しないで", "やめとく", "やめておいて",
    // chino
    "不", "不要", "不用", "不用了", "不用了 谢谢", "算了", "别", "别做", "不行", "不了", "不要了",
    // coreano
    "아니", "아니요", "아니오", "아뇨", "하지 마", "하지 마세요", "됐어", "됐어요", "싫어", "안 돼",
];

/// «Ciérrate», «apágate»: que se cierre ella misma. Nada que pueda ser el PC, otro programa o la ventana de delante.
/// (Como lo oye el oído, también: «sierrate».)
const CERRARSE: &[&str] = &[
    "cierrate", "sierrate", "cierra te", "cierrese", "cierrate por completo", "cierrate del todo", "cierrate completamente",
    "puedes cerrarte", "te puedes cerrar", "quiero que te cierres", "necesito que te cierres", "apagate", "apaguese",
    "puedes apagarte", "te puedes apagar", "quiero que te apagues", "necesito que te apagues", "desconectate", "cierra el asistente",
    "apaga el asistente",
    "close yourself", "shut yourself down", "turn yourself off", "switch yourself off", "quit yourself", "you can close",
    "you can close yourself", "you can shut down now", "close the assistant",
    "ferme toi", "eteins toi", "tu peux te fermer", "tu peux t eteindre", "ferme l assistant",
    "chiuditi", "spegniti", "puoi chiuderti", "puoi spegnerti", "chiudi l assistente",
    "schliess dich", "schalte dich aus", "schalt dich aus", "beende dich", "du kannst dich ausschalten", "du kannst dich beenden",
    "fecha te", "feche se", "se feche", "desliga te", "desligue se", "se desligue", "pode se fechar", "pode se desligar",
    "اغلق نفسك", "أغلق نفسك", "اطفئ نفسك", "أطفئ نفسك",
    "खुद को बंद करो", "खुद को बंद कर दो", "अपने आप को बंद करो", "तुम बंद हो जाओ", "बंद हो जाओ",
    "自分を閉じて", "自分を終了して", "アシスタントを終了して", "アシスタントを閉じて",
    "关闭你自己", "把你自己关了", "关掉你自己", "退出助手", "关闭助手",
    "너 자신을 종료해", "너를 종료해", "스스로 종료해", "비서 종료해", "어시스턴트 종료해",
];

/// «Cierra Aura», «cierra flexDive»: el verbo delante o detrás de su nombre.
const CERRARLA: &[&str] = &[
    "cierra", "sierra", "cierra a", "cerrar", "apaga", "apaga a", "close", "quit", "exit", "turn off", "ferme", "quitte", "eteins",
    "chiudi", "spegni", "schliess", "schliesse", "beende", "fecha", "feche", "desliga", "أغلق", "关闭", "关掉", "退出",
];
const CERRARLA_DETRAS: &[&str] = &[
    "बंद करो", "बंद कर दो", "を閉じて", "を終了して", "종료해", "닫아", "schliessen", "beenden",
];

/// «Vete a dormir», «puedes descansar»: deja la conversación y queda atenta a su nombre.
const DORMIRSE: &[&str] = &[
    "vete a dormir", "ve a dormir", "ve te a dormir", "puedes irte a dormir", "te puedes ir a dormir", "puedes ir a dormir",
    "puedes dormir", "puedes dormirte", "te puedes dormir", "duermete", "duerme", "a dormir", "vete", "puedes irte", "te puedes ir",
    "descansa", "puedes descansar", "ponte a dormir", "ponte en reposo", "quedate en reposo", "ponte en espera",
    "quedate en espera", "hasta manana", "quiero que te duermas", "quiero que te vayas a dormir",
    "go to sleep", "you can go to sleep", "you can sleep", "go back to sleep", "sleep", "you can go", "you can rest", "take a rest",
    "va dormir", "va te coucher", "tu peux aller dormir", "tu peux dormir", "endors toi", "repose toi", "tu peux te reposer",
    "vai a dormire", "puoi andare a dormire", "puoi dormire", "dormi", "riposati", "puoi riposare", "puoi andare",
    "geh schlafen", "du kannst schlafen gehen", "du kannst schlafen", "schlaf", "ruh dich aus", "du kannst dich ausruhen",
    "du kannst gehen",
    "vai dormir", "pode ir dormir", "podes ir dormir", "pode dormir", "dorme", "descanse", "pode descansar", "pode ir",
    "اذهب للنوم", "اذهبي للنوم", "نم", "نامي", "يمكنك النوم", "ارتح",
    "सो जाओ", "तुम सो सकते हो", "तुम सो सकती हो", "अब सो जाओ", "आराम करो", "जाओ सो जाओ",
    "寝て", "もう寝て", "寝ていいよ", "もう寝ていいよ", "おやすみ", "おやすみなさい", "休んで", "休んでいいよ", "スリープして",
    "去睡觉", "去睡吧", "睡吧", "睡觉吧", "你可以睡了", "去休息", "去休息吧", "休息吧", "晚安",
    "자", "자러 가", "이제 자", "이제 자도 돼", "자도 돼", "쉬어", "이제 쉬어", "잘 자",
];

/// Lo que rodea a «ciérrate» o «vete a dormir» sin cambiarlo («y ya puedes irte a dormir, muchas gracias»).
const DELANTE: &[&str] = &[
    "y", "ya", "ahora", "ahora si", "bueno", "listo", "perfecto", "vale", "ok", "okay", "oye", "entonces", "pues", "bien",
    "por favor", "gracias", "muchas gracias", "eso es todo", "and", "now", "alright", "thanks", "thank you", "please", "et",
    "maintenant", "merci", "e", "ora", "adesso", "grazie", "und", "jetzt", "danke", "bitte", "agora", "obrigado", "obrigada",
    "ठीक है", "अब", "धन्यवाद", "ありがとう", "じゃあ", "もう", "好了", "谢谢", "이제", "고마워",
];
const DETRAS: &[&str] = &[
    "por favor", "muchas gracias", "mil gracias", "gracias", "ya", "ahora", "por hoy", "por ahora", "un rato", "please",
    "thank you", "thanks", "now", "for now", "s il te plait", "merci", "maintenant", "grazie", "per favore", "adesso", "ora",
    "bitte", "danke", "jetzt", "obrigado", "obrigada", "agora", "ありがとう", "谢谢", "고마워", "धन्यवाद",
];

/// La frase y cada forma más corta al quitarle lo de alrededor, una cosa cada vez.
fn formas(n: &str) -> Vec<String> {
    let mut v = vec![n.trim().to_string()];
    loop {
        let actual = v.last().map(String::as_str).unwrap_or_default();
        let corta = DELANTE
            .iter()
            .filter_map(|d| actual.strip_prefix(d)?.strip_prefix(' '))
            .chain(DETRAS.iter().filter_map(|d| actual.strip_suffix(d)?.strip_suffix(' ')))
            .min_by_key(|r| r.len())
            .map(|r| r.trim().to_string())
            .filter(|r| !r.is_empty());
        match corta {
            Some(c) => v.push(c),
            None => return v,
        }
    }
}

/// ¿Pide que se cierre ella misma?
pub fn pide_cerrarse(texto: &str, asistente: &str) -> bool {
    let nombre = normalizar(asistente);
    // El oído suele escribirlo en dos palabras.
    let n = con_su_nombre(normalizar(texto).replace("flex dive", "flexdive"), &nombre);
    // Con su nombre como lo que se cierra («cierra Aura»), antes de quitarlo.
    let suyos = [nombre.as_str(), "flexdive"];
    let la_nombra = |f: &str, propio: &str| {
        let verbo = f.strip_prefix(propio).or_else(|| f.strip_suffix(propio)).map(str::trim).unwrap_or_default();
        let delante = f.ends_with(propio);
        !verbo.is_empty()
            && ((delante && (CERRARLA.contains(&verbo) || en_lista(verbo, |o| &o.cerrar)))
                || (!delante && CERRARLA_DETRAS.contains(&verbo)))
    };
    if formas(&n).iter().any(|f| suyos.iter().any(|s| !s.is_empty() && la_nombra(f, s))) {
        return true;
    }
    let sin = sin_nombre(&n, &nombre);
    formas(&sin).iter().any(|f| CERRARSE.contains(&f.as_str()) || CERRARSE.contains(&sin_muletillas(f).as_str()))
        || dicho_en_el_puesto(texto, asistente, |o| &o.cerrarse)
}

/// ¿Pide que descanse (que deje la conversación)?
pub fn pide_dormirse(texto: &str, asistente: &str) -> bool {
    let nombre = normalizar(asistente);
    let sin = sin_nombre(&con_su_nombre(normalizar(texto), &nombre), &nombre);
    formas(&sin).iter().any(|f| DORMIRSE.contains(&f.as_str()) || DORMIRSE.contains(&sin_muletillas(f).as_str()))
        || dicho_en_el_puesto(texto, asistente, |o| &o.dormirse)
}

/// Palabras que solas no son una orden (restos de una frase cortada o de una canción de fondo).
const VACIAS: &[&str] = &[
    "de", "la", "el", "los", "las", "un", "una", "y", "e", "o", "a", "en", "que", "se", "lo", "le", "con", "por", "del",
    "al", "mi", "tu", "su", "es", "the", "of", "and", "to", "in", "is", "it", "do", "da", "le", "les", "des", "il", "di",
    "che", "per", "gli", "der", "die", "das", "und", "ein", "eine", "zu", "den", "dem", "और", "का", "की", "के", "में", "से",
    "को", "है", "तो", "ये", "वो", "の", "を", "が", "は", "に", "で", "と", "も", "て", "的", "了", "在", "和", "吗", "그", "이",
    "저", "을", "를", "은", "는", "가", "의", "에", "도",
];

/// ¿Empieza llamándolo por su nombre? («Nova, abre Word», «Oye Nova…», «Nova、メモ帳を開いて», «小新打开记事本»).
/// Con música de fondo solo cuentan esas.
pub fn empieza_con_nombre(texto: &str, asistente: &str) -> bool {
    let nombre = normalizar(asistente);
    let n = con_su_nombre(normalizar(texto), &nombre);
    if nombre.is_empty() {
        return false;
    }
    let primeras: Vec<&str> = n.split(' ').take(3).collect();
    if primeras.contains(&nombre.as_str()) {
        return true;
    }
    // Un nombre en chino, japonés o coreano va pegado a lo demás («小新打开…», «노바야…»): basta con que salga
    // entre las primeras letras.
    let junto = n.replace(' ', "");
    pegado(&nombre) && junto.find(nombre.as_str()).is_some_and(|i| junto[..i].chars().count() <= 3)
}

/// Palabras con las que una frase no termina: si la pausa llega justo después, aún vas a seguir hablando.
const SIGUE: &[&str] = &[
    "y", "e", "o", "u", "ni", "pero", "que", "de", "del", "la", "el", "los", "las", "lo", "un", "una", "unos", "unas", "en",
    "a", "al", "para", "por", "con", "sin", "como", "cuando", "si", "porque", "pues", "mi", "mis", "tu", "tus", "su", "sus",
    "me", "te", "se", "le", "les", "nos", "entonces", "tambien", "luego", "despues", "mas", "muy", "este", "esta", "ese",
    "esa", "aquel", "hasta", "desde", "sobre", "entre", "hacia", "segun", "donde", "cual", "quien", "necesito", "quiero",
    "dile", "escribe", "escribele", "pon", "abre", "busca", "the", "an", "and", "or", "but", "to", "of", "in", "on",
    "for", "with", "my", "your", "that", "if", "because", "then", "um", "uh", "eh", "mmm", "da", "do", "dos", "das", "et",
    "ou", "les", "des", "du", "pour", "avec", "mon", "ma", "mes",
    // italiano
    "ma", "che", "di", "della", "il", "gli", "i", "per", "perche", "poi", "anche", "mio", "mia", "tuo", "tua", "scrivi", "apri",
    // alemán
    "und", "oder", "aber", "dass", "der", "die", "den", "dem", "ein", "eine", "einen", "mit", "fur", "von", "wenn", "weil",
    "dann", "auch", "mein", "meine", "dein", "im", "schreib", "offne",
    // Lo que hay que hacer sin decir qué: «Necesito que me dibujes…» (26-12), «abras…», «draw…».
    "abras", "abra", "abrir", "abreme", "dibuja", "dibujes", "dibujame", "dibujar", "pinta", "pintes", "pintame", "pintar", "escribas",
    "escribir", "escribeme", "busques", "buscar", "buscame", "pongas", "ponme", "crea", "crees", "creame", "crear", "haz", "hagas",
    "hazme", "cierres", "cerrar", "mandes", "envies", "reproduzcas", "traduzcas", "draw", "open", "write", "type", "create", "make",
    "dessine", "ecris", "ouvre", "cree", "disegna", "crea", "zeichne", "schreibe", "erstelle", "desenha", "desenhe", "escreve", "escreva",
    // hindi
    "और", "या", "लेकिन", "कि", "का", "में", "को", "तो", "फिर", "अगर", "क्योंकि", "जो", "जब", "मेरा", "मेरी", "मेरे", "एक",
    // coreano
    "그리고", "그런데", "근데", "그래서", "하고", "또", "그럼", "그러면",
];

/// Finales pegados (japonés, chino, coreano) tras los que la frase sigue: «メモ帳を», «然后», «유튜브를».
const SIGUE_PEGADO: &[&str] = &[
    "を", "が", "に", "や", "けど", "けれど", "そして", "それから", "ので", "和", "跟", "还有", "然后", "但是", "因为", "所以", "或者",
    "而且", "把", "给", "를", "에게", "한테",
];

/// ¿Parece que la frase quedó a medias? («dile lo siguiente», «abre Paint y», «necesito que me», «メモ帳を»).
/// Con una pausa tras una frase así, el oído espera más antes de darla por terminada.
pub fn frase_incompleta(texto: &str) -> bool {
    let t = texto.trim();
    if t.is_empty() {
        return true;
    }
    if [',', ':', ';', '…', '-', '、', '，', '：', '；'].iter().any(|c| t.ends_with(*c)) || t.ends_with("...") {
        return true;
    }
    let n = normalizar(t);
    const LO_SIGUIENTE: &[&str] = &[
        "lo siguiente", "esto", "lo que te digo", "lo que sigue", "the following", "quanto segue", "il seguente", "la seguente",
        "folgendes", "das folgende", "निम्नलिखित", "次のとおり", "以下", "如下", "下面的", "다음과 같이", "다음 내용",
    ];
    if LO_SIGUIENTE.iter().any(|f| n.ends_with(f)) {
        return true;
    }
    // «Quiero que lo abras», «me la dibujes»: ya dijo qué.
    let mut atras = n.split(' ').rev();
    let ya_dicho = atras.nth(1).is_some_and(|p| ["lo", "la", "los", "las", "it"].contains(&p)) && n.split(' ').count() > 2;
    let verbo_solo = |u: &str| crate::paquetes::activo().is_some_and(|(_, o)| o.abrir.iter().chain(&o.buscar).any(|v| v == u));
    if ya_dicho {
        return false;
    }
    n.split(' ').next_back().is_some_and(|ultima| {
        verbo_solo(ultima) || SIGUE.contains(&ultima) || en_lista(ultima, |o| &o.sigue) || (pegado(ultima) && SIGUE_PEGADO.iter().any(|f| ultima.ends_with(f)))
    })
}

/// Lo que se dice antes de la frase y no cambia su sentido.
const MULETILLAS: &[&str] = &[
    "oye", "hey", "ok", "okay", "vale", "bueno", "eh", "ah", "mmm", "mm", "pues", "ya", "a ver", "ehi", "allora", "dunque",
    "ecco", "beh", "senti", "also", "na", "ahm", "hm", "naja", "अच्छा", "तो", "अरे", "हम्म", "उम्म", "सुनो", "あの", "えっと",
    "ええと", "ねえ", "うーん", "あー", "えー", "嗯", "呃", "啊", "哦", "那个", "喂", "嘿", "음", "어", "아", "저기", "저기요", "그",
    "야", "자",
];

/// Muletillas que en chino y japonés van pegadas a lo que sigue («嗯停下», «请停下», «ねえ待って»).
const MULETILLAS_PEGADAS: &[&str] = &["嗯", "呃", "啊", "哦", "喂", "嘿", "那个", "请", "請", "えっと", "ええと", "ねえ", "ちょっと"];

/// Cortesía al final que no cambia el sentido («por favor», «ください», «줘», «吧»).
const COLAS: &[&str] = &[
    " por favor", " please", " s il te plait", " per favore", " bitte", "ください", "下さい", "お願いします", " 주세요", "주세요",
    " 줘", "줘", "吧", "一下", "呀",
];

/// Clasifica una frase oída. `permiso`: hay una pregunta de Sí o No esperando respuesta.
pub fn clasificar(texto: &str, asistente: &str, permiso: bool) -> Dicho {
    let nombre = normalizar(asistente);
    let completa = sin_nombre(&con_su_nombre(normalizar(texto), &nombre), &nombre);
    let corta = sin_muletillas(&completa);
    let es_una = |lista: &[&str]| es(&completa, lista) || es(&corta, lista);
    if permiso {
        if es_una(SI) || dicho_en_el_puesto(texto, asistente, |o| &o.si) {
            return Dicho::Respuesta(true);
        }
        if es_una(NO) || dicho_en_el_puesto(texto, asistente, |o| &o.no) {
            return Dicho::Respuesta(false);
        }
    }
    if peso(&corta) < 2 && !es(&completa, &["no", "si", "ok"]) {
        return Dicho::Ruido;
    }
    let solo_vacias = !corta.is_empty() && corta.split(' ').all(|p| VACIAS.contains(&p));
    if let Some(d) = en_el_puesto(texto, asistente) {
        return d;
    }
    if es_una(FRENAR) || frena_insistiendo(&completa) {
        return Dicho::Frenar;
    }
    if pide_cerrarse(texto, asistente) {
        return Dicho::Cerrarse;
    }
    if es_una(TERMINAR) || pide_dormirse(texto, asistente) {
        return Dicho::Terminar;
    }
    if solo_vacias {
        return Dicho::Ruido;
    }
    if let Some(d) = paquete::dicho_parecido(texto, asistente) {
        return d;
    }
    let orden = texto.trim().trim_matches(|c: char| c == '«' || c == '»' || c == '"').trim();
    Dicho::Orden(orden.to_string())
}

/// «No, no, espera, espera, detente»: toda la frase es frenar, dicho varias veces. El 27-12 se tomó por ruido (repite la
/// misma palabra) y siguió trabajando.
fn frena_insistiendo(n: &str) -> bool {
    let del_puesto = paquetes::activo().map(|(_, o)| o);
    let mut resto = n.trim();
    let mut frenos = 0;
    while !resto.is_empty() {
        let quita = |v: &str| resto.strip_prefix(v).filter(|r| !v.is_empty() && (r.is_empty() || r.starts_with(' '))).map(str::trim_start);
        let freno = FRENAR.iter().filter_map(|v| quita(v)).min_by_key(|r| r.len());
        let freno = freno.or_else(|| del_puesto.and_then(|o| o.frenar.iter().filter_map(|v| quita(v)).min_by_key(|r| r.len())));
        if let Some(r) = freno {
            (resto, frenos) = (r, frenos + 1);
        } else if let Some(r) = ["no", "ya", "por favor", "un momento", "please", "non", "nein", "nao"].iter().find_map(|v| quita(v)).or_else(|| MULETILLAS.iter().find_map(|v| quita(v))) {
            resto = r;
        } else {
            return false;
        }
    }
    frenos > 0
}

/// Lo mismo con las listas del idioma puesto. Manda la forma más completa: «daqshekk grazzi» (maltés) es «eso es todo,
/// gracias», aunque «daqshekk» solo sea «basta».
fn en_el_puesto(texto: &str, asistente: &str) -> Option<Dicho> {
    let (_, o) = paquetes::activo()?;
    paquete::formas(texto, asistente, o).iter().find_map(|f| {
        [(&o.frenar, Dicho::Frenar), (&o.cerrarse, Dicho::Cerrarse), (&o.terminar, Dicho::Terminar), (&o.dormirse, Dicho::Terminar)]
            .into_iter()
            .find(|(lista, _)| lista.contains(f))
            .map(|(_, d)| d)
    })
}

/// Cuánto «dice» una frase: cada letra cuenta 1, y una china, japonesa o coreana 2 («停» o «네» ya son una palabra).
fn peso(frase: &str) -> usize {
    frase.chars().filter(|c| c.is_alphanumeric()).map(|c| if es_cjk(c) { 2 } else { 1 }).sum()
}

fn es(frase: &str, lista: &[&str]) -> bool {
    !frase.is_empty() && lista.contains(&frase)
}

/// La frase sin el nombre del asistente. Un nombre en chino, japonés o coreano puede ir pegado («小新停下», «노바야»).
fn sin_nombre(n: &str, nombre: &str) -> String {
    if nombre.is_empty() {
        return n.to_string();
    }
    let junto = pegado(nombre);
    n.split(' ')
        .filter_map(|p| {
            if p == nombre {
                return None;
            }
            if junto {
                if let Some(r) = p.strip_prefix(nombre).or_else(|| p.strip_suffix(nombre)) {
                    return (!r.is_empty()).then_some(r);
                }
            }
            Some(p)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn sin_muletillas(n: &str) -> String {
    let mut resto = n.trim();
    loop {
        let antes = resto;
        for m in MULETILLAS {
            if let Some(r) = resto.strip_prefix(m) {
                if r.is_empty() || r.starts_with(' ') {
                    resto = r.trim_start();
                }
            }
        }
        for m in MULETILLAS_PEGADAS {
            if let Some(r) = resto.strip_prefix(m) {
                resto = r.trim_start();
            }
        }
        if resto == antes {
            break;
        }
    }
    let mut s = resto.to_string();
    loop {
        let antes = s.len();
        for cola in COLAS {
            if let Some(r) = s.strip_suffix(cola).map(str::trim_end).filter(|r| !r.is_empty()) {
                s = r.to_string();
            }
        }
        if s.len() == antes {
            break;
        }
    }
    s
}

/// ¿Lo que oyó es su propia voz? (lo que acaba de decir, que volvió por el micrófono: «Sin problema.» justo después
/// de decir «Sin problema. Cuando quieras…»). Cuenta si al menos el 60 % de lo oído está en lo dicho; una palabra
/// a medias («llego» oído como «lleve» no, pero «en» por «entenderte» sí) también cuenta.
/// No decide sobre «sí», «no» o «para»: eso lo filtra quien la llama (`clasificar` antes).
pub fn es_eco(oido: &str, dicho: &str) -> bool {
    let (o, d) = (normalizar(oido), normalizar(dicho));
    if o.trim().is_empty() || d.trim().is_empty() {
        return false;
    }
    // Chino o japonés: sin espacios entre palabras, se compara letra a letra.
    if o.chars().any(es_cjk) {
        let letras: Vec<char> = o.chars().filter(|c| !c.is_whitespace()).collect();
        let en_lo_dicho = letras.iter().filter(|c| d.contains(**c)).count();
        return en_lo_dicho * 10 >= letras.len() * 6;
    }
    let dichas: Vec<&str> = d.split_whitespace().collect();
    let oidas: Vec<&str> = o.split_whitespace().collect();
    let encaja = |p: &str| {
        dichas.iter().any(|q| {
            *q == p || (p.chars().count() >= 2 && q.starts_with(p)) || (q.chars().count() >= 3 && p.starts_with(q))
        })
    };
    let n = oidas.iter().filter(|p| encaja(p)).count();
    n * 10 >= oidas.len() * 6
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn reconoce_su_propia_voz() {
        // Tal cual pasó el 20-12: la voz salía por los altavoces y el eco se restaba de la tele.
        assert!(es_eco("Como.", "¿Cómo?"));
        assert!(es_eco("No te lleve.", "¿Cómo? No te llego a entender. Dime qué quieres que haga."));
        assert!(es_eco("Sin problema.", "Sin problema. Cuando quieras, dime con calma qué necesitas que haga en el PC."));
        assert!(es_eco("Aquí estoy cuándo.", "Aquí estoy cuando quieras."));
        assert!(es_eco("Si, sigo sin en.", "¿Cómo? Sigo sin entenderte. Repite qué quieres que haga."));
        assert!(es_eco("好的，已经打开", "好的，已经打开记事本。"));
        // Lo que dices tú no se confunde con lo que dijo.
        assert!(!es_eco("Sí, ábrela", "¿Abro la Calculadora?"));
        assert!(!es_eco("Abre Paint", "Listo."));
        assert!(!es_eco("ahora en rojo", "Hecho, en azul."));
        assert!(!es_eco("dibuja un círculo rojo en el centro", "Listo, ya está abierto Paint."));
        assert!(!es_eco("", "Listo."));
        assert!(!es_eco("abre Word", ""));
    }

    fn c(t: &str) -> Dicho {
        clasificar(t, "Nova", false)
    }

    #[test]
    fn frases_a_medias() {
        assert!(frase_incompleta("Perfect, necesito que escribas ahi en el chat de plot, dile lo siguiente, si bien ya puede probar el"));
        assert!(frase_incompleta("Abre Paint y"));
        assert!(frase_incompleta("Dile lo siguiente:"));
        assert!(frase_incompleta("Necesito que me"));
        assert!(frase_incompleta("Necesito que me dibujes."));
        assert!(!frase_incompleta("Necesito que lo abras."));
        assert!(!frase_incompleta("Necesito que me dibujes un paisaje nocturno."));
        assert!(!frase_incompleta("Abre Paint."));
        assert!(!frase_incompleta("¿Qué hora es?"));
        assert!(!frase_incompleta("Pon un podcast de misterio en YouTube"));
    }

    #[test]
    fn frenar_con_o_sin_nombre_y_muletillas() {
        assert_eq!(c("Para."), Dicho::Frenar);
        assert_eq!(c("¡Nova, detente!"), Dicho::Frenar);
        assert_eq!(c("Oye, espera."), Dicho::Frenar);
        assert_eq!(c("Ya basta"), Dicho::Frenar);
        assert_eq!(c("Stop!"), Dicho::Frenar);
        // Repetido, tal cual lo dijo el 27-12 mientras ella seguía trabajando.
        for f in ["No, no, no, no, espera, espera, espera, espera, espera, espera, espera, no no detente, detente.", "Detente, detente.", "Para, para, por favor.", "Wait, wait, stop!"] {
            assert_eq!(c(f), Dicho::Frenar, "{f}");
        }
        for f in ["No, no, esa no, la otra.", "Espera, abre Paint.", "Para mí está bien."] {
            assert_ne!(c(f), Dicho::Frenar, "{f}");
        }
    }

    #[test]
    fn terminar() {
        assert_eq!(c("Gracias."), Dicho::Terminar);
        assert_eq!(c("Bueno, eso es todo, gracias"), Dicho::Terminar);
        assert_eq!(c("Ya está."), Dicho::Terminar);
        assert_eq!(c("Thank you!"), Dicho::Terminar);
    }

    #[test]
    fn una_orden_que_empieza_igual_no_frena_ni_termina() {
        assert_eq!(c("Para la música"), Dicho::Orden("Para la música".into()));
        assert_eq!(c("Dibuja un círculo rojo en el centro."), Dicho::Orden("Dibuja un círculo rojo en el centro.".into()));
        assert_eq!(c("Gracias, ahora ábreme Word"), Dicho::Orden("Gracias, ahora ábreme Word".into()));
    }

    #[test]
    fn si_y_no_solo_cuentan_con_una_pregunta_abierta() {
        assert_eq!(clasificar("Sí, dale.", "Nova", true), Dicho::Respuesta(true));
        assert_eq!(clasificar("Mejor no.", "Nova", true), Dicho::Respuesta(false));
        assert_eq!(clasificar("No.", "Nova", true), Dicho::Respuesta(false));
        assert_eq!(c("Sí."), Dicho::Orden("Sí.".into()));
    }

    #[test]
    fn restos_de_frase_son_ruido() {
        assert_eq!(c("de"), Dicho::Ruido);
        assert_eq!(c("De la."), Dicho::Ruido);
        assert_eq!(c("y el"), Dicho::Ruido);
        assert_eq!(c("Abre Word"), Dicho::Orden("Abre Word".into()));
    }

    #[test]
    fn el_nombre_al_principio() {
        assert!(empieza_con_nombre("Nova, abre Word", "Nova"));
        assert!(empieza_con_nombre("Oye Nova, para.", "Nova"));
        assert!(!empieza_con_nombre("Abre Word", "Nova"));
        assert!(!empieza_con_nombre("Una canción que habla de una nova estrella", "Nova"));
    }

    #[test]
    fn cerrarse_y_dormirse_sin_la_ia() {
        let a = |t: &str| clasificar(t, "Aura", false);
        // Tal cual las oyó el 22-12 (las tres fueron a la IA).
        assert_eq!(a("y ya puedes irte a dormir. Muchas gracias."), Dicho::Terminar);
        assert_eq!(a("Ciérrate."), Dicho::Cerrarse);
        for f in ["Aura, ciérrate por favor", "Sierrate", "Apágate ya", "cierra Aura", "Cierra flexDive", "Cierra Flex Dive", "Bueno, ya puedes cerrarte, gracias",
            "Close yourself", "Aura, chiuditi", "Schalte dich aus", "अपने आप को बंद करो", "关闭你自己", "flexDiveを閉じて"] {
            assert_eq!(a(f), Dicho::Cerrarse, "{f}");
        }
        for f in ["Vete a dormir", "Aura, descansa", "Duérmete", "Ya te puedes ir", "Go to sleep", "Puoi andare a dormire", "おやすみ", "去睡觉吧", "잘 자"] {
            assert_eq!(a(f), Dicho::Terminar, "{f}");
        }
        // Ni el PC, ni otro programa, ni la ventana de delante.
        for f in ["apaga el computador", "cierra eso", "ciérralo", "cierra Paint", "apaga la música", "cierra la ventana", "vete a Paint",
            "duerme el computador", "cierra el chat con Aura", "close it", "shut down the computer", "cierra la tienda de Windows"] {
            assert!(matches!(a(f), Dicho::Orden(_)), "{f}: {:?}", a(f));
        }
    }

    #[test]
    fn muletillas_sueltas_son_ruido() {
        assert_eq!(c("Eh..."), Dicho::Ruido);
        assert_eq!(c("Mmm."), Dicho::Ruido);
        assert_eq!(c(""), Dicho::Ruido);
        assert_eq!(c("Nova"), Dicho::Ruido);
        assert_eq!(c("嗯。"), Dicho::Ruido);
        assert_eq!(c("えっと…"), Dicho::Ruido);
        assert_eq!(c("음..."), Dicho::Ruido);
        assert_eq!(c("の"), Dicho::Ruido);
    }

    #[test]
    fn frenar_en_los_idiomas_nuevos() {
        for f in [
            "Fermati!", "Nova, aspetta.", "Stopp!", "Warte mal.", "Hör auf!", "रुको।", "बस करो", "止めて！", "ちょっと待って",
            "Nova、止めてください", "停！", "停下", "等一下", "请停下", "멈춰!", "잠깐만", "멈춰 줘",
        ] {
            assert_eq!(c(f), Dicho::Frenar, "{f}");
        }
        // Lo que suena se pausa con su propia orden, no frena.
        assert_eq!(c("暂停音乐"), Dicho::Orden("暂停音乐".into()));
        assert_eq!(c("Metti in pausa"), Dicho::Orden("Metti in pausa".into()));
    }

    #[test]
    fn terminar_en_los_idiomas_nuevos() {
        for f in [
            "Grazie mille!", "È tutto, grazie", "Danke schön!", "Das war's.", "धन्यवाद।", "बस इतना ही", "ありがとうございます。",
            "以上です", "谢谢！", "好了，谢谢", "고마워요", "됐어",
        ] {
            assert_eq!(c(f), Dicho::Terminar, "{f}");
        }
    }

    #[test]
    fn si_y_no_en_los_idiomas_nuevos() {
        let p = |t: &str| clasificar(t, "Nova", true);
        for f in ["Sì, fallo.", "Va bene", "Avanti!", "Ja, mach das.", "हाँ, कर दो।", "はい、お願いします。", "好的", "是", "嗯", "네", "응"] {
            assert_eq!(p(f), Dicho::Respuesta(true), "{f}");
        }
        for f in ["No, meglio di no", "Nein, danke.", "नहीं।", "रहने दो", "いいえ", "やめて", "不用了，谢谢", "算了吧", "아니요", "하지 마세요"] {
            assert_eq!(p(f), Dicho::Respuesta(false), "{f}");
        }
        // Sin pregunta abierta, «네» es una orden más (como «Sí.»).
        assert_eq!(c("네"), Dicho::Orden("네".into()));
    }

    #[test]
    fn ordenes_en_los_idiomas_nuevos() {
        assert_eq!(c("Apri Paint"), Dicho::Orden("Apri Paint".into()));
        assert_eq!(c("Grazie, ora apri Word"), Dicho::Orden("Grazie, ora apri Word".into()));
        assert_eq!(c("Ferma la musica"), Dicho::Orden("Ferma la musica".into()));
        assert_eq!(c("यूट्यूब खोलो"), Dicho::Orden("यूट्यूब खोलो".into()));
        assert_eq!(c("メモ帳を開いて"), Dicho::Orden("メモ帳を開いて".into()));
        assert_eq!(c("打开记事本"), Dicho::Orden("打开记事本".into()));
        assert_eq!(c("유튜브 열어줘"), Dicho::Orden("유튜브 열어줘".into()));
    }

    #[test]
    fn el_nombre_pegado_en_chino_japones_y_coreano() {
        assert!(empieza_con_nombre("Nova、メモ帳を開いて", "Nova"));
        assert!(empieza_con_nombre("Nova打开记事本", "Nova"));
        assert!(empieza_con_nombre("Nova야, 유튜브 열어줘", "Nova"));
        assert!(empieza_con_nombre("小新，打开记事本", "小新"));
        assert!(empieza_con_nombre("嘿小新打开记事本", "小新"));
        assert!(empieza_con_nombre("노바야 유튜브 열어줘", "노바"));
        assert!(!empieza_con_nombre("我昨天看了小新的电影", "小新"));
        assert!(!empieza_con_nombre("メモ帳を開いて", "Nova"));
        assert_eq!(clasificar("小新停下", "小新", false), Dicho::Frenar);
        assert_eq!(clasificar("노바야 멈춰", "노바", false), Dicho::Frenar);
        assert_eq!(clasificar("小新", "小新", false), Dicho::Ruido);
    }

    #[test]
    fn frases_a_medias_en_los_idiomas_nuevos() {
        assert!(frase_incompleta("Apri Paint e"));
        assert!(frase_incompleta("Schreib ihm, dass"));
        assert!(frase_incompleta("पेंट खोलो और"));
        assert!(frase_incompleta("メモ帳を"));
        assert!(frase_incompleta("打开记事本然后"));
        assert!(frase_incompleta("打开记事本，"));
        assert!(frase_incompleta("유튜브를"));
        assert!(frase_incompleta("메모장 열고 그리고"));
        assert!(!frase_incompleta("Apri Paint."));
        assert!(!frase_incompleta("Mach YouTube auf"));
        assert!(!frase_incompleta("यूट्यूब खोलो"));
        assert!(!frase_incompleta("メモ帳を開いて。"));
        assert!(!frase_incompleta("「こんにちは」って言って"));
        assert!(!frase_incompleta("打开记事本"));
        assert!(!frase_incompleta("유튜브 열어줘"));
    }

    #[test]
    fn las_listas_ya_estan_normalizadas() {
        for lista in [CERRARSE, CERRARLA, CERRARLA_DETRAS, DORMIRSE, DELANTE, DETRAS, FRENAR, TERMINAR, SI, NO, VACIAS, SIGUE, SIGUE_PEGADO, MULETILLAS, MULETILLAS_PEGADAS, COLAS] {
            for f in lista {
                assert_eq!(normalizar(f), f.trim(), "«{f}» no está normalizada");
            }
        }
    }
}
