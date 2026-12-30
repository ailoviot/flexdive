//! Las órdenes al instante en los idiomas que viven en su archivo (`paquetes`): la misma idea que en `locales`, con
//! las palabras del idioma puesto. Ante la duda, nada: decide el cerebro.

use super::{
    AccionLocal, BUSCADORES, Intencion, PROGRAMAS, WEBS, buscar_en, codificar, como_suena, con_su_nombre, normalizar,
};
use crate::conversacion::Dicho;
use crate::idioma::Idioma;
use crate::paquetes::{self, Ordenes};

/// Nombres que se dicen igual en todas partes, sin su última vocal: con la terminación del idioma siguen siendo ellos
/// («painta», «youtubea», «worddel», «ютубе»).
const RAICES: &[(&str, &str)] = &[
    ("youtub", "youtube"), ("googl", "google"), ("paint", "paint"), ("word", "word"), ("excel", "excel"),
    ("powerpoint", "powerpoint"), ("chrom", "chrome"), ("whatsapp", "whatsapp"), ("facebook", "facebook"),
    ("instagram", "instagram"), ("netflix", "netflix"), ("spotif", "spotify"), ("wikiped", "wikipedia"), ("gmail", "gmail"),
    ("ютуб", "youtube"), ("ютьюб", "youtube"), ("ютюб", "youtube"), ("гугл", "google"), ("википед", "wikipedia"),
    ("вікіпед", "wikipedia"), ("уикипед", "wikipedia"), ("спотиф", "spotify"),
];

/// Letras que una terminación puede añadir al nombrar un programa; más ya es otra palabra («wordpad», «chromium»).
const TERMINACION: usize = 2;
/// Al decir dónde se busca, las terminaciones son más largas («youtubesta», «youtubeban»).
const TERMINACION_DE_SITIO: usize = 5;

/// `lista` delante de `n` y separado por un espacio: lo que queda.
fn tras<'a>(n: &'a str, lista: &[String]) -> Option<&'a str> {
    lista.iter().find_map(|v| n.strip_prefix(v.as_str())?.strip_prefix(' ')).map(str::trim).filter(|r| !r.is_empty())
}

fn antes_de<'a>(n: &'a str, lista: &[String]) -> Option<&'a str> {
    lista.iter().find_map(|v| n.strip_suffix(v.as_str())?.strip_suffix(' ')).map(str::trim).filter(|r| !r.is_empty())
}

/// La frase y cada forma más corta que queda al quitarle el nombre, las muletillas y la cortesía, de la más larga a la
/// más corta. Se prueban todas: «puedes irte a dormir» se reconoce entera y ya no sin su «puedes».
pub(crate) fn formas(texto: &str, asistente: &str, o: &Ordenes) -> Vec<String> {
    let nombre = [normalizar(asistente)];
    let mut n = con_su_nombre(despegadas(normalizar(texto), o), &nombre[0]);
    let mut v = vec![n.clone()];
    loop {
        let corta = if nombre[0].is_empty() { None } else { tras(&n, &nombre).or_else(|| antes_de(&n, &nombre)) }
            .or_else(|| tras(&n, &o.muletillas))
            .or_else(|| tras(&n, &o.uniones))
            .or_else(|| antes_de(&n, &o.colas))
            .or_else(|| tras(&n, &o.cortesias));
        let Some(c) = corta.map(str::to_string) else { return v };
        v.push(c.clone());
        n = c;
    }
}

/// «افتح الرسام وارسم شمسا» (abre Paint y dibuja un sol): la unión va pegada al verbo. Se separa solo si lo que queda es
/// un verbo o un programa conocido y la palabra entera no lo es («وورد» es Word).
fn despegadas(n: String, o: &Ordenes) -> String {
    if o.pegadas.is_empty() {
        return n;
    }
    let verbos = [&o.verbos, &o.abrir, &o.cerrar, &o.mostrar, &o.buscar, &o.poner, &o.quitar, &o.pausar, &o.seguir];
    let conocida = |p: &str| {
        verbos.iter().copied().flatten().chain(o.programas.keys()).any(|k| k.strip_prefix(p).is_some_and(|r| r.is_empty() || r.starts_with(' ')))
    };
    let una = |(i, p): (usize, &str)| {
        let union = o.pegadas.iter().filter(|_| i > 0 && !conocida(p)).find(|u| p.strip_prefix(u.as_str()).is_some_and(&conocida));
        union.map_or(p.to_string(), |u| format!("{u} {}", &p[u.len()..]))
    };
    n.split(' ').enumerate().map(una).collect::<Vec<_>>().join(" ")
}

