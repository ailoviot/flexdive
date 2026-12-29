//! ¿Me hablas a mí? Con música o un vídeo sonando, lo que se cuela de su audio no puede dar órdenes, pero tú sí,
//! sin tener que decir el nombre: cualquier orden conocida (abrir, cerrar, pausar, quitar lo que suena…), cualquier
//! frase con forma de orden («cierra…», «necesito que…», «can you…») y, siempre, lo que empieza con el nombre.
//! Antes, con algo sonando, solo valía lo que empezaba con el nombre y «cierra esa canción» se ignoraba (21-12).
//! Lo que pase este filtro sin ser una orden de verdad (la letra de una canción que suena a orden) lo juzga el
//! cerebro: responde «[ruido]» y, a la segunda, se pasa a «solo con mi nombre» (`solo_con_nombre`).

use crate::conversacion::{Dicho, clasificar, empieza_con_nombre, pide_cerrarse, pide_dormirse};
use crate::Idioma;
use crate::locales::{AccionLocal, Intencion, con_su_nombre, intencion, limpiar, normalizar, paquete};
use crate::paquetes;

/// Cómo empieza una petición en cualquiera de los idiomas latinos (ya normalizado: sin tildes ni signos).
const PETICIONES: &[&str] = &[
    "necesito que", "quiero que", "quisiera que", "te pido que", "puedes", "podrias", "me puedes", "me podrias", "por favor",
    "porfa", "ayudame", "hazme el favor", "can you", "could you", "would you", "please", "i need you to", "i want you to",
    "peux tu", "pourrais tu", "s il te plait", "j ai besoin que", "puoi", "potresti", "per favore", "ho bisogno che",
    "kannst du", "konntest du", "bitte", "voce pode", "pode", "preciso que", "quero que",
];

