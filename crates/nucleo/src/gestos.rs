//! Los gestos de pantalla que se cumplen al instante, sin la IA: bajar y subir la página, pestañas, volver, zoom,
//! adelantar un vídeo, saltar un anuncio y pulsar algo por el nombre que se ve («abre el video que dice…»).
//! Antes cada uno costaba de 1,5 a 4 s, casi todo esperando al modelo (registro del 22-12).
//!
//! Las palabras de cada idioma viven en `idiomas/gestos/<código>.toml`. Regla de oro: la frase entera tiene que
//! encajar. Si sobra algo, o si lo que se nombra es dudoso o delicado (enviar, pagar, borrar…), decide el cerebro.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

use crate::idioma::Idioma;
use crate::locales::{es_cjk, limpiar, normalizar, paquete};
use crate::paquetes;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gesto {
    /// Pasos de la rueda del ratón: positivo baja. `vago`: no nombra la página («baja un poco» puede ser el volumen).
    Desplazar { pasos: i32, vago: bool },
    /// «Más», «otra vez»: lo mismo que el último desplazamiento, si fue hace poco.
    Repetir,
    AlFinal,
    AlPrincipio,
    PestanaSiguiente,
    PestanaAnterior,
    PestanaNueva,
    CerrarPestana,
    Atras,
    Recargar,
    Acercar,
    Alejar,
    SaltarAnuncio,
    /// Adelanta (o atrasa, en negativo) lo que suena.
    Saltar { segundos: i32 },
    /// Un clic en lo que se llama así en la ventana de delante.
    Pulsar { nombre: String },
}

/// Pasos de rueda de «baja la página» y de «baja un poco».
const PASOS: i32 = 6;
const POCOS: i32 = 3;
/// Como mucho se salta una hora: un número mayor es que se oyó mal.
const MAX_SEGUNDOS: i32 = 3_600;
/// Un nombre más largo que esto ya no es un nombre.
const MAX_PALABRAS: usize = 16;

impl Gesto {
    /// ¿Se le podría estar diciendo a otra persona, o a otra cosa? Solo vale en mitad de una conversación.
    pub fn es_vago(&self) -> bool {
        matches!(self, Gesto::Repetir | Gesto::Desplazar { vago: true, .. })
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Palabras {
    bajar: Vec<String>,
    subir: Vec<String>,
    bajar_poco: Vec<String>,
    subir_poco: Vec<String>,
    repetir: Vec<String>,
    al_final: Vec<String>,
    al_principio: Vec<String>,
    pestana_siguiente: Vec<String>,
    pestana_anterior: Vec<String>,
    pestana_nueva: Vec<String>,
    cerrar_pestana: Vec<String>,
    atras: Vec<String>,
    recargar: Vec<String>,
    acercar: Vec<String>,
    alejar: Vec<String>,
    saltar_anuncio: Vec<String>,
    /// Cómo se llama en pantalla el botón de saltar el anuncio.
    boton_anuncio: Vec<String>,
    /// Con `{n}` donde va el tiempo.
    adelantar: Vec<String>,
    retroceder: Vec<String>,
    segundos: Vec<String>,
    minutos: Vec<String>,
    /// Con `{x}` donde va el nombre.
    pulsar: Vec<String>,
    /// Principios de palabra de lo que no se pulsa sin que lo piense el cerebro.
    delicadas: Vec<String>,
    numeros: HashMap<String, i32>,
}

/// Un idioma listo para comparar: todo normalizado.
struct Lengua {
    frases: HashMap<String, Gesto>,
    adelantar: Vec<(String, String)>,
    retroceder: Vec<(String, String)>,
    pulsar: Vec<(String, String)>,
    segundos: Vec<String>,
    minutos: Vec<String>,
    boton_anuncio: Vec<String>,
    delicadas: Vec<String>,
    numeros: HashMap<String, i32>,
}

macro_rules! archivos {
    ($($idioma:ident $codigo:literal),+ $(,)?) => {
        fn archivo(idioma: Idioma) -> &'static str {
            match idioma {
                $(Idioma::$idioma => include_str!(concat!("../idiomas/gestos/", $codigo, ".toml")),)+
            }
        }
    };
}

archivos! {
    Es "es", En "en", Fr "fr", It "it", De "de", Pt "pt", Ar "ar", Hi "hi", Ja "ja", Zh "zh", Ko "ko",
    Nl "nl", Pl "pl", Ru "ru", Uk "uk", Cs "cs", Sk "sk", Sl "sl", Hr "hr", Bg "bg", Ro "ro",
    Hu "hu", El "el", Da "da", Sv "sv", Fi "fi", Et "et", Lv "lv", Lt "lt", Mt "mt",
}

fn leer(idioma: Idioma) -> Palabras {
    // El archivo va dentro del programa y una prueba los lee todos: aquí no puede fallar.
    toml::from_str(archivo(idioma)).unwrap_or_else(|e| panic!("idiomas/gestos/{}.toml: {e}", idioma.codigo()))
}

/// La plantilla partida por su hueco, lo más largo primero para que gane la más concreta.
fn plantillas(lista: &[String], hueco: &str) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> =
        lista.iter().filter_map(|p| p.split_once(hueco)).map(|(a, b)| (normalizar(a), normalizar(b))).collect();
    v.sort_by_key(|(a, b)| std::cmp::Reverse(a.len() + b.len()));
    v
}