fn sin_articulo<'a>(nombre: &'a str, o: &Ordenes) -> &'a str {
    tras(nombre, &o.articulos).unwrap_or(nombre)
}

/// La clave de `locales` a la que se refiere el nombre dicho, si es un programa o una web conocidos.
fn clave<'a>(nombre: &'a str, idioma: Idioma, o: &'a Ordenes, terminacion: usize) -> Option<&'a str> {
    let nombre = sin_articulo(nombre, o);
    if let Some(c) = o.programas.get(nombre) {
        return Some(c);
    }
    if buscar_en(WEBS, nombre).or_else(|| buscar_en(PROGRAMAS, nombre)).is_some() {
        return Some(nombre);
    }
    // En húngaro la terminación va con guion («a YouTube-on», «a Chrome-ot»), que aquí es un espacio.
    let nombre = match nombre.split_once(' ') {
        Some((propio, fin)) if idioma == Idioma::Hu && fin.chars().count() <= 3 => propio,
        Some(_) => return None,
        None => nombre,
    };
    RAICES
        .iter()
        .find(|(raiz, entero)| {
            let base = if nombre.starts_with(entero) { entero } else { raiz };
            nombre.strip_prefix(base).is_some_and(|fin| fin.chars().count() <= terminacion)
        })
        .map(|(_, entero)| *entero)
}

/// Un nombre corto y sin palabras que lo hagan una frase («el archivo que…», «Word y…»).
fn parece_nombre(nombre: &str, o: &Ordenes) -> bool {
    let palabras: Vec<&str> = nombre.split(' ').collect();
    palabras.len() <= 3
        // «laita musiikki päälle» es poner música, no abrir un programa.
        && !o.lo_que_suena.iter().any(|s| s == nombre)
        && !palabras.iter().any(|p| o.sigue.iter().chain(&o.en).chain(&o.uniones).chain(&o.esto).any(|s| s == p))
}

fn abrir(nombre: &str, idioma: Idioma, o: &Ordenes) -> Option<AccionLocal> {
    if let Some(c) = clave(nombre, idioma, o, TERMINACION) {
        let (visible, objetivo) = buscar_en(WEBS, c).or_else(|| buscar_en(PROGRAMAS, c))?;
        return Some(AccionLocal::Abrir { objetivo: objetivo.to_string(), nombre: visible.to_string() });
    }
    let nombre = sin_articulo(nombre, o);
    parece_nombre(nombre, o).then(|| AccionLocal::AbrirPrograma { nombre: nombre.to_string() })
}

/// El nombre que se busca en los títulos de las ventanas.
fn visible(nombre: &str, idioma: Idioma, o: &Ordenes) -> Option<String> {
    if let Some(c) = clave(nombre, idioma, o, TERMINACION) {
        return buscar_en(WEBS, c).or_else(|| buscar_en(PROGRAMAS, c)).map(|(v, _)| v.to_string());
    }
    let nombre = sin_articulo(nombre, o);
    parece_nombre(nombre, o).then(|| nombre.to_string())
}

/// «gatos en YouTube», «en YouTube gatos», «kissoja youtubesta»: qué se busca y dónde.
fn que_y_donde<'a>(resto: &'a str, idioma: Idioma, o: &'a Ordenes) -> Option<(&'a str, &'a str)> {
    let sitio = |s: &'a str| clave(s, idioma, o, TERMINACION_DE_SITIO).filter(|c| buscar_en(BUSCADORES, c).is_some());
    // Al final: una palabra, o dos («youtube on», en húngaro).
    let cortes: Vec<usize> = resto.rmatch_indices(' ').take(2).map(|(i, _)| i).collect();
    for i in cortes {
        if let Some(donde) = sitio(&resto[i + 1..]) {
            let que = sin_articulo(resto[..i].trim(), o);
            let que = antes_de(que, &o.en).or_else(|| antes_de(que, &o.articulos)).unwrap_or(que);
            let que = antes_de(que, &o.en).unwrap_or(que);
            return (!o.en.iter().any(|e| e == que)).then_some((que, donde));
        }
    }
    let (primera, que) = tras(resto, &o.en)?.split_once(' ')?;
    sitio(primera).map(|donde| (que.trim(), donde))
}

fn buscar(que: &str, donde: &str, idioma: Idioma) -> Option<AccionLocal> {
    let (nombre, base) = buscar_en(BUSCADORES, donde)?;
    // La Wikipedia, en el idioma que se habla.
    let base = base.replace("://es.wikipedia", &format!("://{}.wikipedia", idioma.codigo()));
    Some(AccionLocal::Abrir { objetivo: format!("{base}{}", codificar(que)), nombre: format!("«{que}» · {nombre}") })
}