/// Verbos con que empieza una orden (imperativo, y en español también el «que abras» ya sin el «que»).
/// Fuera los que más salen en canciones sin ser órdenes para ella («dame», «dale», «mira», «ven», «baila»,
/// «sube», «baja»): subir y bajar el volumen ya lo entienden las órdenes conocidas.
const ES: &[&str] = &[
    "abre", "abras", "abra", "abrelo", "abrela", "abreme", "abrir", "cierra", "cierre", "cierres", "cierralo", "cierrala",
    "cierrame", "cerrar", "quita", "quite", "quites", "quitalo", "quitala", "quitame", "quitar", "pon", "ponme", "ponlo",
    "ponla", "pongas", "poner", "busca", "busques", "buscame", "buscar", "reproduce", "reproduzcas", "reproduceme",
    "escribe", "escribas", "escribeme", "escribir", "dibuja", "dibujes", "dibujame", "pinta", "pintes", "borra", "borres",
    "borralo", "guarda", "guardes", "guardalo", "manda", "mandes", "mandale", "envia", "envies", "enviale", "llama", "llames",
    "llamale", "cambia", "cambies", "cambialo", "muestra", "muestrame", "muestres", "ensename", "dime", "di", "explica",
    "explicame", "crea", "crees", "creame", "haz", "hazme", "hagas", "ve", "vayas", "entra", "entres", "sal", "salte",
    "deten", "detenlo", "detengas", "para", "paralo", "parala", "pausa", "pausalo", "sigue", "continua", "repite", "lee",
    "leeme", "leas", "traduce", "traduceme", "traduzcas", "copia", "copies", "pega", "selecciona", "minimiza", "maximiza",
    "apaga", "apagues", "apagalo", "enciende", "silencia", "mueve", "muevas", "arrastra", "descarga", "descargues",
    "instala", "desinstala", "responde", "respondele", "contesta", "contestale", "agenda", "programa", "recuerdame",
    "avisame", "calcula", "organiza", "ordena", "renombra", "elimina", "eliminalo", "anade", "agrega", "saca", "graba",
    "captura", "toma", "imprime", "comparte", "reinicia", "actualiza", "activa", "desactiva", "conecta", "desconecta",
    "ajusta", "configura", "vuelve", "regresa", "salta", "adelanta", "revisa", "trae", "traeme", "llevame", "lleva",
    "presiona", "pulsa", "haz clic", "da clic", "dale clic", "selecciona", "escoge", "elige", "cancela", "acepta",
];
const EN: &[&str] = &[
    "open", "close", "play", "pause", "stop", "search", "find", "look", "write", "type", "draw", "paint", "delete", "erase",
    "save", "send", "call", "show", "tell", "explain", "create", "make", "go", "turn", "mute", "unmute", "skip", "next",
    "read", "translate", "copy", "paste", "select", "minimize", "maximize", "shut", "start", "launch", "run", "download",
    "install", "uninstall", "reply", "answer", "schedule", "remind", "calculate", "rename", "remove", "add", "take", "print",
    "share", "restart", "update", "set", "change", "move", "scroll", "click", "press", "put", "bring", "switch", "cancel",
];
const FR: &[&str] = &[
    "ouvre", "ferme", "joue", "mets", "arrete", "cherche", "ecris", "dessine", "efface", "enregistre", "envoie", "appelle",
    "montre", "dis", "explique", "cree", "fais", "va", "baisse", "monte", "coupe", "lis", "traduis", "copie", "colle", "lance",
    "telecharge", "installe", "reponds", "calcule", "supprime", "ajoute", "prends", "imprime", "partage", "annule",
];
const IT: &[&str] = &[
    "apri", "chiudi", "riproduci", "metti", "ferma", "cerca", "scrivi", "disegna", "cancella", "salva", "invia", "chiama",
    "mostra", "dimmi", "spiega", "fai", "vai", "abbassa", "alza", "leggi", "traduci", "incolla", "avvia", "scarica",
    "installa", "rispondi", "elimina", "aggiungi", "prendi", "stampa", "condividi", "annulla",
];
const DE: &[&str] = &[
    "offne", "schliess", "schliesse", "spiel", "spiele", "stopp", "such", "suche", "schreib", "schreibe", "zeichne", "losch",
    "losche", "speicher", "speichere", "schick", "sende", "ruf", "zeig", "zeige", "sag", "erklar", "erstell", "erstelle",
    "mach", "geh", "lies", "ubersetz", "kopier", "starte", "lad", "installier", "antworte", "berechne", "entfern", "nimm",
    "druck", "teil",
];
const PT: &[&str] = &[
    "fecha", "feche", "toca", "coloca", "poe", "procura", "pesquisa", "escreve", "desenha", "salva", "liga", "diz", "cria",
    "faz", "vai", "abaixa", "aumenta", "le", "traduz", "cola", "inicia", "baixa", "remove", "adiciona", "compartilha",
];

const VERBOS: &[&[&str]] = &[ES, EN, FR, IT, DE, PT];

/// Los de un idioma: sin mezclar, «va» o
/// «le» no pasan por órdenes en español.
pub(crate) fn verbos_de(idioma: Idioma) -> &'static [&'static [&'static str]] {
    match idioma {
        Idioma::Es => &[ES],
        Idioma::En => &[EN],
        Idioma::Fr => &[FR],
        Idioma::It => &[IT],
        Idioma::De => &[DE],
        Idioma::Pt => &[PT],
        _ => &[],
    }
}

