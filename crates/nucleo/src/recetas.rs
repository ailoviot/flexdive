//! Recetas aprendidas: lo que el cerebro ya hizo bien una vez se repite sin la IA, también con otros valores.
//!
//! De «busca gatos en wikipedia» y un plan (`hacer_pasos`) que abre `…/w/index.php?search=gatos` sale la receta
//! «busca {1} en wikipedia»; «busca perros salchicha en wikipedia» la repite con `perros+salchicha`. Los huecos salen
//! solo de lo que la persona dictó (lo que se escribe y la consulta de una dirección web), nunca de títulos de
//! ventana, controles ni programas: «Calculadora» no es un hueco. Se compara sin mayúsculas, tildes ni signos, pero
//! lo que se pone en el hueco sale de la orden nueva tal cual. También se aprende cuando el cerebro solo usó la
//! herramienta `abrir` (`aprender_apertura`): vale como el plan «abrir y esperar a que cargue», y su respuesta final,
//! si es solo un acuse, hace de `al_terminar`.
//!
//! Ante la duda no se aprende: una receta que falta solo cuesta velocidad; una equivocada hace algo mal.
//! - No se aprende: una orden que señala lo que hay en pantalla o lo dicho antes («esto», «ábrelo», «la de antes»,
//!   «this», «ça», «これ», «这个»…, en los 11 idiomas); un plan con clics o arrastres por coordenadas, que mira la pantalla al
//!   final o que no empieza abriendo algo (o trayendo una ventana que la orden nombra); un plan que escribe o busca
//!   algo que la persona no dijo (salió de la pantalla, de lo hablado antes o de la IA) o que abre una ruta.
//! - Sin huecos (solo vale la misma orden): si un valor sale varias veces en la orden, si dos huecos van pegados, si
//!   un valor también está en un título, un control o un programa del plan, o si lo que dice al terminar trae algo
//!   que pudo calcular (un número, una traducción).
//!
//! Puro: sin reloj, sin archivos ni sistema. La app guarda y lee el JSON (`a_json`, `de_json`).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::locales::{AccionLocal, es_cjk, limpiar, normalizar};
use crate::pasos::decodificar;
use crate::sesion::es_ruido;

/// Recetas que se guardan como mucho: si sobran, se va la menos usada y, entre esas, la que lleva más sin usarse.
pub const TOPE: usize = 300;
/// Versión del JSON: con otra se empieza de cero.
const VERSION: u32 = 1;
/// Órdenes más largas no se aprenden (en chino, japonés y coreano cuenta cada letra).
const MAX_PALABRAS: usize = 60;
/// Pasos de un plan, como en las manos.
const MAX_PASOS: usize = 50;
/// Lo que se espera tras abrir, si el cerebro no esperó: las manos lo cortan en cuanto la pantalla se queda quieta.
const ESPERA_TRAS_ABRIR_S: f64 = 2.0;
/// Lo más largo que se acepta como acuse al terminar («Listo, busqué … en Wikipedia.»).
const MAX_PALABRAS_ACUSE: usize = 30;

/// Una receta lista para hacerse con la orden nueva.
#[derive(Clone, Debug, PartialEq)]
pub struct Instancia {
    /// Identificador estable de la receta (para `usada` y `fallo`).
    pub id: u64,
    /// Lo que se abrió sin la IA la vez que se aprendió («abre Word y…»): va primero, igual que entonces.
    pub adelanto: Option<AccionLocal>,
    /// El plan para las manos, como el de `hacer_pasos`: `{"pasos": [{accion, valor?, enter?, segundos?}]}`.
    pub plan: Value,
    /// Lo que se dice al acabar, con los valores de la orden nueva.
    pub al_terminar: String,
    /// La receta, legible («busca {1} en wikipedia»), para el registro.
    pub patron: String,
}

/// Todas las recetas aprendidas.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Recetario {
    version: u32,
    /// Reloj lógico: sube con cada receta aprendida o usada (dice cuál lleva más tiempo sin usarse).
    #[serde(default)]
    reloj: u64,
    #[serde(default)]
    ultimo_id: u64,
    #[serde(default)]
    recetas: Vec<Receta>,
}

impl Default for Recetario {
    fn default() -> Self {
        Recetario { version: VERSION, reloj: 0, ultimo_id: 0, recetas: Vec::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Receta {
    id: u64,
    /// La orden normalizada, palabra por palabra, con `{n}` en los huecos: «busca {1} en wikipedia».
    patron: String,
    #[serde(default)]
    huecos: Vec<Hueco>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    apertura: Option<Apertura>,
    pasos: Vec<Paso>,
    al_terminar: Vec<Trozo>,
    /// La orden con que se aprendió.
    ejemplo: String,
    #[serde(default)]
    usos: u32,
    #[serde(default)]
    ultimo: u64,
}

/// Lo que se sabe del valor con que se aprendió un hueco, para no aceptar cualquier cosa en su lugar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Hueco {
    /// Sus palabras (el nuevo puede traer algunas más, no muchas).
    palabras: usize,
    /// Era un número: el nuevo también.
    numero: bool,
    /// Llevaba «y», «and»…: el nuevo también puede.
    union: bool,
    /// Llevaba alguna palabra fija de la orden: el nuevo también puede.
    fijas: bool,
}

/// Lo que se abrió sin la IA antes de pedirle el resto (el adelanto de `locales`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Apertura {
    Abrir { objetivo: String, nombre: String },
    Programa { nombre: String },
}

impl Apertura {
    fn accion(&self) -> AccionLocal {
        match self {
            Apertura::Abrir { objetivo, nombre } => AccionLocal::Abrir { objetivo: objetivo.clone(), nombre: nombre.clone() },
            Apertura::Programa { nombre } => AccionLocal::AbrirPrograma { nombre: nombre.clone() },
        }
    }

    fn textos(&self) -> Vec<&str> {
        match self {
            Apertura::Abrir { objetivo, nombre } => vec![objetivo.as_str(), nombre.as_str()],
            Apertura::Programa { nombre } => vec![nombre.as_str()],
        }
    }
}

/// Un paso del plan con su valor como plantilla.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Paso {
    accion: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    valor: Option<Vec<Trozo>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    enter: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    segundos: Option<f64>,
}

/// Un trozo de una plantilla: texto fijo o el valor de un hueco (codificado si va dentro de una dirección web).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Trozo {
    Texto(String),
    Hueco {
        n: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        url: Option<Espacio>,
    },
}

/// Cómo iban los espacios en la dirección web original: «perros+salchicha» o «perros%20salchicha».
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Espacio {
    Mas,
    Por20,
}

impl Recetario {
    pub fn len(&self) -> usize {
        self.recetas.len()
    }

    pub fn is_empty(&self) -> bool {
        self.recetas.is_empty()
    }

    /// Olvida las recetas de una sola palabra que se guardaron antes de dejar de aprenderlas. `true` si había.
    pub fn quitar_sueltas(&mut self) -> bool {
        let antes = self.recetas.len();
        self.recetas.retain(|r| !una_palabra(&legible(&r.patron)));
        self.recetas.len() != antes
    }

    /// Aprende de una orden que el cerebro resolvió con un solo plan que salió entero. `plan` es la entrada de
    /// `hacer_pasos` (con su `al_terminar`); `adelanto`, lo que se abrió sin la IA antes de pedirle el resto.
    /// Devuelve la receta legible («busca {1} en wikipedia») o por qué no se aprendió.
    pub fn aprender(
        &mut self,
        orden: &str,
        asistente: &str,
        plan: &Value,
        adelanto: Option<&AccionLocal>,
    ) -> Result<String, String> {
        // Una palabra suelta casi siempre es un trozo de otra frase o algo mal oído («Clut?» quedó como «abre Claude»
        // el 22-12): cuesta poco preguntarlo a la IA otra vez.
        if una_palabra(&normas(&palabras_de_orden(orden, asistente)).join(" ")) {
            return Err("es una sola palabra".into());
        }
        let receta = armar(orden, asistente, plan, adelanto)?;
        let patron = legible(&receta.patron);
        self.reloj += 1;
        let reloj = self.reloj;
        if let Some(r) = self.recetas.iter_mut().find(|r| r.patron == receta.patron) {
            // La misma orden (o la misma forma): vale lo último que salió bien.
            let (id, usos) = (r.id, r.usos);
            *r = Receta { id, usos, ultimo: reloj, ..receta };
            return Ok(patron);
        }
        self.ultimo_id += 1;
        let id = self.ultimo_id;
        self.recetas.push(Receta { id, ultimo: reloj, ..receta });
        while self.recetas.len() > TOPE {
            let sobra = self
                .recetas
                .iter()
                .enumerate()
                .filter(|(_, r)| r.id != id)
                .min_by_key(|(_, r)| (r.usos.min(3), r.ultimo))
                .map(|(i, _)| i);
            match sobra {
                Some(i) => {
                    self.recetas.remove(i);
                }
                None => break,
            }
        }
        Ok(patron)
    }

    /// Aprende de una orden que el cerebro resolvió abriendo una sola cosa con la herramienta `abrir` (sin
    /// argumentos; como mucho esperó después, `espera` segundos) y diciendo `dicho` al final. Se guarda como el plan
    /// equivalente (abrir y esperar a que cargue) con `dicho` de `al_terminar`, solo si es un acuse: cada palabra
    /// está en la orden, en lo abierto o entre las de siempre («listo», «busqué», «done»…), sin números que la orden
    /// no traiga. Con lo demás, como `aprender`.
    pub fn aprender_apertura(
        &mut self,
        orden: &str,
        asistente: &str,
        objetivo: &str,
        espera: Option<f64>,
        dicho: &str,
        adelanto: Option<&AccionLocal>,
    ) -> Result<String, String> {
        let (objetivo, dicho) = (objetivo.trim(), dicho.trim());
        if objetivo.is_empty() {
            return Err("no se sabe qué abrió".into());
        }
        if dicho.is_empty() || es_ruido(dicho) {
            return Err("no dijo nada al terminar".into());
        }
        let mut conocidas: HashSet<String> = normas(&palabras_de_orden(orden, asistente)).into_iter().collect();
        let abierto = if es_url(objetivo) { decodificar(objetivo) } else { objetivo.to_string() };
        conocidas.extend(normas(&palabras(&abierto)).into_iter().filter(|p| !es_numero(p)));
        match adelanto {
            Some(AccionLocal::Abrir { objetivo, nombre }) => {
                conocidas.extend(normas(&palabras(&format!("{objetivo} {nombre}"))).into_iter().filter(|p| !es_numero(p)));
            }
            Some(AccionLocal::AbrirPrograma { nombre }) => conocidas.extend(normas(&palabras(nombre))),
            _ => {}
        }
        if !es_acuse(dicho, &conocidas) {
            return Err(format!("lo que dijo al terminar («{dicho}») trae más que un acuse"));
        }
        let segundos = espera.filter(|s| s.is_finite() && *s > 0.0).unwrap_or(ESPERA_TRAS_ABRIR_S).clamp(1.0, 5.0);
        let plan = json!({
            "pasos": [{"accion": "abrir", "valor": objetivo}, {"accion": "esperar", "segundos": segundos}],
            "al_terminar": dicho,
        });
        self.aprender(orden, asistente, &plan, adelanto)
    }