fn normales(lista: &[String]) -> Vec<String> {
    let mut v: Vec<String> = lista.iter().map(|f| normalizar(f)).collect();
    v.sort_by_key(|f| std::cmp::Reverse(f.len()));
    v
}

impl Lengua {
    fn nueva(p: &Palabras) -> Lengua {
        let grupos = [
            (&p.bajar, Gesto::Desplazar { pasos: PASOS, vago: false }),
            (&p.subir, Gesto::Desplazar { pasos: -PASOS, vago: false }),
            (&p.bajar_poco, Gesto::Desplazar { pasos: POCOS, vago: true }),
            (&p.subir_poco, Gesto::Desplazar { pasos: -POCOS, vago: true }),
            (&p.repetir, Gesto::Repetir),
            (&p.al_final, Gesto::AlFinal),
            (&p.al_principio, Gesto::AlPrincipio),
            (&p.pestana_siguiente, Gesto::PestanaSiguiente),
            (&p.pestana_anterior, Gesto::PestanaAnterior),
            (&p.pestana_nueva, Gesto::PestanaNueva),
            (&p.cerrar_pestana, Gesto::CerrarPestana),
            (&p.atras, Gesto::Atras),
            (&p.recargar, Gesto::Recargar),
            (&p.acercar, Gesto::Acercar),
            (&p.alejar, Gesto::Alejar),
            (&p.saltar_anuncio, Gesto::SaltarAnuncio),
        ];
        Lengua {
            frases: grupos.iter().flat_map(|(l, g)| l.iter().map(|f| (normalizar(f), g.clone()))).collect(),
            adelantar: plantillas(&p.adelantar, "{n}"),
            retroceder: plantillas(&p.retroceder, "{n}"),
            pulsar: plantillas(&p.pulsar, "{x}"),
            segundos: normales(&p.segundos),
            minutos: normales(&p.minutos),
            boton_anuncio: normales(&p.boton_anuncio),
            delicadas: normales(&p.delicadas),
            numeros: p.numeros.iter().map(|(k, v)| (normalizar(k), *v)).collect(),
        }
    }
}

fn lengua(idioma: Idioma) -> &'static Lengua {
    static LEIDAS: [OnceLock<Lengua>; Idioma::TODOS.len()] = [const { OnceLock::new() }; Idioma::TODOS.len()];
    LEIDAS[idioma.indice()].get_or_init(|| Lengua::nueva(&leer(idioma)))
}

/// Los once primeros se entienden siempre; los demás, con el suyo puesto (y ese va delante).
fn que_se_entienden() -> impl Iterator<Item = &'static Lengua> {
    let puesto = paquetes::activo().map(|(i, _)| i);
    puesto.into_iter().chain(Idioma::TODOS.into_iter().filter(|i| paquetes::paquete(*i).is_none())).map(lengua)
}