/// ¿Tiene forma de orden? Empieza (tras «oye», el nombre o «por favor») con un verbo de orden, o es una petición
/// («necesito que…», «puedes…», «can you…»).
pub fn parece_orden(texto: &str, asistente: &str) -> bool {
    let crudo = normalizar(texto);
    let principio: String = crudo.split(' ').take(6).collect::<Vec<_>>().join(" ");
    if PETICIONES.iter().any(|p| format!(" {principio} ").contains(&format!(" {p} "))) {
        return true;
    }
    if en_el_puesto(texto, asistente, &principio) {
        return true;
    }
    let n = limpiar(texto, asistente);
    // «vale, cierra Paint», «bueno, abre…», «y ahora pon…»: lo de delante no esconde la orden.
    const DELANTE: &[&str] = &[
        "vale", "ok", "okay", "bueno", "oye", "ahora", "y", "entonces", "listo", "ya", "pues", "bien", "perfecto", "now",
        "and", "then", "alright", "well", "so", "maintenant", "et", "alors", "ora", "allora", "jetzt", "und", "agora", "entao",
    ];
    let palabras: Vec<&str> = n.split(' ').filter(|p| !p.is_empty()).collect();
    let saltar = palabras.iter().take(3).take_while(|p| DELANTE.contains(p)).count();
    let palabras = &palabras[saltar..];
    let Some(primera) = palabras.first() else { return false };
    let dos = palabras.iter().take(2).copied().collect::<Vec<_>>().join(" ");
    VERBOS.iter().any(|l| l.contains(primera) || l.contains(&dos.as_str())) || verbo_con_pronombre(primera, &[ES])
}

/// «Adelántalo», «ciérralas», «guárdamelo»: un verbo de la lista con lo que se le pega detrás en español.
pub(crate) fn verbo_con_pronombre(palabra: &str, listas: &[&[&str]]) -> bool {
    const PEGADOS: &[&str] = &["melos", "melas", "melo", "mela", "selo", "sela", "me", "los", "las", "les", "lo", "la", "le"];
    PEGADOS.iter().filter_map(|p| palabra.strip_suffix(p)).any(|v| {
        // Con menos letras son otras palabras («vela», «sola»); «muévelo» sale en demasiadas canciones.
        v.len() >= 4 && v != "mueve" && listas.iter().any(|l| l.contains(&v))
    })
}

/// Lo mismo con las palabras del idioma puesto, si vive en su archivo.
fn en_el_puesto(texto: &str, asistente: &str, principio: &str) -> bool {
    let Some((_, o)) = paquetes::activo() else { return false };
    let empieza = |f: &str, lista: &[String]| lista.iter().any(|v| f.strip_prefix(v.as_str()).is_some_and(|r| r.is_empty() || r.starts_with(' ')));
    let ordenan = [&o.verbos, &o.abrir, &o.cerrar, &o.mostrar, &o.buscar, &o.poner, &o.quitar, &o.pausar];
    empieza(principio, &o.peticiones)
        || paquete::formas(texto, asistente, o).iter().any(|f| empieza(f, &o.peticiones) || ordenan.iter().any(|l| empieza(f, l)))
}

/// «Más», «baja un poco»: sale en cualquier canción y, con algo sonando, puede ser el volumen.
fn es_vaga(i: &Intencion) -> bool {
    matches!(i, Intencion::Local(AccionLocal::Pantalla(g)) if g.es_vago())
}

/// Con algo sonando: ¿la frase es para ella? El nombre siempre vale; una orden conocida, también; una frase con
/// forma de orden, salvo que ya se pidió el nombre por voces de fondo (`solo_con_nombre`).
pub fn para_mi_con_algo_sonando(texto: &str, asistente: &str, solo_con_nombre: bool) -> bool {
    empieza_con_nombre(texto, asistente)
        || intencion(texto, asistente).is_some_and(|i| !es_vaga(&i))
        || (!solo_con_nombre
            && (parece_orden(texto, asistente) || pide_cerrarse(texto, asistente) || pide_dormirse(texto, asistente)))
}

/// Para el oído, con el principio de una frase larga (≈ 2,5 s): ¿vale la pena transcribirla entera? Además de lo
/// anterior, cuenta que nombre al asistente en cualquier sitio («…Aura, pausa»).
pub fn podria_ser_para_mi(principio: &str, asistente: &str) -> bool {
    let nombre = normalizar(asistente);
    let nombra = !nombre.is_empty() && con_su_nombre(normalizar(principio), &nombre).split(' ').any(|p| p == nombre);
    nombra || para_mi_con_algo_sonando(principio, asistente, false)
}