    /// La receta para esta orden, lista para hacerse. Si encajan varias, la más concreta (más palabras fijas); si
    /// empatan y harían cosas distintas, ninguna.
    pub fn buscar(&self, orden: &str, asistente: &str) -> Option<Instancia> {
        if self.recetas.is_empty() {
            return None;
        }
        let toks = palabras_de_orden(orden, asistente);
        if toks.is_empty() || toks.len() > MAX_PALABRAS || senala(orden, asistente).is_some() {
            return None;
        }
        let orden_n = normas(&toks);
        let mut mejor: Option<(usize, Instancia)> = None;
        let mut empate = false;
        for r in &self.recetas {
            let Some(piezas) = leer_patron(&r.patron) else { continue };
            let Some(tramos) = encajar(&piezas, &orden_n, r.huecos.len()) else { continue };
            let fijas: HashSet<&str> = piezas
                .iter()
                .filter_map(|p| match p {
                    Pieza::Palabra(w) => Some(w.as_str()),
                    Pieza::Hueco(_) => None,
                })
                .collect();
            if !tramos.iter().zip(&r.huecos).all(|(&(a, b), h)| h.vale(&orden_n[a..b], &fijas)) {
                continue;
            }
            let cuantas = piezas.len() - r.huecos.len();
            let inst = r.instanciar(orden, &toks, &tramos);
            match &mejor {
                Some((c, _)) if *c > cuantas => {}
                Some((c, otra)) if *c == cuantas => empate |= otra.plan != inst.plan || otra.adelanto != inst.adelanto,
                _ => {
                    mejor = Some((cuantas, inst));
                    empate = false;
                }
            }
        }
        if empate { None } else { mejor.map(|(_, i)| i) }
    }

    /// Salió entera otra vez: cuenta como usada (las más usadas son las últimas en irse).
    pub fn usada(&mut self, id: u64) {
        self.reloj += 1;
        let reloj = self.reloj;
        if let Some(r) = self.recetas.iter_mut().find(|r| r.id == id) {
            r.usos = r.usos.saturating_add(1);
            r.ultimo = reloj;
        }
    }

    /// No salió entera (cambió el programa o la pantalla): se olvida; la próxima vez la resuelve el cerebro y, si le
    /// sale bien, se vuelve a aprender. `true` si existía.
    pub fn fallo(&mut self, id: u64) -> bool {
        let antes = self.recetas.len();
        self.recetas.retain(|r| r.id != id);
        self.recetas.len() != antes
    }

    pub fn olvidar_todo(&mut self) {
        self.recetas.clear();
    }

    pub fn a_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// Lee las recetas guardadas; las que no se entiendan se descartan. `Err` si el archivo no sirve (otra versión,
    /// JSON roto): la app empieza de cero.
    pub fn de_json(json: &str) -> Result<Recetario, String> {
        let mut r: Recetario = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if r.version != VERSION {
            return Err(format!("las recetas son de la versión {} (esta es la {VERSION})", r.version));
        }
        r.recetas.retain(Receta::sana);
        r.ultimo_id = r.recetas.iter().map(|x| x.id).max().unwrap_or(0).max(r.ultimo_id);
        Ok(r)
    }
}

impl Receta {
    /// Bien formada: cada hueco sale una vez en el patrón y las plantillas solo usan huecos que existen.
    fn sana(&self) -> bool {
        let Some(piezas) = leer_patron(&self.patron) else { return false };
        let mut vistos = vec![false; self.huecos.len()];
        for p in &piezas {
            if let Pieza::Hueco(n) = p {
                match vistos.get_mut(*n) {
                    Some(v) if !*v => *v = true,
                    _ => return false,
                }
            }
        }
        let bien = |t: &[Trozo]| t.iter().all(|x| !matches!(x, Trozo::Hueco { n, .. } if *n >= self.huecos.len()));
        vistos.iter().all(|v| *v)
            && !self.pasos.is_empty()
            && self.pasos.iter().all(|p| ACCIONES.contains(&p.accion.as_str()) && p.valor.as_deref().is_none_or(bien))
            && bien(&self.al_terminar)
    }

    fn instanciar(&self, orden: &str, toks: &[Palabra], tramos: &[(usize, usize)]) -> Instancia {
        let valores: Vec<String> = tramos.iter().map(|&(a, b)| orden[toks[a].inicio..toks[b - 1].fin].to_string()).collect();
        let pasos: Vec<Value> = self
            .pasos
            .iter()
            .map(|p| {
                let mut o = Map::new();
                o.insert("accion".into(), Value::String(p.accion.clone()));
                if let Some(v) = &p.valor {
                    o.insert("valor".into(), Value::String(llenar(v, &valores)));
                }
                if let Some(e) = p.enter {
                    o.insert("enter".into(), Value::Bool(e));
                }
                if let Some(s) = p.segundos {
                    o.insert("segundos".into(), json!(s));
                }
                Value::Object(o)
            })
            .collect();
        Instancia {
            id: self.id,
            adelanto: self.apertura.as_ref().map(Apertura::accion),
            plan: json!({ "pasos": pasos }),
            al_terminar: llenar(&self.al_terminar, &valores),
            patron: legible(&self.patron),
        }
    }
}

impl Hueco {
    /// ¿Puede ir este valor (ya normalizado) en el hueco?
    fn vale(&self, valor: &[String], fijas: &HashSet<&str>) -> bool {
        let n = valor.len();
        if n == 0 || n > (self.palabras * 3).max(self.palabras + 5) {
            return false;
        }
        if self.numero && !valor.iter().all(|p| es_numero(p)) {
            return false;
        }
        if !self.union && tiene_union(valor) {
            return false;
        }
        // Un artículo o una preposición de la orden sí puede ir («el señor de los anillos» tras «en el navegador»).
        self.fijas || !valor.iter().any(|p| fijas.contains(p.as_str()) && !MENUDAS.contains(&p.as_str()))
    }
}

/// Artículos y preposiciones: que estén en la parte fija de la orden no impide que también vayan en un valor.
const MENUDAS: &[&str] = &[
    "el", "la", "los", "las", "lo", "un", "una", "en", "de", "del", "al", "a", "the", "an", "of", "in", "on", "at", "le",
    "les", "l", "du", "des", "une", "il", "di", "da", "der", "die", "das", "den", "dem", "o", "os", "as", "do", "na", "no",
    "em", "um", "uma",
];

// ───────────── aprender ─────────────

/// ¿Una palabra suelta? (En chino, japonés y coreano una orden entera puede ir sin espacios.)
fn una_palabra(orden: &str) -> bool {
    !orden.trim().contains(' ') && !orden.chars().any(es_cjk)
}

/// Las acciones de un plan que se pueden repetir (`clic` y `arrastrar` no: sus coordenadas dependen de la pantalla).
const ACCIONES: &[&str] = &["abrir", "enfocar", "esperar_ventana", "pulsar", "esperar_control", "escribir", "teclas", "esperar"];

/// Las que van por coordenadas: se reconocen solo para decir por qué no se aprenden.
const CON_COORDENADAS: &[&str] = &["clic", "arrastrar"];

/// Los mismos alias que aceptan las manos (`manos::dominio`).
const ALIAS: &[(&str, &str)] = &[
    ("abre", "abrir"),
    ("open", "abrir"),
    ("enfoca", "enfocar"),
    ("focus", "enfocar"),
    ("wait_window", "esperar_ventana"),
    ("wait_for_window", "esperar_ventana"),
    ("pulsa", "pulsar"),
    ("pulsar_control", "pulsar"),
    ("wait_control", "esperar_control"),
    ("wait_for_control", "esperar_control"),
    ("escribe", "escribir"),
    ("type", "escribir"),
    ("write", "escribir"),
    ("tecla", "teclas"),
    ("key", "teclas"),
    ("keys", "teclas"),
    ("hotkey", "teclas"),
    ("click", "clic"),
    ("arrastra", "arrastrar"),
    ("drag", "arrastrar"),
    ("espera", "esperar"),
    ("wait", "esperar"),
    ("sleep", "esperar"),
];

/// La acción con su nombre de siempre («click» → «clic»); `None` si no se conoce.
fn accion_de(crudo: &str) -> Option<&'static str> {
    let a: String = crudo.trim().to_lowercase().chars().map(|c| if c == ' ' || c == '-' { '_' } else { c }).collect();
    let canonica = ALIAS.iter().find(|(alias, _)| *alias == a).map_or(a.as_str(), |(_, c)| *c);
    ACCIONES.iter().chain(CON_COORDENADAS).copied().find(|x| *x == canonica)
}

/// Un paso tal como llegó en el plan, ya revisado.
struct PasoLeido {
    accion: &'static str,
    valor: Option<String>,
    enter: Option<bool>,
    segundos: Option<f64>,
}

/// Otros nombres con que llega `valor` (los de `manos::herramientas`).
const ALIAS_DE_VALOR: &[&str] = &[
    "texto", "text", "value", "nombre", "titulo", "objetivo", "combinacion", "control", "ventana", "programa", "url", "archivo", "tecla", "key",
    "keys", "teclas",
];

fn leer_paso(v: &Value) -> Result<PasoLeido, String> {
    let o = v.as_object().ok_or("no es un objeto")?;
    let crudo = o.get("accion").and_then(Value::as_str).unwrap_or("");
    let accion = accion_de(crudo).ok_or_else(|| format!("tiene una acción que no conozco («{}»)", crudo.trim()))?;
    let hay = |k: &str| o.get(k).is_some_and(|v| !v.is_null());
    if accion == "arrastrar" || hay("puntos") {
        return Err("arrastra el ratón por coordenadas (dependen de la pantalla)".into());
    }
    if accion == "clic" || hay("x") || hay("y") {
        return Err("hace clic en coordenadas (dependen de la pantalla)".into());
    }
    // Algunos modelos mandan el valor con otro nombre: las manos lo entienden y la receta también.
    let valor = match o.get("valor").filter(|v| !v.is_null()).or_else(|| ALIAS_DE_VALOR.iter().find_map(|a| o.get(*a))) {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(_) => return Err("tiene un valor que no es texto".into()),
    };
    let enter = match o.get("enter") {
        None | Some(Value::Null) => None,
        Some(Value::Bool(b)) => Some(*b),
        Some(_) => return Err("tiene un enter que no es sí o no".into()),
    };
    if accion == "escribir" && valor.is_none() && o.keys().any(|k| !matches!(k.as_str(), "accion" | "valor" | "enter" | "segundos")) {
        return Err("escribe algo que no se sabe leer".into());
    }
    let segundos = match o.get("segundos") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_f64().ok_or("tiene unos segundos que no son un número")?),
    };
    Ok(PasoLeido { accion, valor, enter, segundos })
}