/// ¿Empieza `resto` por lo que suena? Devuelve lo que sigue («que no me gusta»).
fn tras_lo_que_suena<'a>(resto: &'a str, o: &Ordenes) -> Option<&'a str> {
    o.lo_que_suena.iter().find_map(|s| {
        let r = resto.strip_prefix(s.as_str())?;
        (r.is_empty() || r.starts_with(' ')).then_some(r.trim())
    })
}

fn partir(n: &str, uniones: &[String]) -> Vec<String> {
    let mut partes = vec![n.to_string()];
    for u in uniones {
        let u = format!(" {u} ");
        partes = partes.iter().flat_map(|p| p.split(&u).map(str::to_string).collect::<Vec<_>>()).collect();
    }
    partes.into_iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
}

/// Una frase entera de los controles de lo que suena.
fn de_medios(n: &str, o: &Ordenes) -> Option<AccionLocal> {
    [
        (&o.frase_pausar, AccionLocal::Pausar),
        (&o.frase_seguir, AccionLocal::Reanudar),
        (&o.siguiente, AccionLocal::Siguiente),
        (&o.anterior, AccionLocal::Anterior),
        (&o.subir_volumen, AccionLocal::SubirVolumen),
        (&o.bajar_volumen, AccionLocal::BajarVolumen),
        (&o.silenciar, AccionLocal::Silenciar),
    ]
    .into_iter()
    .find(|(frases, _)| frases.iter().any(|f| f == n))
    .map(|(_, a)| a)
}

/// Una sola orden, sin otra detrás.
fn una(n: &str, idioma: Idioma, o: &Ordenes) -> Option<AccionLocal> {
    if let Some(a) = de_medios(n, o) {
        return Some(a);
    }
    for (verbos, accion) in [(&o.pausar, AccionLocal::Pausar), (&o.seguir, AccionLocal::Reanudar)] {
        if tras(n, verbos).and_then(|r| tras_lo_que_suena(r, o)).is_some_and(|cola| cola.is_empty()) {
            return Some(accion);
        }
    }
    if tras(n, &o.quitar).or_else(|| tras(n, &o.cerrar)).and_then(|r| tras_lo_que_suena(r, o)).is_some() {
        return (partir(n, &o.uniones).len() == 1).then_some(AccionLocal::QuitarLoQueSuena);
    }
    if let Some((que, donde)) = tras(n, &o.poner).and_then(|r| que_y_donde(r, idioma, o)) {
        if donde == "youtube" {
            return Some(AccionLocal::ReproducirYouTube { consulta: que.to_string() });
        }
    }
    if let Some((que, donde)) = tras(n, &o.buscar).and_then(|r| que_y_donde(r, idioma, o)) {
        return buscar(que, donde, idioma);
    }
    let separado = || {
        o.separables.iter().find_map(|(a, b)| n.strip_prefix(a.as_str())?.strip_prefix(' ')?.strip_suffix(b.as_str())?.strip_suffix(' '))
    };
    // El partido primero: «start Spotify op» no es el programa «spotify op».
    if let Some(a) = separado().or_else(|| tras(n, &o.abrir)).and_then(|r| abrir(r, idioma, o)) {
        return Some(a);
    }
    if let Some(r) = tras(n, &o.cerrar) {
        let nombre = if o.esto.iter().any(|e| e == r) { String::new() } else { visible(r, idioma, o)? };
        return Some(AccionLocal::Cerrar { nombre });
    }
    if let Some(r) = tras(n, &o.mostrar) {
        return Some(AccionLocal::Mostrar { nombre: visible(r, idioma, o)?, abrir: abrir(r, idioma, o).map(Box::new) });
    }
    // Muchos idiomas encienden igual un programa que la música («włącz kalkulator»): si se nombra uno conocido, es ese.
    if let Some(a) = tras(n, &o.poner).filter(|r| clave(r, idioma, o, TERMINACION).is_some()).and_then(|r| abrir(r, idioma, o)) {
        return Some(a);
    }
    // Con el verbo al final («kun je Paint openen», «a YouTube-ot nyisd meg»), solo si el nombre es conocido.
    let conocido = |verbos| antes_de(n, verbos).filter(|r| clave(r, idioma, o, TERMINACION).is_some());
    if let Some(a) = conocido(&o.abrir).and_then(|r| abrir(r, idioma, o)) {
        return Some(a);
    }
    Some(AccionLocal::Cerrar { nombre: visible(conocido(&o.cerrar)?, idioma, o)? })
}