/// El oído doble: ¿basta el texto del oído rápido (~0,2 s, pero escribe peor las palabras)? Sí cuando se cumple aquí
/// mismo sin la IA: una orden local entera, frenar, terminar o un sí / no. Lo que va a la IA (una tarea, un dictado)
/// espera al oído preciso: ahí cada palabra cuenta, y ya empezó a la vez que el rápido.
pub fn basta_con_lo_rapido(texto: &str, asistente: &str) -> bool {
    matches!(intencion(texto, asistente), Some(Intencion::Local(_)))
        || matches!(clasificar(texto, asistente, true), Dicho::Frenar | Dicho::Terminar | Dicho::Cerrarse | Dicho::Respuesta(_))
}

/// ¿La orden lleva un texto que hay que escribir o mandar tal cual (un dictado, un mensaje, un correo)? Solo entonces
/// vale la pena esperar al oído preciso (≈ 0,7 s más): una palabra mal oída en una orden la IA la entiende por el
/// contexto («abreuiquipedia», «cinto veinticinco»), pero lo dictado lo escribiría tal cual.
pub fn necesita_letra_exacta(texto: &str) -> bool {
    const RAICES: &[&str] = &[
        "escrib", "redact", "anot", "apunt", "dict", "tecle", "mensaj", "correo", "diciendo", "ecri", "redig", "courriel",
        "scriv", "digit", "messagg", "schreib", "tipp", "nachricht", "escrev", "mensag",
    ];
    const PALABRAS: &[&str] = &["write", "type", "note", "draft", "message", "email", "mail", "saying", "tape", "dile"];
    normalizar(texto).split_whitespace().any(|p| RAICES.iter().any(|r| p.starts_with(r)) || PALABRAS.contains(&p))
}

/// En mitad de una conversación, ¿parece voz de fondo (la tele, gente hablando lejos) y no algo dicho al asistente?
/// Devuelve por qué, para el registro. Señales medidas con la tele del 21-12 (20:15-20:18), que se tomaba como órdenes:
/// - el texto está en otro alfabeto («我给得再个礼关了» con el español puesto);
/// - repite una palabra en bucle («si, si, si, si…», «la, la, la…»: lo que inventa el reconocedor con ruido);
/// - solo mientras trabaja: el oído rápido lo escribió en otro alfabeto o no oyó voz clara en varios segundos. Fuera
///   de ahí no cuenta: también escribe así tu español claro («ن   ل» por «necesito que empieces a dibujar un
///   círculo») y el 22-12 tiró 4 de 8 órdenes;
/// - mientras trabaja, una frase de más de 12 s: nadie corrige una tarea con un discurso.
/// Lo que empieza con su nombre, frenar y los sí / no se miran antes (valen siempre).
pub fn parece_de_fondo(texto: &str, rapido: Option<&str>, segundos: f32, idioma: Idioma, ocupada: bool) -> Option<&'static str> {
    if alfabeto_ajeno(texto, idioma) {
        return Some("está en otro alfabeto");
    }
    if repite_en_bucle(texto) {
        return Some("repite la misma palabra");
    }
    if let Some(r) = rapido.map(str::trim).filter(|_| ocupada) {
        if r.is_empty() && segundos >= 2.5 {
            return Some("el oído rápido no oyó voz clara");
        }
        if alfabeto_ajeno(r, idioma) {
            return Some("el oído rápido lo oyó en otro idioma");
        }
    }
    if ocupada && segundos > 12.0 {
        return Some("demasiado larga para hablarme mientras trabajo");
    }
    None
}

/// ¿Los dos oídos oyeron lo mismo con claridad? Sí si bastó el rápido (`rapido` = None) o si lo que escribió está en
/// el alfabeto del idioma. Con voces de fondo, una orden clara así vale aunque no empiece con el nombre.
pub fn oido_claro(rapido: Option<&str>, idioma: Idioma) -> bool {
    rapido.map(str::trim).is_none_or(|r| !r.is_empty() && !alfabeto_ajeno(r, idioma))
}