/// Un texto del plan que dictó la persona (lo que se escribe, la consulta de una web), partido en trozos de la orden.
struct Dictado {
    paso: usize,
    /// Dónde está dentro del valor del paso (en bytes; lo que se escribe va entero).
    rango: (usize, usize),
    /// `Some`: va dentro de una dirección web, codificado así.
    url: Option<Espacio>,
    /// Lo dictado (decodificado, si iba en una dirección web).
    texto: String,
    /// Cada trozo: dónde está en `texto` y qué palabras de la orden son (inicio y fin).
    trozos: Vec<((usize, usize), (usize, usize))>,
    /// Algún trozo sale varias veces en la orden: no se sabe cuál es.
    ambiguo: bool,
}

/// Parte lo dictado en trozos que la orden dice seguidos (los más largos posibles). `Err` si alguna palabra no está
/// en la orden: salió de la pantalla, de lo hablado antes o de la IA.
fn dictado(paso: usize, rango: (usize, usize), url: Option<Espacio>, texto: String, orden: &[String]) -> Result<Dictado, String> {
    let ps = palabras(&texto);
    let pn = normas(&ps);
    let mut trozos = Vec::new();
    let mut ambiguo = false;
    let mut k = 0;
    while k < ps.len() {
        let hallado = (k + 1..=ps.len()).rev().find_map(|m| {
            let donde = apariciones(orden, &pn[k..m]);
            (!donde.is_empty()).then_some((m, donde))
        });
        let Some((m, donde)) = hallado else {
            return Err(format!("escribe o busca «{}», que la persona no dijo", &texto[ps[k].inicio..ps[k].fin]));
        };
        ambiguo |= donde.len() > 1;
        trozos.push(((ps[k].inicio, ps[m - 1].fin), (donde[0], donde[0] + m - k)));
        k = m;
    }
    Ok(Dictado { paso, rango, url, texto, trozos, ambiguo })
}

fn armar(orden: &str, asistente: &str, plan: &Value, adelanto: Option<&AccionLocal>) -> Result<Receta, String> {
    let toks = palabras_de_orden(orden, asistente);
    if toks.is_empty() {
        return Err("la orden está vacía".into());
    }
    if toks.len() > MAX_PALABRAS {
        return Err("la orden es muy larga".into());
    }
    if let Some(p) = senala(orden, asistente) {
        return Err(format!("la orden señala algo de la pantalla o de antes («{p}»)"));
    }
    let apertura = match adelanto {
        None => None,
        Some(AccionLocal::Abrir { objetivo, nombre }) => Some(Apertura::Abrir { objetivo: objetivo.clone(), nombre: nombre.clone() }),
        Some(AccionLocal::AbrirPrograma { nombre }) => Some(Apertura::Programa { nombre: nombre.clone() }),
        Some(_) => return Err("lo primero lo hizo una acción local que no es abrir".into()),
    };
    let plan = plan.as_object().ok_or("el plan no es un objeto")?;
    if plan.get("ver_al_final").and_then(Value::as_bool) == Some(true) {
        return Err("el plan mira la pantalla al final".into());
    }
    let al_terminar = plan
        .get("al_terminar")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty() && !es_ruido(s))
        .ok_or("el plan no deja dicho qué decir al terminar")?;
    let crudos = plan.get("pasos").and_then(Value::as_array).filter(|p| !p.is_empty()).ok_or("el plan no tiene pasos")?;
    if crudos.len() > MAX_PASOS {
        return Err("el plan tiene demasiados pasos".into());
    }
    let pasos = crudos
        .iter()
        .enumerate()
        .map(|(i, p)| leer_paso(p).map_err(|e| format!("el paso {} {e}", i + 1)))
        .collect::<Result<Vec<_>, _>>()?;
    let orden_n = normas(&toks);
    // Si lo adelantado era la misma web que el plan abre al empezar («abre Wikipedia y busca…»), sobra: la receta
    // abre la búsqueda de una vez, sin la portada en otra pestaña.
    let apertura = apertura.filter(|a| !misma_web(a, &pasos));

    // Que no dependa de lo que había delante: empieza abriendo algo, o trayendo una ventana que la orden nombra.
    let empieza = apertura.is_some()
        || match (pasos[0].accion, pasos[0].valor.as_deref()) {
            ("abrir", _) => true,
            ("enfocar" | "esperar_ventana", Some(titulo)) => {
                let t = normas(&palabras(titulo));
                !t.is_empty() && !apariciones(&orden_n, &t).is_empty()
            }
            _ => false,
        };
    if !empieza {
        return Err("el plan no empieza abriendo algo ni trayendo una ventana que la orden nombre".into());
    }

    // Lo dictado: lo que se escribe y lo que se busca en una web.
    let mut dictados = Vec::new();
    for (i, p) in pasos.iter().enumerate() {
        let Some(v) = p.valor.as_deref() else { continue };
        match p.accion {
            "escribir" => dictados.push(dictado(i, (0, v.len()), None, v.to_string(), &orden_n)?),
            "abrir" if es_ruta(v) => return Err(format!("abre una ruta («{v}»)")),
            "abrir" if fecha_ajena(v, &orden_n) => return Err(format!("abre algo con un año que la orden no dice («{v}»)")),
            "abrir" if es_url(v) => {
                for (a, b, e) in consultas_de_url(v) {
                    dictados.push(dictado(i, (a, b), Some(e), decodificar(&v[a..b]), &orden_n)?);
                }
            }
            _ => {}
        }
    }

    // Lo fijo del plan: títulos, controles, programas, teclas, lo de una web que no es la consulta, lo abierto antes.
    let mut fijo: Vec<Vec<String>> = Vec::new();
    for (i, p) in pasos.iter().enumerate() {
        let Some(v) = p.valor.as_deref() else { continue };
        let url = es_url(v);
        let leer = |s: &str| normas(&palabras(&if url { decodificar(s) } else { s.to_string() }));
        let mut rangos: Vec<(usize, usize)> = dictados.iter().filter(|d| d.paso == i).map(|d| d.rango).collect();
        rangos.sort_unstable();
        let mut desde = 0;
        for (a, b) in rangos {
            fijo.push(leer(&v[desde..a]));
            desde = b;
        }
        fijo.push(leer(&v[desde..]));
    }
    if let Some(a) = &apertura {
        fijo.extend(a.textos().into_iter().map(|t| normas(&palabras(t))));
    }

    // Los huecos: cada trozo de la orden que se dictó. Si algo no está claro, solo vale la misma orden.
    let mut tramos: Vec<(usize, usize)> = dictados.iter().flat_map(|d| d.trozos.iter().map(|t| t.1)).collect();
    tramos.sort_unstable();
    tramos.dedup();
    let en_huecos: HashSet<usize> = tramos.iter().flat_map(|&(a, b)| a..b).collect();
    let fijas: HashSet<String> =
        orden_n.iter().enumerate().filter(|(i, _)| !en_huecos.contains(i)).map(|(_, p)| p.clone()).collect();
    let claros = !tramos.is_empty()
        && !dictados.iter().any(|d| d.ambiguo)
        && huecos_claros(&tramos, orden_n.len())
        && !tramos.iter().any(|&(a, b)| fijo.iter().any(|f| !apariciones(f, &orden_n[a..b]).is_empty()));
    let dicho = if claros {
        let mut permitidas: HashSet<String> = DICHO_COMUN.iter().map(|s| s.to_string()).collect();
        permitidas.extend(DICHO_COMUN_CJK.chars().map(String::from));
        permitidas.extend(fijas.iter().cloned());
        permitidas.extend(fijo.iter().flatten().cloned());
        plantilla_dicha(al_terminar, &tramos, &orden_n, &permitidas)
    } else {
        None
    };
    let (tramos, al_terminar) = match dicho {
        Some(d) => (tramos, d),
        None => (Vec::new(), vec![Trozo::Texto(al_terminar.to_string())]),
    };

    let huecos = tramos
        .iter()
        .map(|&(a, b)| {
            let v = &orden_n[a..b];
            Hueco {
                palabras: b - a,
                numero: v.iter().all(|p| es_numero(p)),
                union: tiene_union(v),
                fijas: v.iter().any(|p| fijas.contains(p)),
            }
        })
        .collect();
    let pasos = pasos
        .iter()
        .enumerate()
        .map(|(i, p)| Paso {
            accion: p.accion.to_string(),
            valor: p.valor.as_deref().map(|v| plantilla_valor(v, i, &dictados, &tramos)),
            enter: p.enter,
            segundos: p.segundos,
        })
        .collect();
    Ok(Receta {
        id: 0,
        patron: patron_de(&orden_n, &tramos),
        huecos,
        apertura,
        pasos,
        al_terminar,
        ejemplo: orden.trim().to_string(),
        usos: 0,
        ultimo: 0,
    })
}

/// Huecos que se pueden volver a encontrar: ni solapados ni pegados, y con más palabras fijas que huecos (dos como
/// mínimo).
fn huecos_claros(tramos: &[(usize, usize)], total: usize) -> bool {
    if tramos.windows(2).any(|w| w[1].0 <= w[0].1) {
        return false;
    }
    let fijas = total - tramos.iter().map(|(a, b)| b - a).sum::<usize>();
    fijas >= 2 && fijas >= tramos.len()
}

/// «busca {1} en wikipedia»: la orden con los huecos numerados.
fn patron_de(orden: &[String], tramos: &[(usize, usize)]) -> String {
    let mut v = Vec::new();
    let mut i = 0;
    while i < orden.len() {
        match tramos.iter().position(|t| t.0 == i) {
            Some(n) => {
                v.push(format!("{{{}}}", n + 1));
                i = tramos[n].1;
            }
            None => {
                v.push(orden[i].clone());
                i += 1;
            }
        }
    }
    v.join(" ")
}

/// El valor de un paso como plantilla: lo dictado, con sus huecos; lo demás, tal cual.
fn plantilla_valor(valor: &str, paso: usize, dictados: &[Dictado], tramos: &[(usize, usize)]) -> Vec<Trozo> {
    if tramos.is_empty() {
        return vec![Trozo::Texto(valor.to_string())];
    }
    let mut propios: Vec<&Dictado> = dictados.iter().filter(|d| d.paso == paso).collect();
    propios.sort_by_key(|d| d.rango.0);
    let mut trozos = Vec::new();
    let mut desde = 0;
    for d in propios {
        trozos.push(Trozo::Texto(valor[desde..d.rango.0].to_string()));
        let pegar = |s: &str| d.url.map_or_else(|| s.to_string(), |e| codificar(s, e));
        let mut dentro = 0;
        for &((a, b), tramo) in &d.trozos {
            trozos.push(Trozo::Texto(pegar(&d.texto[dentro..a])));
            match tramos.iter().position(|t| *t == tramo) {
                Some(n) => trozos.push(Trozo::Hueco { n, url: d.url }),
                None => trozos.push(Trozo::Texto(pegar(&d.texto[a..b]))),
            }
            dentro = b;
        }
        trozos.push(Trozo::Texto(pegar(&d.texto[dentro..])));
        desde = d.rango.1;
    }
    trozos.push(Trozo::Texto(valor[desde..].to_string()));
    juntar(trozos)
}