/// Lo que queda en el hueco de una plantilla. Donde se separan las palabras, el hueco va separado.
fn hueco<'a>(n: &'a str, (antes, despues): &(String, String)) -> Option<&'a str> {
    let suelto = |borde: Option<char>| borde.is_none_or(|c| c == ' ' || es_cjk(c));
    let resto = n.strip_prefix(antes.as_str())?;
    let resto = resto.strip_suffix(despues.as_str())?;
    let junto = |parte: &str| parte.chars().next_back().is_some_and(es_cjk) || parte.chars().next().is_some_and(es_cjk);
    if !antes.is_empty() && !junto(antes) && !suelto(resto.chars().next()) {
        return None;
    }
    if !despues.is_empty() && !junto(despues) && !suelto(resto.chars().next_back()) {
        return None;
    }
    Some(resto.trim()).filter(|r| !r.is_empty())
}

/// «treinta segundos», «30 秒», «un minuto» → segundos.
fn tiempo(t: &str, l: &Lengua) -> Option<i32> {
    let con = |unidades: &[String], cada: i32| {
        unidades.iter().find_map(|u| {
            let cuantos = t.strip_suffix(u.as_str())?.trim();
            let n = cuantos.parse::<i32>().ok().or_else(|| l.numeros.get(cuantos).copied())?;
            n.checked_mul(cada).filter(|s| (1..=MAX_SEGUNDOS).contains(s))
        })
    };
    con(&l.minutos, 60).or_else(|| con(&l.segundos, 1))
}

fn en_lengua(n: &str, l: &Lengua) -> Option<Gesto> {
    if let Some(g) = l.frases.get(n) {
        return Some(g.clone());
    }
    for (lista, signo) in [(&l.adelantar, 1), (&l.retroceder, -1)] {
        if let Some(s) = lista.iter().filter_map(|p| hueco(n, p)).find_map(|t| tiempo(t, l)) {
            return Some(Gesto::Saltar { segundos: signo * s });
        }
    }
    let nombre = l.pulsar.iter().find_map(|p| hueco(n, p))?;
    // Una letra suelta no dice qué; un nombre delicado lo piensa el cerebro.
    let corto = nombre.chars().count() < 2 && !nombre.chars().any(es_cjk);
    (!corto && nombre.split(' ').count() <= MAX_PALABRAS && !es_delicado(nombre))
        .then(|| Gesto::Pulsar { nombre: nombre.to_string() })
}

/// Sonidos de quien piensa mientras habla («sube, eh, el scroll»).
const DUDAS: &[&str] = &["eh", "ehm", "mm", "mmm"];
/// Lo que se dice delante al corregir («pero baja un poco», «no, sube»).
const CORRIGE: &[&str] = &["pero ", "no ", "but ", "mais ", "ma ", "aber ", "mas "];

/// Sin dudas ni la palabra repetida al arrancar («Abre, abre el video…»).
fn sin_tropiezos(n: &str) -> String {
    let mut v: Vec<&str> = n.split(' ').filter(|p| !DUDAS.contains(p)).collect();
    while v.len() > 2 && v[0] == v[1] {
        v.remove(0);
    }
    v.join(" ")
}

/// El gesto que pide la frase, si es justo eso y nada más.
pub fn reconocer(texto: &str, asistente: &str) -> Option<Gesto> {
    let mut formas = vec![normalizar(texto), limpiar(texto, asistente)];
    if let Some((_, o)) = paquetes::activo() {
        formas.extend(paquete::formas(texto, asistente, o));
    }
    let mut todas: Vec<String> = Vec::new();
    for f in &formas {
        let f = sin_tropiezos(f);
        if let Some(r) = CORRIGE.iter().find_map(|c| f.strip_prefix(c)) {
            todas.push(sin_tropiezos(&limpiar(r, asistente)));
        }
        todas.push(f);
    }
    todas.iter().filter(|f| !f.is_empty()).find_map(|f| que_se_entienden().find_map(|l| en_lengua(f, l)))
}

/// ¿Lo que se va a pulsar envía, paga, borra, acepta…? Eso no se hace sin pensar.
pub fn es_delicado(nombre: &str) -> bool {
    let n = format!(" {}", normalizar(nombre));
    que_se_entienden().any(|l| {
        l.delicadas.iter().any(|d| if d.chars().any(es_cjk) { n.contains(d.as_str()) } else { n.contains(&format!(" {d}")) })
    })
}