/// ¿La mitad o más de sus letras son de un alfabeto que no es el del idioma? (Las latinas valen en todos: nombres y
/// marcas.)
fn alfabeto_ajeno(texto: &str, idioma: Idioma) -> bool {
    let (mut letras, mut ajenas) = (0usize, 0usize);
    for c in texto.chars().filter(|c| c.is_alphabetic()) {
        letras += 1;
        if !alfabeto_propio(c, idioma) {
            ajenas += 1;
        }
    }
    letras > 0 && ajenas * 2 >= letras
}

fn alfabeto_propio(c: char, idioma: Idioma) -> bool {
    if c.is_ascii_alphabetic() || ('\u{00C0}'..='\u{024F}').contains(&c) {
        return true;
    }
    let u = c as u32;
    let han = |u: u32| (0x4E00..=0x9FFF).contains(&u) || (0x3400..=0x4DBF).contains(&u) || (0xF900..=0xFAFF).contains(&u);
    match idioma {
        Idioma::Ar => (0x0600..=0x06FF).contains(&u) || (0x0750..=0x077F).contains(&u) || (0xFB50..=0xFEFF).contains(&u),
        Idioma::Hi => (0x0900..=0x097F).contains(&u),
        Idioma::Ja => han(u) || (0x3040..=0x30FF).contains(&u) || (0x31F0..=0x31FF).contains(&u) || (0xFF66..=0xFF9F).contains(&u),
        Idioma::Zh => han(u),
        Idioma::Ru | Idioma::Uk | Idioma::Bg => (0x0400..=0x052F).contains(&u),
        Idioma::El => (0x0370..=0x03FF).contains(&u) || (0x1F00..=0x1FFF).contains(&u),
        Idioma::Ko => (0xAC00..=0xD7AF).contains(&u) || (0x1100..=0x11FF).contains(&u) || (0x3130..=0x318F).contains(&u) || han(u),
        _ => false,
    }
}