/// Lo que dice al terminar, con los huecos («Listo, busqué {1}.»). `None` si trae algo que pudo calcular a partir de
/// lo dictado (un número, una traducción): palabras que no están en la orden, en el plan ni entre las de siempre
/// («listo», «done», «完了»…), o un número dictado (podría ser el resultado).
fn plantilla_dicha(
    dicho: &str,
    tramos: &[(usize, usize)],
    orden: &[String],
    permitidas: &HashSet<String>,
) -> Option<Vec<Trozo>> {
    let ps = palabras(dicho);
    let pn = normas(&ps);
    let mut trozos = Vec::new();
    let (mut desde, mut k) = (0, 0);
    while k < ps.len() {
        let hueco = tramos
            .iter()
            .enumerate()
            .filter(|(_, (a, b))| pn.get(k..k + (b - a)) == Some(&orden[*a..*b]))
            .max_by_key(|(_, (a, b))| b - a);
        if let Some((n, &(a, b))) = hueco {
            if orden[a..b].iter().all(|p| es_numero(p)) {
                return None;
            }
            trozos.push(Trozo::Texto(dicho[desde..ps[k].inicio].to_string()));
            trozos.push(Trozo::Hueco { n, url: None });
            k += b - a;
            desde = ps[k - 1].fin;
        } else if permitidas.contains(&pn[k]) {
            k += 1;
        } else {
            return None;
        }
    }
    trozos.push(Trozo::Texto(dicho[desde..].to_string()));
    Some(juntar(trozos))
}

/// ¿Es solo un acuse («Listo, busqué Gabriel García Márquez en Wikipedia.»)? Cada palabra está en `conocidas` (la
/// orden, lo abierto) o entre las de siempre, y no trae un número que no esté en `conocidas`.
fn es_acuse(dicho: &str, conocidas: &HashSet<String>) -> bool {
    let ps = palabras(dicho);
    !ps.is_empty()
        && ps.len() <= MAX_PALABRAS_ACUSE
        && ps.iter().all(|p| {
            let w = p.norma.as_str();
            conocidas.contains(w)
                || (!es_numero(w)
                    && (DICHO_COMUN.contains(&w) || (w.chars().count() == 1 && DICHO_COMUN_CJK.contains(w))))
        })
}

/// Junta los textos seguidos y quita los vacíos.
fn juntar(trozos: Vec<Trozo>) -> Vec<Trozo> {
    let mut v: Vec<Trozo> = Vec::new();
    for t in trozos {
        if let Trozo::Texto(s) = &t {
            if s.is_empty() {
                continue;
            }
            if let Some(Trozo::Texto(previo)) = v.last_mut() {
                previo.push_str(s);
                continue;
            }
        }
        v.push(t);
    }
    v
}

fn llenar(plantilla: &[Trozo], valores: &[String]) -> String {
    let mut s = String::new();
    for t in plantilla {
        match t {
            Trozo::Texto(x) => s.push_str(x),
            Trozo::Hueco { n, url } => {
                let v = valores.get(*n).map_or("", String::as_str);
                match url {
                    Some(e) => s.push_str(&codificar(v, *e)),
                    None => s.push_str(v),
                }
            }
        }
    }
    s
}

// ───────────── direcciones web ─────────────

/// Parámetros de una dirección que son lo que se busca.
const CLAVES_DE_BUSQUEDA: &[&str] = &[
    "q", "query", "search", "search_query", "k", "text", "keyword", "keywords", "term", "wd", "buscar", "busqueda",
    "field-keywords", "as_q",
];
/// Tras estos trozos de la ruta va lo que se busca («/maps/search/…», «open.spotify.com/search/…»).
const RUTAS_DE_BUSQUEDA: &[&str] = &["search", "buscar", "busqueda", "results"];

fn es_url(v: &str) -> bool {
    let m = v.trim_start().to_lowercase();
    m.starts_with("http://") || m.starts_with("https://") || m.starts_with("www.")
}

/// Una ruta de archivo o carpeta: pudo salir de la pantalla o de lo hablado antes.
fn es_ruta(v: &str) -> bool {
    !es_url(v) && v.contains(['\\', '/'])
}

/// ¿Trae un año (1900-2099) que la orden no dice? Repetido otro día, abriría algo viejo («…/noticias/2026/12/21»).
fn fecha_ajena(v: &str, orden: &[String]) -> bool {
    decodificar(v)
        .split(|c: char| !c.is_ascii_digit())
        .any(|n| n.len() == 4 && n.parse::<u32>().is_ok_and(|a| (1900..=2099).contains(&a)) && !orden.iter().any(|p| p == n))
}

/// El nombre de un sitio web: «wikipedia» de «https://es.wikipedia.org/…», «google» de «www.google.com.co».
fn sitio(url: &str) -> Option<String> {
    if !es_url(url) {
        return None;
    }
    let url = url.trim();
    let resto = url.split_once("://").map_or(url, |(_, r)| r);
    let host = resto.split(['/', '?', '#']).next()?.rsplit('@').next()?.split(':').next()?.to_lowercase();
    let mut partes: Vec<&str> = host.split('.').filter(|p| !p.is_empty()).collect();
    let dominio = partes.pop()?;
    // «google.com.co», «bbc.co.uk»: el país va detrás de un «com», «co»…
    if dominio.len() == 2 && partes.len() >= 2 && ["com", "co", "org", "net", "gov", "gob", "edu", "ac"].contains(&partes[partes.len() - 1]) {
        partes.pop();
    }
    partes.pop().filter(|p| *p != "www").map(str::to_string)
}

/// ¿Lo adelantado abrió la misma web que el plan abre al empezar?
fn misma_web(apertura: &Apertura, pasos: &[PasoLeido]) -> bool {
    let Apertura::Abrir { objetivo, .. } = apertura else { return false };
    match pasos.first() {
        Some(PasoLeido { accion: "abrir", valor: Some(v), .. }) => sitio(objetivo).is_some_and(|s| sitio(v) == Some(s)),
        _ => false,
    }
}

/// Dónde está lo que se busca en una dirección (en bytes, sin decodificar) y cómo van sus espacios.
fn consultas_de_url(url: &str) -> Vec<(usize, usize, Espacio)> {
    let fin = url.find('#').unwrap_or(url.len());
    let (fin_ruta, consulta) = match url[..fin].find('?') {
        Some(q) => (q, Some(q + 1)),
        None => (fin, None),
    };
    let mut v = Vec::new();
    let inicio = url.find("://").map_or(0, |i| i + 3).min(fin_ruta);
    let mut pos = inicio;
    let mut previo = String::new();
    for (k, seg) in url[inicio..fin_ruta].split('/').enumerate() {
        if k > 0 && !seg.is_empty() && RUTAS_DE_BUSQUEDA.contains(&previo.as_str()) {
            v.push((pos, pos + seg.len(), espacio_de(seg, Espacio::Por20)));
        }
        previo = seg.to_lowercase();
        pos += seg.len() + 1;
    }
    if let Some(q) = consulta {
        let mut pos = q;
        for par in url[q..fin].split('&') {
            if let Some((k, val)) = par.split_once('=') {
                if !val.is_empty() && CLAVES_DE_BUSQUEDA.contains(&k.to_lowercase().as_str()) {
                    let a = pos + k.len() + 1;
                    v.push((a, a + val.len(), espacio_de(val, Espacio::Mas)));
                }
            }
            pos += par.len() + 1;
        }
    }
    v
}

fn espacio_de(crudo: &str, defecto: Espacio) -> Espacio {
    if crudo.contains("%20") {
        Espacio::Por20
    } else if crudo.contains('+') {
        Espacio::Mas
    } else {
        defecto
    }
}

/// Codificación por porcentaje (UTF-8): «perros salchicha» → «perros+salchicha»; «ñ» → «%C3%B1».
fn codificar(texto: &str, espacio: Espacio) -> String {
    let mut s = String::with_capacity(texto.len() * 3);
    for b in texto.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => s.push(b as char),
            b' ' => s.push_str(match espacio {
                Espacio::Mas => "+",
                Espacio::Por20 => "%20",
            }),
            _ => s.push_str(&format!("%{b:02X}")),
        }
    }
    s
}

// ───────────── palabras ─────────────

/// Una palabra de un texto: su forma normalizada y dónde está en el original. En chino, japonés y coreano cada
/// letra es una palabra (no hay espacios fiables entre ellas).
#[derive(Clone, Debug, PartialEq)]
struct Palabra {
    norma: String,
    inicio: usize,
    fin: usize,
}

fn es_letra(c: char) -> bool {
    c.is_alphanumeric()
        || (('\u{0900}'..='\u{097F}').contains(&c) && !matches!(c, '\u{0964}' | '\u{0965}'))
        || matches!(c as u32, 0x064B..=0x065F | 0x0670 | 0x200C | 0x200D)
}

fn palabras(texto: &str) -> Vec<Palabra> {
    fn cerrar(texto: &str, v: &mut Vec<Palabra>, inicio: &mut Option<usize>, fin: usize) {
        if let Some(i) = inicio.take() {
            let norma = normalizar(&texto[i..fin]).replace(' ', "");
            if !norma.is_empty() {
                v.push(Palabra { norma, inicio: i, fin });
            }
        }
    }
    let mut v = Vec::new();
    let mut inicio = None;
    for (i, c) in texto.char_indices() {
        if es_cjk(c) {
            cerrar(texto, &mut v, &mut inicio, i);
            inicio = Some(i);
            cerrar(texto, &mut v, &mut inicio, i + c.len_utf8());
        } else if es_letra(c) {
            inicio.get_or_insert(i);
        } else {
            cerrar(texto, &mut v, &mut inicio, i);
        }
    }
    cerrar(texto, &mut v, &mut inicio, texto.len());
    v
}

/// Las palabras de una orden sin el nombre del asistente ni las cortesías («oye», «por favor»), como las quitan las
/// órdenes locales. Si no se pueden casar con el original, van todas.
fn palabras_de_orden(orden: &str, asistente: &str) -> Vec<Palabra> {
    let todas = palabras(orden);
    let limpias: Vec<String> = palabras(&limpiar(orden, asistente)).into_iter().map(|p| p.norma).collect();
    let mut quedan: Vec<Palabra> = Vec::with_capacity(limpias.len());
    for p in &todas {
        if limpias.get(quedan.len()) == Some(&p.norma) {
            quedan.push(p.clone());
        }
    }
    if !quedan.is_empty() && quedan.len() == limpias.len() { quedan } else { todas }
}

fn normas(ps: &[Palabra]) -> Vec<String> {
    ps.iter().map(|p| p.norma.clone()).collect()
}

/// Dónde empieza `parte` dentro de `todo`, palabra por palabra.
fn apariciones(todo: &[String], parte: &[String]) -> Vec<usize> {
    if parte.is_empty() || parte.len() > todo.len() {
        return Vec::new();
    }
    (0..=todo.len() - parte.len()).filter(|&i| todo[i..i + parte.len()] == *parte).collect()
}

fn es_numero(p: &str) -> bool {
    !p.is_empty() && p.chars().all(char::is_numeric)
}