/// «cierra Paint sin guardar».
fn sin_guardar(n: &str, idioma: Idioma, o: &Ordenes) -> Option<AccionLocal> {
    let entre = format!(" {n} ");
    let marca = o.sin_guardar.iter().map(|m| format!(" {m} ")).find(|m| entre.contains(m.as_str()))?;
    let quitado = entre.replacen(&marca, " ", 1);
    let mut resto = quitado.trim();
    while let Some(r) = tras(resto, &o.uniones).or_else(|| antes_de(resto, &o.uniones)) {
        resto = r;
    }
    match una(resto, idioma, o)? {
        AccionLocal::Cerrar { nombre } => Some(AccionLocal::CerrarSinGuardar { nombre }),
        _ => None,
    }
}

/// «abre Paint y dibuja un sol», «cierra WhatsApp y abre mi correo».
fn serie(n: &str, idioma: Idioma, o: &Ordenes) -> Option<Intencion> {
    let partes = partir(n, &o.uniones);
    if partes.len() < 2 {
        return None;
    }
    let mut hechas: Vec<AccionLocal> = Vec::new();
    for (i, parte) in partes.iter().enumerate() {
        // «abre Word y Excel»: sin verbo propio, hereda abrir si es un nombre conocido.
        let heredada = || {
            let abriendo = matches!(hechas.last(), Some(AccionLocal::Abrir { .. } | AccionLocal::AbrirPrograma { .. }));
            (abriendo && clave(parte, idioma, o, TERMINACION).is_some()).then(|| abrir(parte, idioma, o)).flatten()
        };
        match una(parte, idioma, o).or_else(heredada) {
            Some(a) => hechas.push(a),
            None if hechas.len() == 1 => {
                // Lo primero se hace ya; lo demás sigue en el cerebro, con las palabras de la persona.
                let accion = hechas.remove(0);
                let y = o.uniones.last().map_or(" ".to_string(), |u| format!(" {u} "));
                let cola = partes[i..].join(&y);
                let resto = match &accion {
                    AccionLocal::Abrir { nombre, .. } => {
                        format!("Ya se está abriendo {nombre}; aún no lo ves (va sin captura). Ahora: {cola}")
                    }
                    AccionLocal::AbrirPrograma { nombre } => format!(
                        "Ya estoy abriendo «{nombre}» desde el menú Inicio; aún no lo ves (va sin captura) y quizá no exista \
con ese nombre. Ahora, en ese programa: {cola}"
                    ),
                    _ => format!("Ya hice lo primero que pedí ({}). Ahora: {cola}", partes[0]),
                };
                return Some(Intencion::Adelanto { accion, resto });
            }
            None => return None,
        }
    }
    Some(Intencion::Local(AccionLocal::Serie(hechas)))
}

fn de_una_forma(n: &str, idioma: Idioma, o: &Ordenes) -> Option<Intencion> {
    sin_guardar(n, idioma, o).or_else(|| una(n, idioma, o)).map(Intencion::Local).or_else(|| serie(n, idioma, o))
}

// ───────────── lo que el oído escribe casi bien ─────────────
//
// Parakeet no sabe qué idioma se habla y en una orden corta a veces cambia una letra, junta dos palabras o usa otro
// alfabeto («Otwori kalkulator» por «Отвори калкулатор», «Otevříme Paint» por «otevři mi Paint»; medido el 22-12 en
// los 19 idiomas). Solo se mira si nada encajó tal cual.

/// Cómo suena una frase, sin espacios.
fn sonido(frase: &str) -> Vec<char> {
    como_suena(frase).chars().filter(|c| *c != ' ').collect()
}

/// Cuántas letras hay que cambiar, poner o quitar para ir de una a otra.
fn distancia(a: &[char], b: &[char]) -> usize {
    let mut fila: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut diagonal = std::mem::replace(&mut fila[0], i + 1);
        for (j, y) in b.iter().enumerate() {
            let cambiar = diagonal + usize::from(x != y);
            diagonal = fila[j + 1];
            fila[j + 1] = cambiar.min(diagonal + 1).min(fila[j] + 1);
        }
    }
    fila[b.len()]
}

/// ¿Suenan casi igual? Las muy cortas, solo si suenan igual.
fn parecidas(a: &[char], b: &[char]) -> bool {
    let largo = a.len().min(b.len());
    let margen = match largo {
        0..=3 => 0,
        4..=9 => 1,
        10..=15 => 2,
        _ => 3,
    };
    a.len().abs_diff(b.len()) <= margen && distancia(a, b) <= margen
}

fn en_parecidas(frase: &str, lista: &[String]) -> bool {
    let s = sonido(frase);
    lista.iter().any(|f| parecidas(&s, &sonido(f)))
}