/// ¿Una misma palabra cuatro veces o más seguidas?
fn repite_en_bucle(texto: &str) -> bool {
    let n = normalizar(texto);
    let mut previa = "";
    let mut seguidas = 0;
    for p in n.split_whitespace() {
        // «No, no, no, no, esas no»: así se corrige a alguien.
        seguidas = if p == previa && p != "no" { seguidas + 1 } else { 1 };
        if seguidas >= 4 {
            return true;
        }
        previa = p;
    }
    false
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn un_mas_de_la_cancion_no_mueve_la_pantalla() {
        assert!(!para_mi_con_algo_sonando("más", "Aura", false));
        assert!(para_mi_con_algo_sonando("Aura, más", "Aura", false));
        assert!(para_mi_con_algo_sonando("adelanta treinta segundos", "Aura", true));
    }

    #[test]
    fn lo_de_delante_no_esconde_la_orden() {
        assert!(parece_orden("vale bórralo cierra pain", "Aura"));
        assert!(parece_orden("bueno, abre Paint", "Aura"));
        assert!(parece_orden("necesito que sierrespein", "Aura"));
        assert!(!parece_orden("se emocionaba cuando su mamá lo dejaba", "Aura"));
        assert!(!parece_orden("aurane sesitoky aura jutu", "Aura"));
        assert!(!parece_orden("necesi tokea oras ju tu", "Aura"));
        assert!(!parece_orden("ya", "Aura"));
        assert!(oido_claro(None, Idioma::Es));
        assert!(oido_claro(Some("da bida simbredile odrospranis"), Idioma::Es));
        assert!(!oido_claro(Some("王爹"), Idioma::Es));
        assert!(!oido_claro(Some(""), Idioma::Es));
    }

    #[test]
    fn la_tele_del_21_12_parece_de_fondo_y_tus_ordenes_no() {
        let es = Idioma::Es;
        // Lo que dijo la tele mientras hacía Paint (registro de Aura, 21-12).
        assert!(parece_de_fondo("¿Vamos?", Some("我妈"), 1.2, es, true).is_some());
        assert!(parece_de_fondo("Recuerda,", Some("别干"), 1.1, es, true).is_some());
        assert!(parece_de_fondo("A ver, ya sé que no te grabas, ¿está bien? No importa.", Some("ر ا   نت  استا بن ن إمرتا"), 3.0, es, true).is_some());
        assert!(parece_de_fondo("Si, si, si, si, si, si, si, si, si", Some("今"), 1.5, es, true).is_some());
        assert!(parece_de_fondo("Esa, la, la, la, la, la, la, la", Some(""), 4.7, es, true).is_some());
        assert!(parece_de_fondo("la gente dice que no se ve con otras personas", Some(""), 8.4, es, true).is_some());
        assert!(parece_de_fondo("我给得再个礼关了", None, 1.6, es, true).is_some());
        assert!(parece_de_fondo("litodijame r er ol eme", None, 18.5, es, true).is_some());
        // Lo que dijo la persona.
        assert_eq!(parece_de_fondo("Y necesito que abres,", Some("oje necesito che avraspai"), 2.6, es, false), None);
        assert_eq!(parece_de_fondo("abra pen por favor", None, 1.8, es, false), None);
        assert_eq!(parece_de_fondo("ahora pinta el cielo de azul", Some("aora pinta el sielo de asul"), 2.1, es, true), None);
        // Un dictado largo sin tarea en marcha sí vale; una marca latina en japonés también.
        assert_eq!(parece_de_fondo("escribe un correo a Juan diciendo que mañana llego tarde porque tengo cita con el médico y que me guarde el informe", None, 13.0, es, false), None);
        assert_eq!(parece_de_fondo("Paintを開いて", Some("ペイントを開いて"), 1.4, Idioma::Ja, false), None);
        assert_eq!(parece_de_fondo("메모장 열어 줘", Some("메모장 열어줘"), 1.2, Idioma::Ko, false), None);
        assert!(parece_de_fondo("Open Notepad", Some("开开"), 1.0, Idioma::En, true).is_some());
        // Las órdenes del 22-12 que se tiraron porque el oído rápido las escribió en otro alfabeto.
        for (texto, rapido) in [
            ("Oye necesito que ahora es bien.", "ओजे नेसेसितो के वरा सपाई"),
            ("Ahora necesito que empiezes a dibujar un circulo.", "ن   ل"),
            ("Ahora,", "אور"),
        ] {
            assert_eq!(parece_de_fondo(texto, Some(rapido), 2.5, es, false), None, "{texto}");
        }
        assert!(parece_orden("Ahora necesito que empiezes a dibujar un circulo.", "Aura"));
        // Una corrección del 22-12 que se tiró por repetir «no».
        assert_eq!(parece_de_fondo("No, no, no, no cierra esas ventanas porque estás cargando videos.", None, 3.7, es, true), None);
        for t in ["Ciérralas, cerra esas ventanas.", "adelantalo tres veces cada treinta segundos."] {
            assert!(parece_orden(t, "Aura"), "{t}");
        }
        assert!(!parece_orden("vela esta noche", "Aura") && !parece_orden("muévelo, muévelo", "Aura"));
    }

    #[test]
    fn solo_lo_dictado_espera_al_oido_preciso() {
        assert!(necesita_letra_exacta("escribe un correo a Juan diciendo que llego tarde"));
        assert!(necesita_letra_exacta("Escríbele a mamá que ya voy"));
        assert!(necesita_letra_exacta("write an email to John"));
        assert!(necesita_letra_exacta("mándale un mensaje a Pedro"));
        assert!(!necesita_letra_exacta("abre la calculadora multiplica cinto veinticinco por cuarentayocho y di mel resultado"));
        assert!(!necesita_letra_exacta("en el navegador abreuiquipedia y busca gaoriel garcía marques"));
        assert!(!necesita_letra_exacta("ponen yutube un video de perritos y ponlo en pantalla completa"));
        assert!(!necesita_letra_exacta("abre la configuración de windows entra en sistema y dime qué salida de audio está elegida"));
    }

    #[test]
    fn el_oido_rapido_basta_para_lo_que_no_va_a_la_ia() {
        // Como las escribió el oído rápido (Omnilingual) el 21-12.
        assert!(basta_con_lo_rapido("perfecto cierra paint y no guardes nada", "Aura"));
        assert!(basta_con_lo_rapido("sierra esa canción que no me gustó", "Aura"));
        assert!(basta_con_lo_rapido("quitase video porque no me gusta", "Aura"));
        assert!(basta_con_lo_rapido("para", "Aura"));
        assert!(basta_con_lo_rapido("sí", "Aura"));
        assert!(basta_con_lo_rapido("gracias", "Aura"));
        assert!(basta_con_lo_rapido("oye necesito que abras youtub y reproduzcas un regeton bacano", "Aura"));
        assert!(basta_con_lo_rapido("sierra al video", "Aura"));
        assert!(basta_con_lo_rapido("si erra al video", "Aura"));
        assert!(basta_con_lo_rapido("necesito qe abras paint", "Aura"));
        // Lo que va a la IA espera al preciso.
        assert!(!basta_con_lo_rapido("ahora borra todo y dibújame un paisaje muy bonito con montañas", "Aura"));
        assert!(!basta_con_lo_rapido("abre epaente dibuja un círculo rojo", "Aura"));
        assert!(!basta_con_lo_rapido("escribe un correo a juan diciendo que llego tarde", "Aura"));
    }

    #[test]
    fn lo_que_le_dijiste_con_el_video_sonando_es_para_ella() {
        // Lo que se ignoró el 21-12 mientras sonaba el vídeo que ella misma puso.
        assert!(para_mi_con_algo_sonando("Cierra esa canción que no me gustó.", "Aura", false));
        assert!(para_mi_con_algo_sonando("Necesito que la cierres, no me gusta", "Aura", false));
        assert!(para_mi_con_algo_sonando("Quita ese video", "Aura", false));
        assert!(para_mi_con_algo_sonando("pausa", "Aura", false));
        assert!(para_mi_con_algo_sonando("Abre el bloc de notas y escribe hola", "Aura", false));
        assert!(para_mi_con_algo_sonando("¿Puedes bajarle un poco?", "Aura", false));
        assert!(para_mi_con_algo_sonando("Close this video", "Aura", false));
        assert!(para_mi_con_algo_sonando("Aura, ¿qué hora es?", "Aura", false));
    }

    #[test]
    fn la_letra_de_una_cancion_no_es_para_ella() {
        for letra in [
            "Esas suficientes relacuncias.",
            "Dale mami que tú sabes",
            "Yo te quiero ver bailando toda la noche",
            "Mira cómo se mueve",
            "Dame un beso",
            "No tienen prisa porque el partido empieza a las 8.",
            "de la de la de la",
        ] {
            assert!(!para_mi_con_algo_sonando(letra, "Aura", false), "«{letra}»");
        }
    }

    #[test]
    fn con_voces_de_fondo_solo_valen_el_nombre_y_las_ordenes_conocidas() {
        assert!(!para_mi_con_algo_sonando("Escribe un correo a Ana", "Aura", true));
        assert!(para_mi_con_algo_sonando("Aura, escribe un correo a Ana", "Aura", true));
        assert!(para_mi_con_algo_sonando("pausa el video", "Aura", true));
    }

    #[test]
    fn el_principio_de_una_frase_larga_decide_si_se_transcribe_entera() {
        assert!(podria_ser_para_mi("Cierra esa canción que", "Aura"));
        assert!(podria_ser_para_mi("y entonces Aura pausa", "Aura"));
        assert!(!podria_ser_para_mi("Yo te quiero ver bailando", "Aura"));
    }
}