/// Uniones entre órdenes: un valor nuevo que las trae puede ser más de una orden («gatos y luego abre Word»).
const UNIONES: &[&str] = &[
    "y", "e", "and", "then", "et", "puis", "ensuite", "und", "dann", "luego", "despues", "entonces", "poi", "quindi",
    "depois", "और", "फिर", "ثم", "그리고", "そして", "それから", "然后", "并且", "接着",
];

fn tiene_union(valor: &[String]) -> bool {
    UNIONES.iter().any(|u| !apariciones(valor, &normas(&palabras(u))).is_empty())
}

/// «busca {1} en wikipedia» → piezas. `None` si está mal formado.
#[derive(Clone, Debug, PartialEq)]
enum Pieza {
    Palabra(String),
    Hueco(usize),
}

fn leer_patron(patron: &str) -> Option<Vec<Pieza>> {
    patron
        .split(' ')
        .map(|p| match p.strip_prefix('{').and_then(|r| r.strip_suffix('}')) {
            Some(n) => n.parse::<usize>().ok().filter(|n| *n >= 1).map(|n| Pieza::Hueco(n - 1)),
            None if p.is_empty() => None,
            None => Some(Pieza::Palabra(p.to_string())),
        })
        .collect()
}

/// El patrón para leerlo: en chino, japonés y coreano, sin espacios entre letras.
fn legible(patron: &str) -> String {
    let mut s = String::new();
    let mut previa_cjk = false;
    for p in patron.split(' ') {
        let cjk = p.chars().all(es_cjk);
        if !s.is_empty() && !(cjk && previa_cjk) {
            s.push(' ');
        }
        s.push_str(p);
        previa_cjk = cjk;
    }
    s
}

/// Dónde caen los huecos del patrón en la orden (inicio y fin, en palabras), si encaja de una sola manera.
fn encajar(patron: &[Pieza], orden: &[String], huecos: usize) -> Option<Vec<(usize, usize)>> {
    fn seguir(
        p: &[Pieza],
        o: &[String],
        i: usize,
        j: usize,
        actual: &mut Vec<(usize, usize)>,
        halladas: &mut Vec<Vec<(usize, usize)>>,
    ) {
        if halladas.len() > 1 {
            return;
        }
        match p.get(i) {
            None => {
                if j == o.len() {
                    halladas.push(actual.clone());
                }
            }
            Some(Pieza::Palabra(w)) => {
                if o.get(j) == Some(w) {
                    seguir(p, o, i + 1, j + 1, actual, halladas);
                }
            }
            Some(Pieza::Hueco(n)) => {
                for fin in j + 1..=o.len() {
                    actual[*n] = (j, fin);
                    seguir(p, o, i + 1, fin, actual, halladas);
                }
            }
        }
    }
    let mut actual = vec![(0, 0); huecos];
    let mut halladas = Vec::new();
    seguir(patron, orden, 0, 0, &mut actual, &mut halladas);
    (halladas.len() == 1).then(|| halladas.remove(0))
}

// ───────────── lo que señala la pantalla o lo dicho antes ─────────────

/// Palabras (normalizadas) que señalan lo que hay en pantalla o lo dicho antes: con ellas la orden no se entiende
/// sola. Algunas también son palabras corrientes («está», «es»): solo cuesta no aprender esa orden.
const SENALAN: &[&str] = &[
    // español
    "esto", "eso", "esta", "este", "estas", "estos", "esa", "ese", "esas", "esos", "aquello", "aquel", "aquella",
    "aquellos", "aquellas", "aqui", "aca", "ahi", "alli", "alla", "lo", "anterior", "mismo", "misma",
    // inglés
    "this", "that", "these", "those", "it", "them", "here", "there", "him", "her", "again", "same", "previous",
    // francés
    "ca", "ceci", "cela", "celui", "celle", "ceux", "celles", "ici", "encore", "meme", "precedent", "precedente",
    // italiano
    "questo", "questa", "questi", "queste", "quello", "quella", "quelli", "quelle", "qui", "qua", "stesso", "stessa",
    // alemán
    "dies", "diese", "dieses", "dieser", "diesen", "diesem", "hier", "dort", "ihn", "ihm", "es", "dasselbe", "dieselbe",
    "denselben", "nochmal", "wieder", "vorherige", "vorherigen",
    // portugués
    "isto", "isso", "aquilo", "esse", "essas", "esses", "aquele", "aquela", "ali", "mesma",
    // árabe
    "هذا", "هذه", "ذلك", "تلك", "هنا", "هناك", "ذاك", "نفس",
    // hindi
    "यह", "ये", "वह", "वो", "इसे", "उसे", "इस", "उस", "इसको", "उसको", "यहां", "वहां", "वही", "यही", "दोबारा",
    // coreano (sueltas: «이 창», «그 파일»)
    "이", "그", "저",
];

/// Frases (normalizadas) que también señalan.
const SENALAN_FRASES: &[&str] = &[
    "otra vez", "de nuevo", "de antes", "la otra", "el otro", "lo otro", "the other", "one before", "last one",
    "de nouveau", "a nouveau", "di nuovo", "noch einmal", "das da", "den da", "die da", "de novo", "outra vez", "o mesmo",
    "a mesma", "फिर से", "مرة أخرى", "مرة اخرى",
];

/// En japonés, chino y coreano: dentro del texto.
const SENALAN_PEGADAS: &[&str] = &[
    "これ", "それ", "あれ", "この", "その", "あの", "ここ", "そこ", "あそこ", "さっき", "前の", "同じ", "もう一度", "また", "这",
    "這", "那", "它", "刚才", "同样", "上一个", "再一次", "이거", "그거", "저거", "이것", "그것", "저것", "이걸", "그걸", "저걸",
    "여기", "거기", "저기", "아까", "방금", "다시", "같은",
];

/// Lo que contiene una de esas y no señala nada: «それから» (luego), «那么» (entonces), «저기요» (oiga).
const NO_SENALAN: &[&str] = &["それから", "これから", "那么", "那麼", "저기요"];

/// Verbos a los que se pega un pronombre que remite a algo dicho o visto antes («ábrelo», «cerrarla», «aprilo»).
const VERBOS_CON_PRONOMBRE: &[&str] = &[
    // español (imperativo e infinitivo, sin tildes)
    "abre", "busca", "escribe", "cierra", "guarda", "copia", "pega", "borra", "manda", "envia", "pasa", "sube", "baja",
    "mueve", "cambia", "pon", "haz", "di", "quita", "saca", "lee", "muestra", "reproduce", "imprime", "traduce",
    "comparte", "elimina", "selecciona", "minimiza", "maximiza", "renombra", "abrir", "buscar", "escribir", "cerrar",
    "guardar", "copiar", "pegar", "borrar", "mandar", "enviar", "pasar", "subir", "bajar", "mover", "cambiar", "poner",
    "hacer", "decir", "quitar", "sacar", "leer", "mostrar", "reproducir", "imprimir", "traducir", "compartir", "eliminar",
    // italiano
    "apri", "cerca", "scrivi", "chiudi", "salva", "incolla", "cancella", "metti", "mostra", "invia", "togli", "leggi",
    "stampa", "sposta", "aprir", "cercar", "scriver", "chiuder", "salvar", "metter",
];

/// Pronombres que se pegan al verbo.
const CLITICOS: &[&str] = &[
    "selos", "selas", "melos", "melas", "selo", "sela", "melo", "mela", "telo", "tela", "glielo", "gliela", "los", "las",
    "les", "lo", "la", "le", "li", "gli", "ne",
];

/// «abrelo», «buscala», «abrirlo», «chiudila», «dillo».
fn pronombre_pegado(p: &str) -> bool {
    if ["dillo", "dilla"].contains(&p) {
        return true;
    }
    CLITICOS.iter().any(|c| {
        let Some(raiz) = p.strip_suffix(c) else { return false };
        VERBOS_CON_PRONOMBRE.contains(&raiz)
            || (["lo", "la", "los", "las", "le", "les"].contains(c)
                && raiz.chars().count() >= 4
                && (raiz.ends_with("ar") || raiz.ends_with("er") || raiz.ends_with("ir")))
    })
}

/// «ábrelo», «búscala», «mándaselo», «cópialo»: la tilde y el pronombre al final (no «película» ni «título»).
fn enclitico_con_tilde(crudo: &str) -> bool {
    if !crudo.contains(['á', 'é', 'í', 'ó', 'ú']) {
        return false;
    }
    ["los", "las", "les", "lo", "la", "le"].iter().any(|c| {
        crudo.strip_suffix(c).and_then(|r| r.chars().next_back()).is_some_and(|v| matches!(v, 'a' | 'e' | 'á' | 'é'))
    })
}

/// «abre-o», «fecha-a», «ouvre-le», «envoie-lui».
fn pronombre_con_guion(orden: &str) -> Option<String> {
    const PRONOMBRES: &[&str] = &["o", "a", "os", "as", "lo", "la", "los", "las", "lhe", "lhes", "le", "les", "lui", "leur"];
    let minus = orden.to_lowercase();
    minus.match_indices('-').find_map(|(i, _)| {
        let antes = minus[..i].chars().next_back().is_some_and(char::is_alphabetic);
        let tras: String = minus[i + 1..].chars().take_while(|c| c.is_alphabetic()).collect();
        (antes && PRONOMBRES.contains(&tras.as_str())).then(|| format!("-{tras}"))
    })
}

/// La palabra con la que la orden señala lo que hay en pantalla o lo dicho antes, si la hay.
pub(crate) fn senala(orden: &str, asistente: &str) -> Option<String> {
    let limpio = limpiar(orden, asistente);
    if let Some(p) = limpio.split_whitespace().find(|p| SENALAN.contains(p) || pronombre_pegado(p)) {
        return Some(p.to_string());
    }
    let con_bordes = format!(" {limpio} ");
    if let Some(f) = SENALAN_FRASES.iter().find(|f| con_bordes.contains(&format!(" {f} "))) {
        return Some(f.to_string());
    }
    let mut sin = limpio.clone();
    for n in NO_SENALAN {
        sin = sin.replace(n, " ");
    }
    if let Some(p) = SENALAN_PEGADAS.iter().find(|p| sin.contains(**p)) {
        return Some(p.to_string());
    }
    if let Some(p) = palabras_de_orden(orden, asistente)
        .into_iter()
        .map(|p| orden[p.inicio..p.fin].to_lowercase())
        .find(|crudo| enclitico_con_tilde(crudo))
    {
        return Some(p);
    }
    pronombre_con_guion(orden)
}

// ───────────── lo que se dice al terminar ─────────────