/// ¿Se llama así el botón de saltar el anuncio? (El idioma de la página puede no ser el que se habla.)
pub fn es_boton_de_anuncio(nombre: &str) -> bool {
    let n = normalizar(nombre);
    !n.is_empty() && Idioma::TODOS.into_iter().any(|i| lengua(i).boton_anuncio.contains(&n))
}

// ───────────── elegir en la pantalla lo que se nombró ─────────────

/// De lo dicho tiene que encajar al menos esto.
const ENCAJE: f64 = 0.75;
/// Si otro encaja casi igual, es dudoso.
const VENTAJA: f64 = 0.1;

/// ¿Difieren como mucho en una letra (cambiada, de más o de menos)?
fn una_letra(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let igual = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (ra, rb) = (&a[igual..], &b[igual..]);
    match ra.len().cmp(&rb.len()) {
        std::cmp::Ordering::Equal => ra.is_empty() || ra[1..] == rb[1..],
        std::cmp::Ordering::Less => ra == &rb[1..],
        std::cmp::Ordering::Greater => &ra[1..] == rb,
    }
}

/// La misma palabra, aunque el oído la escribiera con una letra distinta.
fn misma_palabra(a: &str, b: &str) -> bool {
    a == b || (a.chars().count() >= 5 && b.chars().count() >= 5 && una_letra(a, b))
}

/// Qué parte de lo dicho (de 0 a 1, por letras) está en la etiqueta. «chat g pt» encaja con «ChatGPT» y al revés.
fn encaje(dicho: &str, etiqueta: &str) -> f64 {
    if dicho.chars().any(es_cjk) {
        return if etiqueta.replace(' ', "").contains(&dicho.replace(' ', "")) { 1.0 } else { 0.0 };
    }
    let d: Vec<&str> = dicho.split(' ').collect();
    let e: Vec<&str> = etiqueta.split(' ').collect();
    let largo = |p: &[&str]| p.iter().map(|x| x.chars().count()).sum::<usize>();
    let total = largo(&d);
    if total == 0 {
        return 0.0;
    }
    let (mut i, mut bien) = (0, 0);
    while i < d.len() {
        let juntas = (2..=3).rev().filter(|k| i + k <= d.len()).find(|k| e.contains(&d[i..i + k].concat().as_str()));
        let partida = || (2..=3).any(|k| e.windows(k).any(|v| v.concat() == d[i]));
        let cuantas = juntas.unwrap_or(1);
        if juntas.is_some() || e.iter().any(|x| misma_palabra(d[i], x)) || partida() {
            bien += largo(&d[i..i + cuantas]);
        }
        i += cuantas;
    }
    bien as f64 / total as f64
}