/// Para lo que la cierra, casi nada de margen: suena igual o solo cambia una vocal («zatvori sa» por «zatvori se»; no
/// «închide-le», «ciérralos», por «închide-te»).
fn suena_igual(frase: &str, lista: &[String]) -> bool {
    let vocal = |c: &char| matches!(c, 'a' | 'e' | 'i' | 'o' | 'u');
    let s = sonido(frase);
    lista.iter().any(|f| {
        let f = sonido(f);
        let distintas: Vec<(&char, &char)> = s.iter().zip(&f).filter(|(a, b)| a != b).collect();
        s.len() == f.len() && distintas.len() <= usize::from(f.len() >= 6) && distintas.iter().all(|(a, b)| vocal(a) && vocal(b))
    })
}

/// Terminar, frenar o cerrarse, casi bien oído.
pub(crate) fn dicho_parecido(texto: &str, asistente: &str) -> Option<Dicho> {
    let (_, o) = paquetes::activo()?;
    let formas = formas(texto, asistente, o);
    // Lo que encaja tal cual en otra orden no es esto mal oído.
    if intencion_exacta(texto, asistente).is_some() {
        return None;
    }
    if formas.iter().any(|f| suena_igual(f, &o.cerrarse)) {
        return Some(Dicho::Cerrarse);
    }
    [(&o.frenar, Dicho::Frenar), (&o.terminar, Dicho::Terminar), (&o.dormirse, Dicho::Terminar)]
        .into_iter()
        .find(|(lista, _)| formas.iter().any(|f| en_parecidas(f, lista)))
        .map(|(_, d)| d)
}

/// La orden con su verbo (y su programa, o lo que suena) escritos como en las listas, si los del oído se parecen.
fn enmendadas(n: &str, o: &Ordenes) -> Vec<String> {
    let palabras: Vec<&str> = n.split(' ').collect();
    let mut v = Vec::new();
    for lista in [&o.abrir, &o.cerrar, &o.poner, &o.pausar, &o.seguir, &o.quitar, &o.buscar] {
        for verbo in lista {
            let suena = sonido(verbo);
            // Una palabra de más o de menos: el oído junta y separa («odprimi», «otevří me»).
            let cuantas = verbo.split(' ').count();
            for k in cuantas.saturating_sub(1).max(1)..=(cuantas + 1).min(palabras.len().saturating_sub(1)) {
                if !parecidas(&sonido(&palabras[..k].join(" ")), &suena) {
                    continue;
                }
                let resto = palabras[k..].join(" ");
                let suena_resto = sonido(sin_articulo(&resto, o));
                v.push(format!("{verbo} {resto}"));
                let nombres = o.programas.keys().map(String::as_str).chain(RAICES.iter().map(|(_, e)| *e));
                let conocidos = nombres.chain(o.lo_que_suena.iter().map(String::as_str));
                v.extend(conocidos.filter(|c| parecidas(&suena_resto, &sonido(c))).map(|c| format!("{verbo} {c}")));
            }
        }
    }
    v
}

fn parecida(texto: &str, asistente: &str, idioma: Idioma, o: &Ordenes) -> Option<Intencion> {
    let formas = formas(texto, asistente, o);
    let medios = [
        (&o.frase_pausar, AccionLocal::Pausar),
        (&o.siguiente, AccionLocal::Siguiente),
        (&o.anterior, AccionLocal::Anterior),
        (&o.subir_volumen, AccionLocal::SubirVolumen),
        (&o.bajar_volumen, AccionLocal::BajarVolumen),
        (&o.silenciar, AccionLocal::Silenciar),
    ];
    // La que menos se aparta ; si empatan dos, no se adivina.
    let lejos = |lista: &[String]| {
        let pares = formas.iter().flat_map(|f| lista.iter().map(move |l| (sonido(f), sonido(l))));
        pares.filter(|(a, b)| parecidas(a, b)).map(|(a, b)| distancia(&a, &b)).min()
    };
    let mut hay: Vec<(usize, AccionLocal)> = medios.into_iter().filter_map(|(lista, a)| Some((lejos(lista)?, a))).collect();
    hay.sort_by_key(|(d, _)| *d);
    match hay.as_slice() {
        [(d, _), (otro, _), ..] if d == otro => return None,
        [(_, a), ..] => return Some(Intencion::Local(a.clone())),
        [] => {}
    }
    // Un verbo bien escrito no es otro mal oído.
    let todos = [&o.abrir, &o.cerrar, &o.poner, &o.pausar, &o.seguir, &o.quitar, &o.buscar, &o.mostrar, &o.verbos];
    let bien_escrito = |f: &str| todos.iter().any(|l| tras(f, l).is_some());
    formas.iter().rev().flat_map(|f| {
        let bien = bien_escrito(f);
        enmendadas(f, o).into_iter().filter(move |e| !bien || e.split(' ').next() == f.split(' ').next())
    })
    .find_map(|e| {
        let a = una(&e, idioma, o)?;
        // Solo lo conocido: un nombre cualquiera, con el verbo dudoso, lo decide la IA.
        let conocida = match &a {
            AccionLocal::Abrir { .. } | AccionLocal::ReproducirYouTube { .. } | AccionLocal::QuitarLoQueSuena => true,
            AccionLocal::Cerrar { nombre } => buscar_en_visibles(nombre),
            a => a.es_de_medios(),
        };
        conocida.then_some(Intencion::Local(a))
    })
}