/// Palabras de siempre al terminar («Listo, busqué…», «Done.», «C'est fait.»): no traen nada calculado.
const DICHO_COMUN: &[&str] = &[
    // español
    "listo", "lista", "listos", "listas", "hecho", "hecha", "ya", "esta", "estan", "todo", "ok", "okay", "vale",
    "perfecto", "claro", "aqui", "tienes", "abierto", "abierta", "abri", "busque", "escribi", "puse", "calcule", "guarde",
    "cerre", "envie", "mande", "cambie", "quite", "en", "el", "la", "los", "las", "lo", "de", "del", "al", "y", "con",
    "un", "una", "para", "por", "te", "se", "es", "son", "resultados", "busqueda", "pagina", "abriendo", "buscando",
    "navegador", "pestana", "nueva", "puedes", "ver", "ahora", "ahi", "sobre", "tu", "tus", "su", "sus", "que", "acabo",
    "abrir", "buscar",
    // inglés
    "done", "ready", "all", "set", "here", "it", "is", "there", "you", "go", "opened", "searched", "typed", "wrote",
    "saved", "closed", "sent", "changed", "the", "a", "an", "in", "on", "for", "of", "and", "to", "with", "now", "i", "ve",
    "have", "has", "open", "are", "results", "page", "search", "searching", "opening", "browser", "tab", "new", "your",
    "about", "can", "see", "just", "up", "s", "m",
    // francés
    "c", "est", "fait", "voila", "voici", "pret", "prete", "termine", "terminee", "j", "ai", "ouvert", "cherche", "ecrit",
    "tape", "enregistre", "le", "les", "l", "du", "des", "sur", "dans", "et", "une", "d", "accord", "resultats", "pour",
    "recherche", "navigateur", "onglet", "nouvel", "nouvelle", "ouverte",
    // italiano
    "fatto", "fatta", "ecco", "pronto", "pronta", "ho", "aperto", "cercato", "scritto", "salvato", "il", "gli", "di",
    "della", "su", "e", "tutto", "risultati", "per", "ricerca", "nuova", "scheda", "aperta", "i",
    // alemán
    "fertig", "erledigt", "gemacht", "schon", "hier", "ist", "habe", "hab", "ich", "geoffnet", "gesucht", "geschrieben",
    "gespeichert", "der", "die", "das", "den", "dem", "auf", "nach", "und", "ein", "eine", "alles", "ergebnisse", "fur",
    "seite", "suche", "neuen", "im", "zu", "sind",
    // portugués
    "feito", "feita", "procurei", "escrevi", "salvei", "o", "os", "as", "do", "da", "no", "na", "em", "um", "uma", "tudo",
    "certo", "pesquisei", "busquei", "pesquisa", "aba", "nova", "estao",
    // árabe
    "تم", "حسنا", "جاهز", "جاهزة", "ها", "هو", "هي", "في", "على", "و", "فتحت", "بحثت", "كتبت", "حفظت", "تمام", "نتائج",
    "النتائج", "صفحة", "بحث", "عن", "لك",
    // hindi
    "हो", "गया", "गई", "गए", "ठीक", "है", "हैं", "तैयार", "कर", "दिया", "दी", "लिया", "खोल", "खोला", "खोजा", "लिखा", "सेव",
    "में", "पर", "और", "का", "की", "के", "ने", "मैंने", "हां", "नतीजे", "परिणाम", "पेज", "खोज",
];

/// Lo mismo en japonés, chino y coreano, letra por letra («完了しました», «好了», «완료했어요», «结果»).
const DICHO_COMUN_CJK: &str = "完了しましたできま終わりはいどうぞ開検索入力書保存をにでのがともね好成已经可以打开搜写的在是啦吧行搞定\
완료했어요됐다열었검색입력저장네끝났습니을를이가에서도은는结果結页面ページ결과";

#[cfg(test)]
mod pruebas {
    use super::*;

    fn paso(accion: &str, valor: &str) -> Value {
        json!({"accion": accion, "valor": valor})
    }

    fn plan(pasos: Vec<Value>, al_terminar: &str) -> Value {
        json!({"pasos": pasos, "al_terminar": al_terminar})
    }

    fn calculadora(cuenta: &str, dicho: &str) -> Value {
        plan(
            vec![
                paso("abrir", "calc"),
                paso("esperar_ventana", "Calculadora"),
                json!({"accion": "escribir", "valor": cuenta, "enter": true}),
            ],
            dicho,
        )
    }

    fn wikipedia(consulta: &str) -> Value {
        plan(vec![paso("abrir", &format!("https://es.wikipedia.org/w/index.php?search={consulta}"))], "Listo, busqué gatos.")
    }

    fn aprende(r: &mut Recetario, orden: &str, p: Value) -> Result<String, String> {
        r.aprender(orden, "Nova", &p, None)
    }

    fn valor(i: &Instancia, n: usize) -> &str {
        i.plan["pasos"][n]["valor"].as_str().unwrap()
    }

    #[test]
    fn el_valor_con_otro_nombre_tambien_se_aprende() {
        let v = leer_paso(&json!({"accion": "escribir", "texto": "gatos", "enter": true})).unwrap();
        assert_eq!(v.valor.as_deref(), Some("gatos"));
        assert!(leer_paso(&json!({"accion": "escribir", "contenido": "gatos", "enter": true})).is_err());
        assert!(leer_paso(&json!({"accion": "escribir", "enter": true})).unwrap().valor.is_none());
    }

    #[test]
    fn busca_en_wikipedia_con_otros_valores_tildes_y_cortesias() {
        let mut r = Recetario::default();
        assert_eq!(aprende(&mut r, "busca gatos en wikipedia", wikipedia("gatos")).as_deref(), Ok("busca {1} en wikipedia"));
        let i = r.buscar("busca perros salchicha en wikipedia", "Nova").unwrap();
        assert_eq!(valor(&i, 0), "https://es.wikipedia.org/w/index.php?search=perros+salchicha");
        assert_eq!(i.al_terminar, "Listo, busqué perros salchicha.");
        assert_eq!(i.adelanto, None);
        // El valor sale de la orden nueva tal cual (con tildes y mayúsculas), codificado por porcentaje.
        let i = r.buscar("Nova, busca Canción de Cuna en Wikipedia, por favor", "Nova").unwrap();
        assert_eq!(valor(&i, 0), "https://es.wikipedia.org/w/index.php?search=Canci%C3%B3n+de+Cuna");
        assert_eq!(i.al_terminar, "Listo, busqué Canción de Cuna.");
        // Lo que no encaja con la forma no vale.
        assert!(r.buscar("busca gatos en google", "Nova").is_none());
        assert!(r.buscar("busca en wikipedia", "Nova").is_none());
    }

    #[test]
    fn respeta_como_iban_los_espacios_en_la_direccion() {
        let mut r = Recetario::default();
        let p = plan(vec![paso("abrir", "https://open.spotify.com/search/gatos%20negros")], "Listo.");
        assert_eq!(aprende(&mut r, "busca gatos negros en spotify", p).as_deref(), Ok("busca {1} en spotify"));
        let i = r.buscar("busca perros salchicha en spotify", "Nova").unwrap();
        assert_eq!(valor(&i, 0), "https://open.spotify.com/search/perros%20salchicha");
    }

    #[test]
    fn calcula_con_dos_huecos_y_la_calculadora_no_es_un_hueco() {
        let mut r = Recetario::default();
        assert_eq!(aprende(&mut r, "calcula 25 por 4", calculadora("25*4", "Listo.")).as_deref(), Ok("calcula {1} por {2}"));
        let i = r.buscar("calcula 130 por 7", "Nova").unwrap();
        assert_eq!(valor(&i, 0), "calc");
        assert_eq!(valor(&i, 1), "Calculadora");
        assert_eq!(valor(&i, 2), "130*7");
        assert_eq!(i.plan["pasos"][2]["enter"], true);
        assert_eq!(i.al_terminar, "Listo.");
        // Un número va donde había un número.
        assert!(r.buscar("calcula la raíz de 9 por 3", "Nova").is_none());

        let mut r = Recetario::default();
        let p = plan(vec![paso("abrir", "calc"), paso("esperar_ventana", "Calculadora"), paso("escribir", "7")], "Listo.");
        assert_eq!(aprende(&mut r, "pon 7 en la calculadora", p).as_deref(), Ok("pon {1} en la calculadora"));
        assert!(r.buscar("pon 7 en paint", "Nova").is_none(), "el programa no es un hueco");
    }

    #[test]
    fn en_otros_idiomas() {
        // Inglés.
        let mut r = Recetario::default();
        let p = plan(vec![paso("abrir", "https://www.youtube.com/results?search_query=cats")], "Done.");
        assert_eq!(aprende(&mut r, "search for cats on youtube", p).as_deref(), Ok("search for {1} on youtube"));
        let i = r.buscar("Search for funny dogs on YouTube please", "Nova").unwrap();
        assert_eq!(valor(&i, 0), "https://www.youtube.com/results?search_query=funny+dogs");
        let p = plan(vec![paso("abrir", "winword"), paso("esperar_ventana", "Word"), paso("escribir", "hello world")], "Done, I typed hello world.");
        assert_eq!(aprende(&mut r, "write hello world in word", p).as_deref(), Ok("write {1} in word"));
        let i = r.buscar("write Good Morning in Word", "Nova").unwrap();
        assert_eq!(valor(&i, 2), "Good Morning");
        assert_eq!(i.al_terminar, "Done, I typed Good Morning.");

        // Francés y alemán (ß y tildes codificadas).
        let p = plan(vec![paso("abrir", "https://fr.wikipedia.org/w/index.php?search=chats")], "C'est fait.");
        assert_eq!(aprende(&mut r, "cherche chats sur wikipedia", p).as_deref(), Ok("cherche {1} sur wikipedia"));
        let i = r.buscar("cherche chiens de garde sur wikipedia", "Nova").unwrap();
        assert_eq!(valor(&i, 0), "https://fr.wikipedia.org/w/index.php?search=chiens+de+garde");
        let p = plan(vec![paso("abrir", "https://de.wikipedia.org/w/index.php?search=katzen")], "Fertig.");
        assert_eq!(aprende(&mut r, "suche katzen auf wikipedia", p).as_deref(), Ok("suche {1} auf wikipedia"));
        let i = r.buscar("suche große Hunde auf Wikipedia", "Nova").unwrap();
        assert_eq!(valor(&i, 0), "https://de.wikipedia.org/w/index.php?search=gro%C3%9Fe+Hunde");

        // Japonés, chino e hindi, con el programa abierto por el adelanto.
        let word = AccionLocal::Abrir { objetivo: "winword".into(), nombre: "Word".into() };
        let p = plan(vec![paso("esperar_ventana", "Word"), paso("escribir", "こんにちは")], "完了しました。");
        assert_eq!(r.aprender("ワードを開いて、こんにちはと書いて", "Nova", &p, Some(&word)).as_deref(), Ok("ワードを開いて {1} と書いて"));
        let i = r.buscar("ワードを開いて、さようならと書いて", "Nova").unwrap();
        assert_eq!(valor(&i, 1), "さようなら");
        assert_eq!(i.adelanto, Some(word.clone()));
        let p = plan(vec![paso("esperar_ventana", "Word"), paso("escribir", "你好")], "好了。");
        assert!(r.aprender("打开Word然后写你好", "Nova", &p, Some(&word)).is_ok());
        assert_eq!(valor(&r.buscar("打开Word然后写再见", "Nova").unwrap(), 1), "再见");
        let p = plan(vec![paso("esperar_ventana", "Word"), paso("escribir", "नमस्ते")], "हो गया।");
        assert_eq!(r.aprender("वर्ड खोलो और नमस्ते लिखो", "Nova", &p, Some(&word)).as_deref(), Ok("वर्ड खोलो और {1} लिखो"));
        let i = r.buscar("वर्ड खोलो और धन्यवाद लिखो", "Nova").unwrap();
        assert_eq!(valor(&i, 1), "धन्यवाद");
        assert_eq!(i.al_terminar, "हो गया।");
    }