/// Cuál de las etiquetas que se ven es la que se nombró. `None` si ninguna encaja bien o hay dos posibles: es mejor
/// que mire el cerebro a pulsar lo que no era.
pub fn elegir<S: AsRef<str>>(etiquetas: &[S], dicho: &str) -> Option<usize> {
    let dicho = normalizar(dicho);
    let normales: Vec<String> = etiquetas.iter().map(|e| normalizar(e.as_ref())).collect();
    if let Some(i) = normales.iter().position(|e| *e == dicho) {
        return Some(i);
    }
    let notas: Vec<f64> = normales.iter().map(|e| encaje(&dicho, e)).collect();
    let mejor = notas.iter().copied().fold(0.0, f64::max);
    if mejor < ENCAJE {
        return None;
    }
    let cerca: Vec<usize> = (0..notas.len()).filter(|i| notas[*i] > mejor - VENTAJA).collect();
    // El título de un vídeo sale varias veces (la miniatura, el enlace con su duración): es el mismo si uno contiene
    // al otro.
    let corto = *cerca.iter().min_by_key(|i| normales[**i].chars().count())?;
    (notas[corto] >= ENCAJE && cerca.iter().all(|i| normales[*i].contains(&normales[corto]))).then_some(corto)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn g(texto: &str) -> Option<Gesto> {
        reconocer(texto, "Aura")
    }

    /// Todas las frases sueltas de un idioma, con su gesto.
    fn sueltas(p: &Palabras) -> Vec<(String, Gesto)> {
        Lengua::nueva(p).frases.into_iter().collect()
    }

    #[test]
    fn lo_que_se_pidio_de_verdad() {
        // Tal como lo oyó Aura el 22-12: las tres primeras costaron de 1,5 a 2 s cada una.
        let poco = |pasos| Some(Gesto::Desplazar { pasos, vago: true });
        assert_eq!(g("Baja un poco."), poco(3));
        assert_eq!(g("Pero baja de a poquito."), poco(3));
        assert_eq!(g("Sube eh el scroll por favor."), Some(Gesto::Desplazar { pasos: -6, vago: false }));
        assert_eq!(g("adelanta los otros treinta segundos"), Some(Gesto::Saltar { segundos: 30 }));
        let Some(Gesto::Pulsar { nombre }) = g("Abre, abre el video que dice Thear ch chat G Pt.") else { panic!() };
        assert_eq!(nombre, "thear ch chat g pt");
    }

    #[test]
    fn entiende_los_gestos_del_video() {
        assert_eq!(g("Aura, scroll down"), Some(Gesto::Desplazar { pasos: 6, vago: false }));
        assert_eq!(g("abre una pestaña nueva"), Some(Gesto::PestanaNueva));
        assert_eq!(g("oye Aura, cierra esta pestaña"), Some(Gesto::CerrarPestana));
        assert_eq!(g("vuelve a la página anterior por favor"), Some(Gesto::Atras));
        assert_eq!(g("salta el anuncio"), Some(Gesto::SaltarAnuncio));
        assert_eq!(g("necesito que adelantes el video un minuto"), Some(Gesto::Saltar { segundos: 60 }));
        assert_eq!(g("retrocede 10 segundos"), Some(Gesto::Saltar { segundos: -10 }));
        assert_eq!(g("dale clic a Configuración"), Some(Gesto::Pulsar { nombre: "configuracion".into() }));
        assert_eq!(g("30秒進めて"), Some(Gesto::Saltar { segundos: 30 }));
        assert_eq!(g("快进三十秒"), Some(Gesto::Saltar { segundos: 30 }));
        assert_eq!(g("spul 20 sekunden vor"), Some(Gesto::Saltar { segundos: 20 }));
    }

    #[test]
    fn lo_que_no_es_justo_un_gesto_va_al_cerebro() {
        for f in [
            "baja el volumen", "baja el archivo que me mandó Ana", "abre una pestaña nueva y busca vuelos", "adelanta el video por dos",
            "adelanta tres", "adelanta 9000 segundos", "abre el video del partido que jugó Tévez", "sube el archivo", "sube",
            "abre YouTube", "haz clic en", "cierra la ventana", "que dice ese correo",
        ] {
            assert_eq!(g(f), None, "{f}");
        }
    }

    #[test]
    fn lo_delicado_no_se_pulsa_sin_pensar() {
        for f in ["haz clic en Enviar", "haz clic en pagar ahora", "click on delete", "haz clic en aceptar", "点击购买"] {
            assert_eq!(g(f), None, "{f}");
        }
        assert!(es_delicado("Eliminar para siempre"));
        assert!(es_delicado("Cerrar sesión"));
        assert!(!es_delicado("Configuración"));
        assert!(!es_delicado("Reproducir"));
    }

    #[test]
    fn vago_solo_lo_que_no_nombra_la_pagina() {
        assert!(g("más").unwrap().es_vago());
        assert!(g("baja un poco").unwrap().es_vago());
        assert!(!g("baja la página").unwrap().es_vago());
        assert!(!g("abre una pestaña nueva").unwrap().es_vago());
    }

    #[test]
    fn los_treinta_idiomas_completos_y_entendidos() {
        for i in Idioma::TODOS {
            let p = leer(i);
            for (nombre, lista) in [
                ("bajar", &p.bajar), ("subir", &p.subir), ("bajar_poco", &p.bajar_poco), ("subir_poco", &p.subir_poco),
                ("repetir", &p.repetir), ("al_final", &p.al_final), ("al_principio", &p.al_principio),
                ("pestana_siguiente", &p.pestana_siguiente), ("pestana_anterior", &p.pestana_anterior),
                ("pestana_nueva", &p.pestana_nueva), ("cerrar_pestana", &p.cerrar_pestana), ("atras", &p.atras),
                ("recargar", &p.recargar), ("acercar", &p.acercar), ("alejar", &p.alejar), ("saltar_anuncio", &p.saltar_anuncio),
                ("boton_anuncio", &p.boton_anuncio), ("segundos", &p.segundos), ("minutos", &p.minutos), ("delicadas", &p.delicadas),
            ] {
                assert!(!lista.is_empty() && lista.iter().all(|f| !normalizar(f).is_empty()), "{nombre} vacío en {i:?}");
            }
            assert!(p.adelantar.iter().chain(&p.retroceder).all(|f| f.contains("{n}")), "falta el hueco en {i:?}");
            assert!(p.pulsar.iter().all(|f| f.contains("{x}")), "falta el hueco en {i:?}");
            // Con el idioma puesto, cada frase da su gesto.
            paquetes::activar(i);
            for (f, gesto) in sueltas(&p) {
                assert_eq!(g(&f), Some(gesto), "«{f}» en {i:?}");
            }
            for (plantilla, signo) in p.adelantar.iter().map(|x| (x, 1)).chain(p.retroceder.iter().map(|x| (x, -1))) {
                let f = plantilla.replace("{n}", &format!("30 {}", p.segundos[0]));
                assert_eq!(g(&f), Some(Gesto::Saltar { segundos: 30 * signo }), "«{f}» en {i:?}");
            }
            for plantilla in &p.pulsar {
                let f = plantilla.replace("{x}", "wikipedia");
                assert_eq!(g(&f), Some(Gesto::Pulsar { nombre: "wikipedia".into() }), "«{f}» en {i:?}");
            }
        }
    }

    #[test]
    fn ninguna_frase_pide_dos_cosas_en_los_idiomas_que_conviven() {
        let mut vistas: HashMap<String, (Idioma, Gesto)> = HashMap::new();
        for i in Idioma::TODOS.into_iter().filter(|i| paquetes::paquete(*i).is_none()) {
            for (f, gesto) in sueltas(&leer(i)) {
                if let Some((otro, antes)) = vistas.insert(f.clone(), (i, gesto.clone())) {
                    assert_eq!(antes, gesto, "«{f}» choca entre {otro:?} e {i:?}");
                }
            }
        }
    }

    #[test]
    fn no_le_quita_frases_a_las_ordenes_de_siempre() {
        for i in Idioma::TODOS.into_iter().filter(|i| paquetes::paquete(*i).is_none()) {
            for (f, _) in sueltas(&leer(i)) {
                assert_eq!(crate::locales::reconocer(&f, "Aura"), None, "«{f}» ({i:?}) ya era de los medios");
            }
        }
    }

    #[test]
    fn elige_lo_que_se_nombro() {
        let v = [
            "Inicio", "Dear ChatGPT, I Built a Boat… 100% Wood", "Dear ChatGPT, I Built a Boat… 100% Wood 11 minutos",
            "Cómo hacer arepas", "Guardar como", "Guardar todo", "Configuración",
        ];
        assert_eq!(elegir(&v, "dear chat g pt"), Some(1), "la miniatura y el enlace son el mismo vídeo");
        assert_eq!(elegir(&v, "como hacer arepa"), Some(3), "una letra de menos");
        assert_eq!(elegir(&v, "configuracion"), Some(6));
        assert_eq!(elegir(&v, "guardar"), None, "dos posibles: que mire el cerebro");
        assert_eq!(elegir(&v, "el partido de ayer"), None);
        assert_eq!(elegir(&["Guardar", "Guardar como"], "guardar"), Some(0));
        assert_eq!(elegir(&["今日のニュース", "設定"], "設定"), Some(1));
        assert_eq!(elegir::<&str>(&[], "algo"), None);
    }

    #[test]
    fn una_letra_de_diferencia() {
        assert!(una_letra("arepa", "arepas") && una_letra("casa", "cosa") && una_letra("hola", "hola"));
        assert!(!una_letra("casa", "cosas") && !una_letra("perro", "gato"));
    }

    #[test]
    fn reconoce_el_boton_de_saltar() {
        assert!(es_boton_de_anuncio("Omitir") && es_boton_de_anuncio("Skip Ad") && es_boton_de_anuncio("Skip"));
        assert!(!es_boton_de_anuncio("Omitir navegación") && !es_boton_de_anuncio(""));
    }
}