fn buscar_en_visibles(nombre: &str) -> bool {
    WEBS.iter().chain(PROGRAMAS).any(|(_, visible, _)| *visible == nombre)
}

/// Lo que se puede hacer sin la IA, dicho en el idioma puesto (`None` si es uno de los once primeros o nada encaja).
pub(super) fn intencion(texto: &str, asistente: &str) -> Option<Intencion> {
    let (idioma, o) = paquetes::activo()?;
    match intencion_exacta(texto, asistente) {
        // Un programa que no se conoce puede ser uno conocido mal oído («kalkula»).
        suelto @ (None | Some(Intencion::Local(AccionLocal::AbrirPrograma { .. }))) => {
            parecida(texto, asistente, idioma, o).or(suelto)
        }
        exacta => exacta,
    }
}

fn intencion_exacta(texto: &str, asistente: &str) -> Option<Intencion> {
    let (idioma, o) = paquetes::activo()?;
    let probar = |t: &str| {
        let formas = formas(t, asistente, o);
        // Una frase conocida vale entera; para lo demás, primero sin nada de lo que la rodea («abre Word, por favor»).
        let entera = formas.iter().find_map(|n| de_medios(n, o)).map(Intencion::Local);
        entera.or_else(|| formas.iter().rev().find_map(|n| de_una_forma(n, idioma, o)))
    };
    let sin = probar(texto);
    // «abre Paint, dibuja un sol»: sin la coma, «paint dibuja un sol» sería el programa que se busca.
    let suelto = matches!(&sin, None | Some(Intencion::Local(AccionLocal::AbrirPrograma { .. })));
    if suelto && texto.contains([',', ';']) {
        if let Some(y) = o.uniones.last() {
            let y = format!(" {y} ");
            // Una coma antes de una unión («…, y dibuja») ya está unida.
            let mut con_union = normalizar_con_union(texto, &y);
            let doble = format!("{y}{}", y.trim_start());
            while con_union.contains(&doble) {
                con_union = con_union.replace(&doble, &y);
            }
            return probar(&con_union).or(sin);
        }
    }
    sin
}