    #[test]
    fn no_aprende_ordenes_que_senalan_la_pantalla_o_lo_de_antes() {
        let mut r = Recetario::default();
        let p = || plan(vec![paso("abrir", "winword"), paso("escribir", "hola")], "Listo.");
        for orden in [
            "busca eso en wikipedia",
            "ábrelo y escribe hola",
            "abrelo y escribe hola",
            "pon la de antes y escribe hola",
            "escribe hola aquí",
            "open this and type hola",
            "open it and write hola",
            "ouvre-le et écris hola",
            "ferme ça et écris hola",
            "aprilo e scrivi hola",
            "öffne es und schreibe hola",
            "abra-o e escreva hola",
            "これを開いて、holaと書いて",
            "打开这个然后写hola",
            "이거 열고 hola 써 줘",
            "इसे खोलो और hola लिखो",
            "افتح هذا واكتب hola",
            "cerrarlo y escribir hola",
        ] {
            let e = aprende(&mut r, orden, p()).unwrap_err();
            assert!(e.starts_with("la orden señala"), "{orden}: {e}");
        }
        assert!(r.is_empty());
        // Palabras parecidas que no señalan nada.
        assert!(senala("pon una película en netflix", "Nova").is_none());
        assert!(senala("abre el título del artículo", "Nova").is_none());
        assert!(senala("ouvre le bloc-notes", "Nova").is_none());
        assert!(senala("メモ帳を開いて、それから書いて", "Nova").is_none());
        // Ni se usan para encajar una receta.
        aprende(&mut r, "busca gatos en wikipedia", wikipedia("gatos")).unwrap();
        assert!(r.buscar("busca eso en wikipedia", "Nova").is_none());
    }

    #[test]
    fn no_aprende_planes_que_dependen_de_la_pantalla_o_de_la_ia() {
        let mut r = Recetario::default();
        let no = |r: &mut Recetario, orden: &str, p: Value, motivo: &str| {
            let e = aprende(r, orden, p).unwrap_err();
            assert!(e.contains(motivo), "{orden}: {e}");
        };
        let clic = plan(vec![paso("abrir", "mspaint"), json!({"accion": "clic", "x": 10, "y": 20})], "Listo.");
        no(&mut r, "abre paint y haz un punto", clic, "coordenadas");
        // Arrastrar tampoco: una figura de Paint depende de dónde está el lienzo.
        let elipse = json!({"accion": "arrastrar", "puntos": [[100, 200], [300, 350]], "teclas": "shift"});
        let p = plan(vec![paso("abrir", "mspaint"), paso("pulsar", "Elipse"), elipse], "Listo.");
        no(&mut r, "abre paint y dibuja un círculo", p, "arrastra el ratón por coordenadas");
        let p = plan(vec![paso("abrir", "mspaint"), json!({"accion": "drag", "puntos": [[1, 2], [3, 4]]})], "Listo.");
        no(&mut r, "abre paint y dibuja una línea", p, "coordenadas");
        // Unos puntos sueltos en otra acción también son coordenadas.
        let p = plan(vec![paso("abrir", "mspaint"), json!({"accion": "pulsar", "valor": "Pincel", "puntos": [[1, 2], [3, 4]]})], "Listo.");
        no(&mut r, "abre paint y elige el pincel", p, "coordenadas");
        let mut ver = calculadora("2*3", "Listo.");
        ver["ver_al_final"] = json!(true);
        no(&mut r, "calcula 2 por 3", ver, "mira la pantalla");
        no(&mut r, "calcula 2 por 3", json!({"pasos": [paso("abrir", "calc")]}), "qué decir");
        no(&mut r, "calcula 2 por 3", calculadora("2*3", "[ruido]"), "qué decir");
        // Escribe en lo que hubiera delante.
        no(&mut r, "escribe hola", plan(vec![paso("escribir", "hola")], "Listo."), "no empieza");
        let p = plan(vec![paso("enfocar", "Sin título: Paint"), paso("escribir", "hola")], "Listo.");
        no(&mut r, "escribe hola", p, "no empieza");
        // Lo que se escribe o se busca salió de la IA (o de lo hablado antes).
        let p = plan(vec![paso("abrir", "winword"), paso("escribir", "El mar azul canta")], "Listo.");
        no(&mut r, "abre word y escribe un poema", p, "que la persona no dijo");
        let p = plan(vec![paso("abrir", "https://www.google.com/search?q=Leonardo+DiCaprio")], "Listo.");
        no(&mut r, "busca al actor de titanic en google", p, "que la persona no dijo");
        let p = plan(vec![paso("abrir", "C:\\Users\\Ana\\informe.docx")], "Listo.");
        no(&mut r, "abre mi informe", p, "ruta");
        assert!(r.is_empty());
        // Una ventana que la orden nombra sí vale para empezar.
        let p = plan(vec![paso("enfocar", "Calculadora"), paso("escribir", "hola")], "Listo.");
        assert_eq!(aprende(&mut r, "escribe hola en la calculadora", p).as_deref(), Ok("escribe {1} en la calculadora"));
    }

    #[test]
    fn ante_la_duda_solo_vale_la_misma_orden() {
        let mut r = Recetario::default();
        // El valor sale dos veces en la orden.
        assert_eq!(aprende(&mut r, "calcula 4 por 4", calculadora("4*4", "Listo.")).as_deref(), Ok("calcula 4 por 4"));
        assert!(r.buscar("calcula 5 por 5", "Nova").is_none());
        assert_eq!(valor(&r.buscar("Calcula 4 por 4.", "Nova").unwrap(), 2), "4*4");
        // Lo que dice al terminar trae el resultado o una traducción.
        assert_eq!(aprende(&mut r, "calcula 25 por 4", calculadora("25*4", "Son 100.")).as_deref(), Ok("calcula 25 por 4"));
        assert!(r.buscar("calcula 30 por 4", "Nova").is_none());
        let p = plan(vec![paso("abrir", "https://translate.google.com/?sl=es&tl=en&text=perro")], "Dog.");
        assert_eq!(aprende(&mut r, "traduce perro al inglés", p).as_deref(), Ok("traduce perro al ingles"));
        assert!(r.buscar("traduce gato al inglés", "Nova").is_none());
        // Huecos pegados.
        let p = plan(vec![paso("abrir", "https://www.google.com/search?q=perros+gatos")], "Listo.");
        assert_eq!(aprende(&mut r, "busca gatos perros en google", p).as_deref(), Ok("busca gatos perros en google"));
        // El valor también es el nombre de un control.
        let p = plan(
            vec![paso("abrir", "winword"), paso("escribir", "calculadora"), paso("pulsar", "Calculadora")],
            "Listo.",
        );
        assert_eq!(aprende(&mut r, "pon calculadora en word", p).as_deref(), Ok("pon calculadora en word"));
        assert!(r.buscar("pon hola en word", "Nova").is_none());
    }

    #[test]
    fn un_hueco_no_se_traga_otra_orden() {
        let mut r = Recetario::default();
        aprende(&mut r, "busca gatos en wikipedia", wikipedia("gatos")).unwrap();
        assert!(r.buscar("busca perros y luego abre word en wikipedia", "Nova").is_none(), "trae una unión");
        assert!(r.buscar("busca busca gatos en wikipedia", "Nova").is_none(), "trae palabras fijas");
        // Un artículo o una preposición que también está en lo fijo sí puede ir.
        let i = r.buscar("busca casas en venta en wikipedia", "Nova").unwrap();
        assert_eq!(valor(&i, 0), "https://es.wikipedia.org/w/index.php?search=casas+en+venta");
        assert!(r.buscar("busca uno dos tres cuatro cinco seis siete en wikipedia", "Nova").is_none(), "demasiado largo");
        // Si el valor original ya traía «y», el nuevo también puede.
        let p = plan(vec![paso("abrir", "https://es.wikipedia.org/w/index.php?search=perros+y+gatos")], "Listo.");
        aprende(&mut r, "busca perros y gatos en wikipedia", p).unwrap();
        let i = r.buscar("busca blanco y negro en wikipedia", "Nova").unwrap();
        assert_eq!(valor(&i, 0), "https://es.wikipedia.org/w/index.php?search=blanco+y+negro");
    }

    #[test]
    fn la_mas_concreta_gana_y_la_misma_forma_se_pone_al_dia() {
        let mut r = Recetario::default();
        aprende(&mut r, "calcula 25 por 4", calculadora("25*4", "Listo.")).unwrap();
        aprende(&mut r, "calcula 4 por 4", calculadora("4×4", "Listo.")).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(valor(&r.buscar("calcula 4 por 4", "Nova").unwrap(), 2), "4×4", "la exacta gana");
        assert_eq!(valor(&r.buscar("calcula 9 por 4", "Nova").unwrap(), 2), "9*4");
        // Otra vez la misma forma: vale el plan nuevo, con el mismo id.
        let id = r.buscar("calcula 9 por 4", "Nova").unwrap().id;
        aprende(&mut r, "calcula 3 por 8", calculadora("3 * 8", "Listo.")).unwrap();
        assert_eq!(r.len(), 2);
        let i = r.buscar("calcula 9 por 4", "Nova").unwrap();
        assert_eq!((i.id, valor(&i, 2)), (id, "9 * 4"));
    }

    #[test]
    fn se_usa_se_olvida_y_se_guarda() {
        let mut r = Recetario::default();
        aprende(&mut r, "busca gatos en wikipedia", wikipedia("gatos")).unwrap();
        let id = r.buscar("busca perros en wikipedia", "Nova").unwrap().id;
        r.usada(id);
        let json = r.a_json();
        let leido = Recetario::de_json(&json).unwrap();
        assert_eq!(leido.len(), 1);
        assert_eq!(leido.buscar("busca perros en wikipedia", "Nova"), r.buscar("busca perros en wikipedia", "Nova"));
        assert!(r.fallo(id));
        assert!(!r.fallo(id));
        assert!(r.buscar("busca perros en wikipedia", "Nova").is_none());
        let mut leido = leido;
        leido.olvidar_todo();
        assert!(leido.is_empty());
        assert!(Recetario::de_json("no es json").is_err());
        assert!(Recetario::de_json(r#"{"version": 99, "recetas": []}"#).is_err());
        // Una receta mal formada se descarta al leer.
        let roto = json.replace("busca {1} en wikipedia", "busca {7} en wikipedia");
        assert!(Recetario::de_json(&roto).unwrap().is_empty());
    }

    #[test]
    fn con_el_tope_se_va_la_menos_usada_y_mas_vieja() {
        let mut r = Recetario::default();
        for i in 0..TOPE {
            let p = calculadora(&format!("{i}+{i}"), "Listo.");
            aprende(&mut r, &format!("suma {i} mas {i} en la calculadora"), p).unwrap();
        }
        assert_eq!(r.len(), TOPE);
        let primera = r.buscar("suma 0 mas 0 en la calculadora", "Nova").unwrap().id;
        r.usada(primera);
        aprende(&mut r, "calcula 25 por 4", calculadora("25*4", "Listo.")).unwrap();
        assert_eq!(r.len(), TOPE);
        assert!(r.buscar("suma 0 mas 0 en la calculadora", "Nova").is_some(), "la usada se queda");
        assert!(r.buscar("suma 1 mas 1 en la calculadora", "Nova").is_none(), "se fue la más vieja sin usar");
        assert!(r.buscar("calcula 7 por 7", "Nova").is_some(), "la nueva entra");
    }

    #[test]
    fn el_adelanto_solo_si_es_abrir() {
        let mut r = Recetario::default();
        let p = plan(vec![paso("esperar_ventana", "Word"), paso("escribir", "hola")], "Listo.");
        let cerrar = AccionLocal::Cerrar { nombre: "Spotify".into() };
        assert!(r.aprender("cierra spotify y escribe hola en word", "Nova", &p, Some(&cerrar)).is_err());
        let programa = AccionLocal::AbrirPrograma { nombre: "clipchamp".into() };
        let p = plan(vec![paso("esperar_ventana", "Clipchamp"), paso("pulsar", "Crear un video nuevo")], "Listo.");
        assert_eq!(r.aprender("abre clipchamp y crea un video nuevo", "Nova", &p, Some(&programa)).as_deref(), Ok("abre clipchamp y crea un video nuevo"));
        assert_eq!(r.buscar("abre clipchamp y crea un video nuevo", "Nova").unwrap().adelanto, Some(programa));
    }

    // ───────────── un solo «abrir» ─────────────

    const GGM: &str = "https://es.wikipedia.org/w/index.php?search=Gabriel+García+Márquez";

    fn abre(r: &mut Recetario, orden: &str, objetivo: &str, dicho: &str) -> Result<String, String> {
        r.aprender_apertura(orden, "Nova", objetivo, None, dicho, None)
    }

    #[test]
    fn un_abrir_solo_se_aprende_con_su_respuesta_de_al_terminar() {
        let mut r = Recetario::default();
        let dicho = "Listo, busqué Gabriel García Márquez en Wikipedia.";
        let orden = "En el navegador, abre Wikipedia y busca Gabriel García Márquez";
        assert_eq!(abre(&mut r, orden, GGM, dicho).as_deref(), Ok("en el navegador abre wikipedia y busca {1}"));
        // Sin tildes ni mayúsculas en la orden nueva: se pone tal cual se dijo, codificado.
        let i = r.buscar("en el navegador abre wikipedia y busca simón bolivar", "Nova").unwrap();
        assert_eq!(valor(&i, 0), "https://es.wikipedia.org/w/index.php?search=sim%C3%B3n+bolivar");
        assert_eq!(i.plan["pasos"][1], json!({"accion": "esperar", "segundos": 2.0}));
        assert_eq!(i.al_terminar, "Listo, busqué simón bolivar en Wikipedia.");
        assert_eq!(i.adelanto, None);
        // Un artículo de lo fijo también puede ir en el valor.
        let i = r.buscar("en el navegador abre wikipedia y busca el señor de los anillos", "Nova").unwrap();
        assert_eq!(valor(&i, 0), "https://es.wikipedia.org/w/index.php?search=el+se%C3%B1or+de+los+anillos");
        // Lo mal oído no se parece lo bastante: ni encaja ni se aprende.
        assert!(r.buscar("en el navegador abre wikui pedia y busca simón bolivar", "Nova").is_none());
        let e = abre(&mut r, "en el navegador abreuiquipedia y busca gauriel garcía marques", GGM, dicho).unwrap_err();
        assert!(e.contains("que la persona no dijo"), "{e}");
        assert_eq!(r.len(), 1);
    }

    #[test]
    fn el_hueco_casa_sin_tildes_ni_mayusculas() {
        // La orden sin tildes; la IA las puso en la dirección (y en su respuesta).
        let mut r = Recetario::default();
        let url = "https://www.youtube.com/results?search_query=Simón+Bolívar";
        let dicho = "Aquí tienes los resultados de Simón Bolívar en YouTube.";
        assert_eq!(abre(&mut r, "abre youtube y busca simon bolivar", url, dicho).as_deref(), Ok("abre youtube y busca {1}"));
        let i = r.buscar("Abre YouTube y busca Gabriel García Márquez", "Nova").unwrap();
        assert_eq!(valor(&i, 0), "https://www.youtube.com/results?search_query=Gabriel+Garc%C3%ADa+M%C3%A1rquez");
        assert_eq!(i.al_terminar, "Aquí tienes los resultados de Gabriel García Márquez en YouTube.");
        // Con %20 en la dirección, igual.
        let url = "https://open.spotify.com/search/Simón%20Bolívar";
        assert_eq!(abre(&mut r, "busca simon bolivar en spotify", url, "Listo.").as_deref(), Ok("busca {1} en spotify"));
        let i = r.buscar("busca Café Tacvba en Spotify", "Nova").unwrap();
        assert_eq!(valor(&i, 0), "https://open.spotify.com/search/Caf%C3%A9%20Tacvba");
    }

    #[test]
    fn un_abrir_solo_en_otros_idiomas() {
        let mut r = Recetario::default();
        let url = "https://www.youtube.com/results?search_query=funny+cats";
        let dicho = "Here are the YouTube results for funny cats.";
        assert_eq!(abre(&mut r, "open youtube and search for funny cats", url, dicho).as_deref(), Ok("open youtube and search for {1}"));
        let i = r.buscar("open YouTube and search for jazz piano", "Nova").unwrap();
        assert_eq!(valor(&i, 0), "https://www.youtube.com/results?search_query=jazz+piano");
        assert_eq!(i.al_terminar, "Here are the YouTube results for jazz piano.");
        let url = "https://www.youtube.com/results?search_query=chats+noirs";
        let dicho = "Voilà les résultats pour chats noirs sur YouTube.";
        assert_eq!(abre(&mut r, "ouvre youtube et cherche chats noirs", url, dicho).as_deref(), Ok("ouvre youtube et cherche {1}"));
        assert_eq!(r.buscar("ouvre YouTube et cherche Édith Piaf", "Nova").unwrap().al_terminar, "Voilà les résultats pour Édith Piaf sur YouTube.");
        let url = "https://pt.wikipedia.org/w/index.php?search=gatos";
        assert_eq!(abre(&mut r, "pesquise gatos na wikipedia", url, "Pronto, pesquisei gatos na Wikipedia.").as_deref(), Ok("pesquise {1} na wikipedia"));
        assert!(r.buscar("pesquise cachorros na wikipedia", "Nova").is_some());
        // Japonés: cada letra cuenta.
        let url = "https://www.youtube.com/results?search_query=猫";
        assert!(abre(&mut r, "ユーチューブで猫を検索して", url, "検索しました。").is_ok());
        let i = r.buscar("ユーチューブで犬を検索して", "Nova").unwrap();
        assert_eq!(valor(&i, 0), "https://www.youtube.com/results?search_query=%E7%8A%AC");
    }

    #[test]
    fn un_abrir_solo_no_se_aprende_si_la_respuesta_trae_datos() {
        let mut r = Recetario::default();
        let orden = "En el navegador, abre Wikipedia y busca Gabriel García Márquez";
        for dicho in [
            "Listo, abrí la página del autor de Cien años de soledad.",
            "Listo, hay 25 resultados.",
            "Listo. Gabriel García Márquez nació en Aracataca.",
            "",
            "[ruido]",
        ] {
            assert!(abre(&mut r, orden, GGM, dicho).is_err(), "{dicho}");
        }
        // Lo que abrió trae un año que la orden no dice: otro día sería viejo.
        let e = abre(&mut r, "abre las noticias de hoy", "https://www.eltiempo.com/archivo/2026/12/21", "Listo.").unwrap_err();
        assert!(e.contains("año"), "{e}");
        // Ni rutas ni lo que la orden señala.
        assert!(abre(&mut r, "abre mi informe", "C:\\Users\\Ana\\informe.docx", "Listo.").is_err());
        assert!(abre(&mut r, "búscalo en wikipedia", GGM, "Listo.").is_err());
        assert!(r.is_empty());
        // Sin huecos claros (la respuesta solo trae parte del valor): solo vale la misma orden.
        assert_eq!(abre(&mut r, orden, GGM, "Listo, busqué García Márquez.").as_deref(), Ok("en el navegador abre wikipedia y busca gabriel garcia marquez"));
        assert!(r.buscar("en el navegador abre wikipedia y busca simón bolívar", "Nova").is_none());
        assert_eq!(r.buscar(orden, "Nova").unwrap().al_terminar, "Listo, busqué García Márquez.");
        // Un programa sin dirección: la misma orden, con su espera.
        let mut r = Recetario::default();
        r.aprender_apertura("abre el programa de fotos", "Nova", "Fotos", Some(3.0), "Listo, abrí Fotos.", None).unwrap();
        let i = r.buscar("abre el programa de fotos", "Nova").unwrap();
        assert_eq!(i.plan, json!({"pasos": [{"accion": "abrir", "valor": "Fotos"}, {"accion": "esperar", "segundos": 3.0}]}));
    }

    #[test]
    fn el_adelanto_de_la_misma_web_sobra() {
        let mut r = Recetario::default();
        let wikipedia = AccionLocal::Abrir { objetivo: "https://www.wikipedia.org".into(), nombre: "Wikipedia".into() };
        let dicho = "Listo, busqué Gabriel García Márquez en Wikipedia.";
        let orden = "abre Wikipedia y busca Gabriel García Márquez";
        let p = r.aprender_apertura(orden, "Nova", GGM, None, dicho, Some(&wikipedia));
        assert_eq!(p.as_deref(), Ok("abre wikipedia y busca {1}"));
        let i = r.buscar("abre wikipedia y busca simón bolivar", "Nova").unwrap();
        assert_eq!(i.adelanto, None, "la búsqueda se abre de una vez, sin la portada");
        assert_eq!(valor(&i, 0), "https://es.wikipedia.org/w/index.php?search=sim%C3%B3n+bolivar");
        // Otra web (o un programa) sí se queda.
        let youtube = AccionLocal::Abrir { objetivo: "https://www.youtube.com".into(), nombre: "YouTube".into() };
        r.aprender_apertura("abre youtube y busca gatos en wikipedia", "Nova", &GGM.replace("Gabriel+García+Márquez", "gatos"), None, "Listo.", Some(&youtube)).unwrap();
        assert_eq!(r.buscar("abre youtube y busca perros en wikipedia", "Nova").unwrap().adelanto, Some(youtube));
        assert_eq!(sitio("https://www.google.com.co/search?q=x").as_deref(), Some("google"));
        assert_eq!(sitio("https://es.m.wikipedia.org/wiki/X").as_deref(), Some("wikipedia"));
        assert_eq!(sitio("calc"), None);
    }
}