fn normalizar_con_union(texto: &str, y: &str) -> String {
    texto.split([',', ';']).map(normalizar).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(y)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::conversacion::clasificar;

    fn con(idioma: Idioma, texto: &str) -> Option<Intencion> {
        paquetes::activar(idioma);
        super::super::intencion(texto, "Aura")
    }

    fn abre(idioma: Idioma, texto: &str, nombre: &str) {
        match con(idioma, texto) {
            Some(Intencion::Local(AccionLocal::Abrir { nombre: n, .. })) => assert_eq!(n, nombre, "{texto}"),
            otra => panic!("{texto}: {otra:?}"),
        }
    }

    #[test]
    fn abrir_en_los_idiomas_de_archivo() {
        abre(Idioma::Ru, "Аура, открой калькулятор, пожалуйста", "Calculadora");
        abre(Idioma::Uk, "Відкрий калькулятор", "Calculadora");
        abre(Idioma::Pl, "Otwórz kalkulator", "Calculadora");
        abre(Idioma::Pl, "Włącz kalkulator", "Calculadora");
        abre(Idioma::Pl, "Otwórz Painta", "Paint");
        abre(Idioma::Cs, "Otevři kalkulačku", "Calculadora");
        abre(Idioma::Nl, "Open de rekenmachine", "Calculadora");
        abre(Idioma::Nl, "Kun je Paint openen?", "Paint");
        abre(Idioma::Hu, "Nyisd meg a Paintet", "Paint");
        abre(Idioma::Hu, "A YouTube-ot nyisd meg", "YouTube");
        abre(Idioma::El, "Άνοιξε το Paint", "Paint");
        abre(Idioma::Fi, "Avaa laskin", "Calculadora");
        abre(Idioma::Sv, "Öppna Paint", "Paint");
    }

    #[test]
    fn la_cola_va_al_cerebro_y_las_series_se_hacen_aqui() {
        match con(Idioma::Pl, "Otwórz Paint i narysuj słońce") {
            Some(Intencion::Adelanto { accion: AccionLocal::Abrir { nombre, .. }, resto }) => {
                assert_eq!(nombre, "Paint");
                assert!(resto.contains("narysuj slonce"), "{resto}");
            }
            otra => panic!("{otra:?}"),
        }
        assert!(matches!(con(Idioma::Ru, "Открой Paint, нарисуй солнце"), Some(Intencion::Adelanto { .. })));
        assert!(matches!(con(Idioma::Ru, "Открой Word и Excel"), Some(Intencion::Local(AccionLocal::Serie(a))) if a.len() == 2));
    }

    #[test]
    fn buscar_y_poner_con_terminaciones() {
        for (i, t) in [
            (Idioma::Pl, "Włącz Shakirę na YouTube"), (Idioma::Ru, "Включи Шакиру на ютубе"), (Idioma::Fi, "Soita Shakira YouTubesta"),
            (Idioma::Nl, "Speel Shakira op YouTube"),
        ] {
            assert!(matches!(con(i, t), Some(Intencion::Local(AccionLocal::ReproducirYouTube { .. }))), "{t}: {:?}", con(i, t));
        }
        match con(Idioma::Cs, "Vyhledej kočky na Wikipedii") {
            Some(Intencion::Local(AccionLocal::Abrir { objetivo, .. })) => {
                assert_eq!(objetivo, "https://cs.wikipedia.org/w/index.php?search=kocky");
            }
            otra => panic!("{otra:?}"),
        }
    }

    #[test]
    fn sus_palabras_solo_cuentan_con_su_idioma_puesto() {
        paquetes::activar(Idioma::Es);
        assert_eq!(super::super::intencion("Otwórz kalkulator", "Aura"), None);
        assert!(matches!(clasificar("Wyłącz się", "Aura", false), Dicho::Orden(_)));
        paquetes::activar(Idioma::Pl);
        assert_eq!(clasificar("Wyłącz się", "Aura", false), Dicho::Cerrarse);
        assert!(crate::conversacion::empieza_con_nombre("Аура, открой Paint", "Aura"));
        assert!(crate::conversacion::empieza_con_nombre("Джарвис, пауза", "Jarvis"));
        assert!(crate::conversacion::empieza_con_nombre("Άουρα, άνοιξε", "Aura"));
        assert!(!crate::conversacion::empieza_con_nombre("Лаура, открой Paint", "Aura"));
        assert_eq!(clasificar("Zamknij Aurę", "Aurę", false), Dicho::Cerrarse);
        assert_eq!(clasificar("Dobra, możesz już iść spać, dziękuję", "Aura", false), Dicho::Terminar);
        assert!(matches!(clasificar("Wyłącz komputer", "Aura", false), Dicho::Orden(_)));
        // Lo de siempre sigue valiendo en cualquier idioma.
        assert!(matches!(super::super::intencion("Open Notepad", "Aura"), Some(Intencion::Local(_))));
    }

    #[test]
    fn el_arabe_se_entiende_escrito_de_cualquier_forma() {
        let ar = Idioma::Ar;
        for t in ["افتح الآلة الحاسبة", "افتح الاله الحاسبه", "أورا، اِفْتَحِ الآلَةَ الحاسِبَةَ من فضلك", "هل يمكنك فتح الآلة الحاسبة؟"] {
            abre(ar, t, "Calculadora");
        }
        abre(ar, "افتح يوتيوب", "YouTube");
        for (t, a) in [("ارفع الصوت", AccionLocal::SubirVolumen), ("اخفض الصوت.", AccionLocal::BajarVolumen), ("أوقف الموسيقى", AccionLocal::Pausar)] {
            assert_eq!(con(ar, t), Some(Intencion::Local(a)), "{t}");
        }
        assert!(matches!(con(ar, "أغلق الرسام بدون حفظ"), Some(Intencion::Local(AccionLocal::CerrarSinGuardar { nombre })) if nombre == "Paint"));
        assert!(matches!(con(ar, "شغل شاكيرا على يوتيوب"), Some(Intencion::Local(AccionLocal::ReproducirYouTube { .. }))));
        assert_eq!(con(ar, "افتح مجلد التنزيلات"), None);
        assert_eq!(con(ar, "انتقل إلى علامة التبويب التالية"), Some(Intencion::Local(AccionLocal::Pantalla(crate::gestos::Gesto::PestanaSiguiente))));
        // Tal cual lo escribió el oído, sin la alef.
        assert!(matches!(con(ar, "افتح المتصفح وبحث عن رحلات إلى القاهرة"), Some(Intencion::Adelanto { .. })));
        // «و» va pegada: a la orden que sigue, y también es la primera letra de Word.
        assert!(matches!(con(ar, "افتح الرسام وارسم شمسا"), Some(Intencion::Adelanto { .. })));
        assert!(matches!(con(ar, "افتح وورد وإكسل"), Some(Intencion::Local(AccionLocal::Serie(a))) if a.len() == 2));
        assert_eq!(clasificar("توقف", "Aura", false), Dicho::Frenar);
        assert_eq!(clasificar("أغلق نفسك", "Aura", false), Dicho::Cerrarse);
        assert!(matches!(clasificar("ما هي عاصمة فرنسا؟", "Aura", false), Dicho::Orden(_)));
        assert_eq!(con(ar, "ما هي عاصمة فرنسا؟"), None);
        for (t, nombre) in [("أورا توقف", "Aura"), ("نوفا افتح يوتيوب", "Nova"), ("لونا افتح يوتيوب", "Luna")] {
            assert!(crate::conversacion::empieza_con_nombre(t, nombre), "{t}");
        }
    }

    #[test]
    fn casi_bien_oidas() {
        // Tal cual las escribió Parakeet el 22-12.
        abre(Idioma::Bg, "Otwori kalkulator.", "Calculadora");
        abre(Idioma::Cs, "Otevříme Paint.", "Paint");
        abre(Idioma::Hr, "Otvari kalkulator.", "Calculadora");
        abre(Idioma::Sl, "Odprimi kalkulator.", "Calculadora");
        assert_eq!(con(Idioma::Hu, "Szüneteltest a lejátszást."), Some(Intencion::Local(AccionLocal::Pausar)));
        // Igual de lejos de «feljebb» (subir) que de «lejjebb» (bajar): no se adivina.
        assert_eq!(con(Idioma::Hu, "Vedd fejebb a hangerőt!"), None);
        let dice = |i: Idioma, t: &str| {
            paquetes::activar(i);
            clasificar(&crate::oido_corregido::corregir(t, i), "Aura", false)
        };
        assert_eq!(dice(Idioma::Hr, "Затвори се."), Dicho::Cerrarse);
        assert_eq!(dice(Idioma::Cs, "Vypně se."), Dicho::Cerrarse);
        assert_eq!(dice(Idioma::Lv, "Стоп."), Dicho::Frenar);
        assert_eq!(con(Idioma::Sk, "Pozastal prehrávanie."), Some(Intencion::Local(AccionLocal::Pausar)));
        // Cerrar otra cosa no la cierra a ella.
        for (i, t) in [(Idioma::Hr, "Zatvori sve"), (Idioma::Hr, "Zatvori to"), (Idioma::Ro, "Închide-le"), (Idioma::Ru, "Закрой."), (Idioma::Cs, "Vypni to"), (Idioma::Pl, "Wyłącz to")] {
            assert!(!matches!(dice(i, t), Dicho::Cerrarse), "{t}");
        }
        assert!(!matches!(con(Idioma::Sl, "Zapri kalkulator"), Some(Intencion::Local(AccionLocal::Abrir { .. }))));
    }

    #[test]
    fn ninguna_frase_se_contradice() {
        let mut mal = Vec::new();
        for i in Idioma::TODOS {
            paquetes::activar(i);
            let Some((_, o)) = paquetes::activo() else { continue };
            for (lista, dicho) in [(&o.cerrarse, Dicho::Cerrarse), (&o.dormirse, Dicho::Terminar), (&o.terminar, Dicho::Terminar), (&o.frenar, Dicho::Frenar)] {
                for f in lista {
                    let d = clasificar(f, "Aura", false);
                    if d != dicho {
                        mal.push(format!("{i:?}: «{f}» → {d:?} (debía: {dicho:?})"));
                    }
                }
            }
            for (lista, accion) in [
                (&o.frase_pausar, AccionLocal::Pausar), (&o.siguiente, AccionLocal::Siguiente), (&o.anterior, AccionLocal::Anterior),
                (&o.subir_volumen, AccionLocal::SubirVolumen), (&o.bajar_volumen, AccionLocal::BajarVolumen), (&o.silenciar, AccionLocal::Silenciar),
            ] {
                for f in lista {
                    let hace = super::super::intencion(f, "Aura");
                    if hace != Some(Intencion::Local(accion.clone())) {
                        mal.push(format!("{i:?}: «{f}» → {hace:?} (debía: {accion:?})"));
                    }
                }
            }
            // Ni el PC ni la ventana de delante la cierran a ella.
            for c in &o.cerrar {
                for e in &o.esto {
                    assert_ne!(clasificar(&format!("{c} {e}"), "Aura", false), Dicho::Cerrarse, "{i:?}: «{c} {e}»");
                }
            }
        }
        assert!(mal.is_empty(), "{}", mal.join("\n"));
    }
}
