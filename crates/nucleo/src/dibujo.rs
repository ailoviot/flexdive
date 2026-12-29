//! Dibujar sin pensar en píxeles de la pantalla: una escena es una lista de figuras en un lienzo ideal.
//!
//! La IA que dibuja no mira ni hace clics: dicta la escena, una figura por línea (`Dictado` las entrega según llegan, y
//! se pintan mientras sigue dictando). Lo más simple («un rectángulo en la mitad», «rellénalo de verde») se resuelve
//! aquí mismo, sin IA (`suelta`, `retoque`).
//!
//! Medido el 26-12 con DeepSeek gratis: un paisaje entero dictado en 4,2 s; con capturas y clics, más de un minuto.

use crate::locales::normalizar;

/// El lienzo ideal: las manos lo ajustan al de Paint sin deformarlo.
pub const ANCHO: f32 = 1000.0;
pub const ALTO: f32 = 450.0;
/// Topes: un dictado descontrolado no puede llenar la memoria.
const MAX_FIGURAS: usize = 300;
const MAX_PUNTOS: usize = 400;

pub type Color = [u8; 3];
pub type Punto = (f32, f32);

#[derive(Clone, Debug, PartialEq)]
pub enum Forma {
    /// x, y, ancho, alto.
    Rect(f32, f32, f32, f32),
    /// La caja que la contiene: x, y, ancho, alto.
    Elipse(f32, f32, f32, f32),
    Poligono(Vec<Punto>),
    /// Grosor y puntos.
    Linea(f32, Vec<Punto>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Figura {
    pub color: Color,
    pub forma: Forma,
    /// Solo el contorno, con este grosor. `None`: maciza.
    pub borde: Option<f32>,
}

/// Una caja: izquierda, arriba, derecha, abajo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caja(pub f32, pub f32, pub f32, pub f32);

impl Caja {
    fn unir(self, o: Caja) -> Caja {
        Caja(self.0.min(o.0), self.1.min(o.1), self.2.max(o.2), self.3.max(o.3))
    }
}

impl Figura {
    pub fn caja(&self) -> Caja {
        let (puntos, extra) = match &self.forma {
            Forma::Rect(x, y, w, h) | Forma::Elipse(x, y, w, h) => (vec![(*x, *y), (x + w, y + h)], 0.0),
            Forma::Poligono(p) => (p.clone(), 0.0),
            Forma::Linea(g, p) => (p.clone(), g / 2.0),
        };
        let m = extra + self.borde.unwrap_or(0.0) / 2.0 + 2.0;
        puntos.iter().fold(Caja(f32::MAX, f32::MAX, f32::MIN, f32::MIN), |c, &(x, y)| c.unir(Caja(x - m, y - m, x + m, y + m)))
    }
}

/// La figura como se dicta: para enseñarle a la IA lo que ya hay dibujado.
impl std::fmt::Display for Figura {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let c = format!("#{:02x}{:02x}{:02x}", self.color[0], self.color[1], self.color[2]);
        let puntos = |p: &[Punto]| p.iter().map(|(x, y)| format!("{x:.0},{y:.0}")).collect::<Vec<_>>().join(" ");
        match &self.forma {
            Forma::Rect(x, y, w, h) => write!(f, "rect {c} {x:.0} {y:.0} {w:.0} {h:.0}")?,
            Forma::Elipse(x, y, w, h) => write!(f, "elipse {c} {x:.0} {y:.0} {w:.0} {h:.0}")?,
            Forma::Poligono(p) => write!(f, "poli {c} {}", puntos(p))?,
            Forma::Linea(g, p) => write!(f, "linea {c} {g:.0} {}", puntos(p))?,
        }
        self.borde.map_or(Ok(()), |b| write!(f, " borde {b:.0}"))
    }
}

pub fn caja_de(figuras: &[Figura]) -> Option<Caja> {
    figuras.iter().map(Figura::caja).reduce(Caja::unir)
}

/// Lo que hay que hacer en el lienzo, en orden.
#[derive(Clone, Debug, PartialEq)]
pub enum Trazo {
    /// Dejar en blanco esa zona.
    Limpiar(Caja),
    Pintar(Figura),
}

/// Volver a pintar una escena que cambió por dentro (se quitó o se cambió algo de debajo).
pub fn rehacer(antes: &[Figura], ahora: &[Figura]) -> Vec<Trazo> {
    let limpiar = caja_de(antes).map(Trazo::Limpiar);
    limpiar.into_iter().chain(ahora.iter().cloned().map(Trazo::Pintar)).collect()
}

// ───────────── lo que dicta la IA ─────────────

enum Renglon {
    Figura(Figura),
    Quitar(usize),
    Cambiar(usize, Figura),
    Limpiar,
    /// La orden no es sobre el dibujo: la atiende el cerebro de siempre.
    Otra,
}

fn color(palabra: &str) -> Option<Color> {
    if let Some(h) = palabra.strip_prefix('#') {
        let n = u32::from_str_radix(h, 16).ok()?;
        return match h.len() {
            6 => Some([(n >> 16) as u8, (n >> 8) as u8, n as u8]),
            3 => Some([(n >> 8 & 15) as u8 * 17, (n >> 4 & 15) as u8 * 17, (n & 15) as u8 * 17]),
            _ => None,
        };
    }
    COLORES.iter().find(|(_, n)| n.contains(&palabra)).map(|(c, _)| *c)
}

fn leer_figura(texto: &str) -> Option<Figura> {
    let (tipo, resto) = texto.trim().split_once(char::is_whitespace)?;
    let (c, resto) = resto.trim().split_once(char::is_whitespace)?;
    let color = color(&c.to_lowercase())?;
    let (resto, borde) = match resto.split_once("borde") {
        Some((r, b)) => (r, Some(b.trim().parse::<f32>().ok().filter(|b| b.is_finite())?.clamp(1.0, 60.0))),
        None => (resto, None),
    };
    let n: Vec<f32> = resto
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<f32>().ok().filter(|v| v.is_finite()).map(|v| v.clamp(-3000.0, 4000.0)))
        .collect::<Option<_>>()?;
    if n.len() > MAX_PUNTOS * 2 {
        return None;
    }
    let puntos = |n: &[f32]| (n.len() % 2 == 0).then(|| n.chunks(2).map(|p| (p[0], p[1])).collect::<Vec<_>>());
    let forma = match (tipo.to_lowercase().as_str(), n.as_slice()) {
        ("rect", &[x, y, w, h]) if w > 0.0 && h > 0.0 => Forma::Rect(x, y, w, h),
        ("elipse", &[x, y, w, h]) if w > 0.0 && h > 0.0 => Forma::Elipse(x, y, w, h),
        ("poli", n) => Forma::Poligono(puntos(n).filter(|p| p.len() >= 3)?),
        ("linea" | "línea", [g, n @ ..]) => Forma::Linea(g.clamp(1.0, 200.0), puntos(n).filter(|p| p.len() >= 2)?),
        _ => return None,
    };
    Some(Figura { color, forma, borde })
}

fn leer_renglon(texto: &str) -> Option<Renglon> {
    let t = texto.trim().trim_start_matches(['-', '*', '•', '`']).trim_end_matches('`').trim();
    let numero = |s: &str| s.trim_end_matches([':', '.']).parse::<usize>().ok().and_then(|n| n.checked_sub(1));
    let (primera, resto) = t.split_once(char::is_whitespace).unwrap_or((t, ""));
    match primera.to_lowercase().as_str() {
        "otra" if resto.is_empty() => Some(Renglon::Otra),
        "limpia" => Some(Renglon::Limpiar),
        "quita" => numero(resto.trim()).map(Renglon::Quitar),
        "cambia" => {
            let (n, figura) = resto.trim().split_once(char::is_whitespace)?;
            Some(Renglon::Cambiar(numero(n)?, leer_figura(figura)?))
        }
        _ => leer_figura(t).map(Renglon::Figura),
    }
}

/// Una escena que la IA está dictando, a partir de lo que ya había dibujado.
#[derive(Default)]
pub struct Dictado {
    antes: Vec<Figura>,
    /// Lo que había, con lo quitado en `None`.
    base: Vec<Option<Figura>>,
    nuevas: Vec<Figura>,
    /// Se quitó o cambió algo de lo que había: se repinta todo al final, no por partes.
    editado: bool,
    resto: String,
    otra: bool,
}

impl Dictado {
    pub fn sobre(escena: &[Figura]) -> Self {
        Dictado { antes: escena.to_vec(), base: escena.iter().cloned().map(Some).collect(), ..Default::default() }
    }

    /// Llegó más texto: lo que ya se puede pintar (solo renglones completos).
    pub fn llega(&mut self, trozo: &str) -> Vec<Trazo> {
        self.resto.push_str(trozo);
        let mut trazos = Vec::new();
        while let Some(i) = self.resto.find('\n') {
            let renglon: String = self.resto.drain(..=i).collect();
            self.renglon(&renglon, &mut trazos);
        }
        trazos
    }

    /// Se acabó el dictado: lo que falta por pintar y la escena completa. `None`: no dictó nada que dibujar.
    pub fn termina(mut self) -> Option<(Vec<Trazo>, Vec<Figura>)> {
        let mut trazos = Vec::new();
        let ultimo = std::mem::take(&mut self.resto);
        self.renglon(&ultimo, &mut trazos);
        if self.otra || (self.nuevas.is_empty() && !self.editado) {
            return None;
        }
        let editado = self.editado;
        let antes = std::mem::take(&mut self.antes);
        let escena = self.escena();
        if editado {
            trazos = rehacer(&antes, &escena);
        }
        Some((trazos, escena))
    }

    /// Aún no llegó nada.
    pub fn vacio(&self) -> bool {
        self.resto.is_empty() && self.nuevas.is_empty() && !self.editado && !self.otra
    }

    /// Dijo que la orden no es sobre el dibujo.
    pub fn es_otra(&self) -> bool {
        self.otra
    }

    /// La escena hasta ahora.
    pub fn escena(&self) -> Vec<Figura> {
        self.base.iter().flatten().chain(&self.nuevas).cloned().collect()
    }

    fn renglon(&mut self, texto: &str, trazos: &mut Vec<Trazo>) {
        if self.otra || self.nuevas.len() >= MAX_FIGURAS {
            return;
        }
        match leer_renglon(texto) {
            Some(Renglon::Figura(f)) => {
                self.nuevas.push(f.clone());
                if !self.editado {
                    trazos.push(Trazo::Pintar(f));
                }
            }
            Some(Renglon::Quitar(n)) if n < self.base.len() => {
                self.base[n] = None;
                self.editado = true;
            }
            Some(Renglon::Cambiar(n, f)) if n < self.base.len() => {
                self.base[n] = Some(f);
                self.editado = true;
            }
            Some(Renglon::Limpiar) if self.nuevas.is_empty() => {
                trazos.extend(caja_de(&self.antes).map(Trazo::Limpiar));
                self.antes.clear();
                self.base.clear();
                self.editado = false;
            }
            Some(Renglon::Otra) if self.nuevas.is_empty() && !self.editado => self.otra = true,
            _ => {}
        }
    }
}

/// Las instrucciones de la IA que dibuja: cortas, para que empiece a dictar ya.
pub fn instrucciones() -> String {
    format!(
        "Dibujas para la persona, que te habla de viva voz en cualquier idioma. Responde SOLO con la escena: una figura por \
renglón, de atrás hacia delante, sin explicar nada. Lienzo: {ANCHO:.0} de ancho por {ALTO:.0} de alto, (0,0) arriba a la izquierda.\n\
rect #rrggbb x y ancho alto\n\
elipse #rrggbb x y ancho alto\n\
poli #rrggbb x,y x,y x,y …\n\
linea #rrggbb grosor x,y x,y …\n\
Las figuras van macizas; para dejar solo el contorno, añade al final «borde 4». Una escena llena todo el lienzo: de 12 a 35 \
figuras con colores bonitos y detalles que la hagan reconocible. Una figura suelta es un solo renglón, centrada si no dicen dónde.\n\
Si te paso lo que ya hay dibujado, numerado, y piden cambiarlo: «quita N», «cambia N rect …» o figuras nuevas encima; no \
repitas lo demás. Si piden un dibujo distinto, empieza con el renglón «limpia».\n\
Si la orden no es dibujar ni cambiar el dibujo, o nombra otro programa que no sea Paint, responde solo «otra».\n\
No lo pienses mucho: empieza a escribir ya."
    )
}

/// El mensaje con la orden y lo que ya hay dibujado.
pub fn pedido(orden: &str, escena: &[Figura]) -> String {
    if escena.is_empty() {
        return orden.to_string();
    }
    let lista: Vec<String> = escena.iter().enumerate().map(|(i, f)| format!("{}. {f}", i + 1)).collect();
    format!("[Ya dibujado]\n{}\n[Orden]\n{orden}", lista.join("\n"))
}

// ───────────── reconocer un dibujo ─────────────

/// «Dibuja», en los 30 idiomas (sin tildes, como deja `normalizar`). Solo decide a quién se le pregunta: si no era un
/// dibujo, la IA que dibuja responde «otra» y la orden sigue su camino normal.
const DIBUJAR: &[&str] = &[
    "dibuja", "dibujes", "dibujame", "dibujar", "dibujarme", "dibuje", "dibujemos", "dibujas", "pintame", "pintes", "pinta", "draw", "sketch",
    "desenha", "desenhe", "desenhar", "desenhes", "dessine", "dessines", "dessiner", "dessinez", "disegna", "disegni", "disegnami", "disegnare",
    "zeichne", "zeichnen", "zeichnest", "teken", "tekenen", "rita", "tegn", "tegne", "piirra", "joonista", "rajzolj", "rajzold", "rajzolni",
    "narysuj", "rysuj", "narysowac", "namaluj", "nakresli", "nakreslit", "nakreslis", "nacrtaj", "narisi", "deseneaza", "desenezi",
    "нарисуй", "нарисовать", "рисуй", "нарисувай", "намалюй", "намалювати", "нацртај", "ζωγραφισε", "σχεδιασε", "ζωγράφισε", "σχεδίασε", "nupiesk",
    "uzzime", "uzzimet", "pingi", "ارسم", "ارسمي", "बनाओ", "बनाइए",
];
/// En chino, japonés y coreano, pegado a lo demás.
const DIBUJAR_PEGADO: &[&str] = &["描い", "描く", "描け", "画一", "画个", "画出", "画幅", "画張", "畫一", "画了", "그려", "그리기", "그림을"];

pub fn es_dibujo(orden: &str) -> bool {
    // «[Quizá no te hablan a ti]» y demás avisos: con ellos decide el cerebro de siempre.
    if orden.trim_start().starts_with('[') {
        return false;
    }
    let n = normalizar(orden);
    n.split(' ').any(|p| DIBUJAR.contains(&p)) || DIBUJAR_PEGADO.iter().any(|d| orden.contains(d))
}

/// «Necesito que me dibujes…»: falta decir qué. Lo que venga después es el resto de la frase, no otra orden.
pub fn falta_decir_que(orden: &str) -> bool {
    let n = normalizar(orden);
    let p: Vec<&str> = n.split_whitespace().collect();
    p.iter().rposition(|x| DIBUJAR.contains(x)).is_some_and(|i| i + 2 >= p.len())
}

// ───────────── lo simple, sin IA (español, inglés, portugués, francés, italiano y alemán) ─────────────

/// En alemán el color concuerda («ein rotes Herz», «einen roten Kreis»): van todas sus formas.
const COLORES: &[(Color, &[&str])] = &[
    ([0, 0, 0], &["negro", "negra", "black", "preto", "preta", "noir", "noire", "nero", "nera", "schwarz", "schwarze", "schwarzer", "schwarzes", "schwarzen"]),
    ([127, 127, 127], &["gris", "gray", "grey", "cinza", "grigio", "grigia", "grau", "graue", "grauer", "graues", "grauen"]),
    ([237, 28, 36], &["rojo", "roja", "red", "vermelho", "vermelha", "rouge", "rosso", "rossa", "rot", "rote", "roter", "rotes", "roten"]),
    ([255, 127, 39], &["naranja", "anaranjado", "orange", "laranja", "arancione"]),
    ([255, 242, 0], &["amarillo", "amarilla", "yellow", "amarelo", "amarela", "jaune", "giallo", "gialla", "gelb", "gelbe", "gelber", "gelbes", "gelben"]),
    ([34, 177, 76], &["verde", "green", "vert", "verte", "grun", "grune", "gruner", "grunes", "grunen"]),
    ([0, 162, 232], &["celeste", "turquesa", "turquoise"]),
    ([63, 72, 204], &["azul", "blue", "bleu", "bleue", "blu", "blau", "blaue", "blauer", "blaues", "blauen"]),
    ([163, 73, 164], &["morado", "morada", "purpura", "violeta", "purple", "violet", "roxo", "roxa", "viola", "lila"]),
    ([255, 255, 255], &["blanco", "blanca", "white", "branco", "branca", "blanc", "blanche", "bianco", "bianca", "weiss", "weisse", "weisser", "weisses", "weissen"]),
    ([185, 122, 87], &["marron", "cafe", "brown", "marrom", "marrone", "braun", "braune", "brauner", "braunes", "braunen"]),
    ([255, 145, 190], &["rosa", "rosado", "rosada", "pink", "rose"]),
    ([255, 201, 14], &["dorado", "dorada", "gold", "dourado", "dore", "dorato"]),
];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Molde {
    Rectangulo,
    Cuadrado,
    Circulo,
    Ovalo,
    Triangulo,
    Rombo,
    Pentagono,
    Hexagono,
    Estrella,
    Corazon,
    Linea,
}

const MOLDES: &[(Molde, &[&str])] = &[
    (Molde::Rectangulo, &["rectangulo", "rectangle", "retangulo", "rettangolo", "rechteck"]),
    (Molde::Cuadrado, &["cuadrado", "square", "quadrado", "carre", "quadrato", "quadrat"]),
    (Molde::Circulo, &["circulo", "circle", "cercle", "cerchio", "kreis"]),
    (Molde::Ovalo, &["ovalo", "elipse", "oval", "ellipse", "ovale", "ellisse"]),
    (Molde::Triangulo, &["triangulo", "triangle", "triangolo", "dreieck"]),
    (Molde::Rombo, &["rombo", "rhombus", "losango", "losange", "raute"]),
    (Molde::Pentagono, &["pentagono", "pentagon", "pentagone", "funfeck"]),
    (Molde::Hexagono, &["hexagono", "hexagon", "hexagone", "esagono", "sechseck"]),
    (Molde::Estrella, &["estrella", "star", "estrela", "etoile", "stella", "stern"]),
    (Molde::Corazon, &["corazon", "heart", "coracao", "coeur", "cuore", "herz"]),
    (Molde::Linea, &["linea", "line", "linha", "ligne", "linie"]),
];

const GRANDE: &[&str] = &["grande", "big", "large", "grand", "gross", "grosse", "grosser", "grosses", "grossen"];
const PEQUENO: &[&str] = &["pequeno", "pequena", "pequeño", "pequeña", "small", "little", "petit", "petite", "piccolo", "piccola", "klein", "kleine", "kleiner", "kleines", "kleinen"];
const IZQUIERDA: &[&str] = &["izquierda", "left", "esquerda", "gauche", "sinistra", "links", "linken"];
const DERECHA: &[&str] = &["derecha", "right", "direita", "droite", "destra", "rechts", "rechten"];
const ARRIBA: &[&str] = &["arriba", "top", "cima", "haut", "oben"];
const ABAJO: &[&str] = &["abajo", "bottom", "baixo", "bas", "basso", "unten"];
const RELLENO: &[&str] = &["relleno", "rellena", "filled", "solid", "preenchido", "preenchida", "rempli", "remplie", "pieno", "piena", "gefullt", "gefullte", "gefullter", "gefulltes", "gefullten"];
/// Pedir que lo ya dibujado cambie de color.
const COLOREAR: &[&str] = &[
    "rellenalo", "rellenala", "rellena", "rellenar", "rellenes", "pintalo", "pintala", "coloreala", "colorealo", "ponlo", "ponla", "hazlo", "hazla",
    "cambialo", "cambiala", "fill", "color", "colour", "paint", "make", "preenche", "preencha", "pinte", "remplis", "colorie", "mets", "riempilo",
    "riempila", "coloralo", "colorala", "fulle", "male", "farbe",
];
/// Lo que puede acompañar sin cambiar lo que se pide.
const DE_PASO: &[&str] = &[
    "oye", "hey", "ok", "vale", "perfecto", "bueno", "listo", "ahora", "y", "por", "favor", "please", "now", "and", "necesito", "quiero", "que",
    "puedes", "can", "you", "could", "i", "want", "need", "me", "un", "una", "a", "an", "el", "la", "lo", "le", "il", "les", "der", "die", "das", "ein",
    "eine", "einen", "eines", "um", "uma", "o", "une", "uno", "en", "in", "em", "no", "na", "au", "im", "al", "nel", "de", "del", "do", "da", "du", "di",
    "of", "con", "with", "com", "avec", "mit", "mitad", "medio", "centro", "middle", "center", "centre", "meio", "milieu", "mezzo", "mitte", "the", "at",
    "on", "to", "paint", "pantalla", "lienzo", "canvas", "tela", "it", "es", "s", "hacia", "side", "color", "colour", "cor", "couleur", "colore", "farbe",
    "parte", "lado", "alla", "sulla", "zu", "auf", "nun", "bitte", "agora", "maintenant", "adesso", "moi", "mir", "mi", "ella", "este", "ese", "esta",
];

fn una<T: Copy + PartialEq>(palabras: &[&str], tabla: &[(T, &[&str])]) -> Result<Option<T>, ()> {
    let mut r = None;
    for p in palabras {
        if let Some((v, _)) = tabla.iter().find(|(_, n)| n.contains(p)) {
            if r.is_some_and(|x| x != *v) {
                return Err(());
            }
            r = Some(*v);
        }
    }
    Ok(r)
}

/// Una sola figura pedida con palabras conocidas («dibuja un círculo rojo grande a la izquierda»). Con cualquier palabra
/// que no conoce, `None`: que la entienda la IA. Sin color, solo el contorno, como al dibujarla a mano.
pub fn suelta(orden: &str) -> Option<Figura> {
    if !es_dibujo(orden) {
        return None;
    }
    let n = normalizar(orden);
    let p: Vec<&str> = n.split(' ').collect();
    let molde = una(&p, MOLDES).ok()??;
    let tinta = una(&p, COLORES).ok()?;
    let hay = |lista: &[&str]| p.iter().any(|x| lista.contains(x));
    let conocida = |x: &&str| {
        [DIBUJAR, GRANDE, PEQUENO, IZQUIERDA, DERECHA, ARRIBA, ABAJO, RELLENO, DE_PASO].iter().any(|l| l.contains(x))
            || MOLDES.iter().any(|(_, n)| n.contains(x))
            || COLORES.iter().any(|(_, n)| n.contains(x))
    };
    if !p.iter().all(|x| conocida(&x)) || p.iter().filter(|x| MOLDES.iter().any(|(_, n)| n.contains(x))).count() != 1 {
        return None;
    }
    let tamano = if hay(GRANDE) { 1.8 } else if hay(PEQUENO) { 0.5 } else { 1.0 };
    let (w, h) = match molde {
        Molde::Rectangulo | Molde::Ovalo => (380.0, 210.0),
        Molde::Linea => (420.0, 0.0),
        _ => (220.0, 220.0),
    };
    let (w, h) = (w * tamano, h * tamano);
    let cx = if hay(IZQUIERDA) { w / 2.0 + 40.0 } else if hay(DERECHA) { ANCHO - w / 2.0 - 40.0 } else { ANCHO / 2.0 };
    let cy = if hay(ARRIBA) { h / 2.0 + 20.0 } else if hay(ABAJO) { ALTO - h / 2.0 - 20.0 } else { ALTO / 2.0 };
    let (x, y) = (cx - w / 2.0, cy - h / 2.0);
    let forma = match molde {
        Molde::Rectangulo | Molde::Cuadrado => Forma::Rect(x, y, w, h),
        Molde::Circulo | Molde::Ovalo => Forma::Elipse(x, y, w, h),
        Molde::Linea => Forma::Linea(5.0, vec![(x, cy), (x + w, cy)]),
        Molde::Triangulo => Forma::Poligono(vec![(cx, y), (x + w, y + h), (x, y + h)]),
        Molde::Rombo => Forma::Poligono(vec![(cx, y), (x + w, cy), (cx, y + h), (x, cy)]),
        Molde::Pentagono => Forma::Poligono(regular(5, 1.0, cx, cy, h / 2.0)),
        Molde::Hexagono => Forma::Poligono(regular(6, 1.0, cx, cy, h / 2.0)),
        Molde::Estrella => Forma::Poligono(regular(10, 0.4, cx, cy, h / 2.0)),
        Molde::Corazon => Forma::Poligono(corazon(cx, cy, h)),
    };
    let macizo = tinta.is_some() || hay(RELLENO) || molde == Molde::Linea;
    Some(Figura { color: tinta.unwrap_or([0, 0, 0]), forma, borde: (!macizo).then_some(4.0) })
}

/// Polígono de `n` vértices con el primero arriba; los impares, a `dentro` del radio (0,4: una estrella).
fn regular(n: usize, dentro: f32, cx: f32, cy: f32, radio: f32) -> Vec<Punto> {
    (0..n)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / n as f32 - std::f32::consts::FRAC_PI_2;
            let r = if i % 2 == 1 { radio * dentro } else { radio };
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

fn corazon(cx: f32, cy: f32, alto: f32) -> Vec<Punto> {
    (0..60)
        .map(|i| {
            let t = std::f32::consts::TAU * i as f32 / 60.0;
            let x = 16.0 * t.sin().powi(3);
            let y = 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos();
            (cx + x * alto / 29.0, cy - (y + 2.5) * alto / 29.0)
        })
        .collect()
}

fn casi(a: &str, b: &str) -> bool {
    let letras = |t: &str| t.chars().collect::<Vec<_>>();
    crate::oido_corregido::distancia(&letras(a), &letras(b)) <= 2
}

/// «Rellénalo de verde» cuando lo dibujado es una sola figura: la misma, maciza y de ese color.
pub fn retoque(orden: &str, escena: &[Figura]) -> Option<Vec<Figura>> {
    let [figura] = escena else { return None };
    let n = normalizar(orden);
    let p: Vec<&str> = n.split(' ').collect();
    let color = una(&p, COLORES).ok()??;
    // El oído se come sílabas: «rellalo» es «rellénalo».
    let colorear = |x: &&str| COLOREAR.contains(x) || (x.len() >= 6 && COLOREAR.iter().any(|c| c.len() >= 6 && casi(c, x)));
    let pide = p.iter().any(colorear);
    let conocida = |x: &&str| {
        colorear(x) || DE_PASO.contains(x) || COLORES.iter().any(|(_, n)| n.contains(x)) || MOLDES.iter().any(|(_, n)| n.contains(x))
    };
    (pide && p.iter().all(|x| conocida(&x))).then(|| vec![Figura { color, borde: None, ..figura.clone() }])
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lo_que_sale_en_la_documentacion_va_sin_ia() {
        for orden in [
            "draw a blue circle on the left",
            "dibuja una estrella amarilla",
            "dessine un triangle vert a droite",
            "zeichne ein kleines rotes Herz",
            "disegna un cerchio rosso a sinistra",
            "desenha uma estrela azul",
            "draw a green triangle on the right",
            "dibuja un corazón amarillo pequeño",
        ] {
            assert!(suelta(orden).is_some(), "{orden}");
        }
    }

    #[test]
    fn el_color_aleman_concuerda() {
        for (orden, color) in [
            ("zeichne ein rotes Herz", [237, 28, 36]),
            ("Zeichne einen grünen Kreis links", [34, 177, 76]),
            ("zeichne eine große blaue Linie", [63, 72, 204]),
            ("zeichne ein weißes Quadrat", [255, 255, 255]),
        ] {
            assert_eq!(suelta(orden).map(|f| f.color), Some(color), "{orden}");
        }
    }

    #[test]
    fn lo_que_dijo_el_26_12_sale_sin_ia() {
        let f = suelta("Perfecto, necesito que dibujes un rectángulo en la mitad.").expect("rectángulo");
        assert_eq!((&f.forma, f.borde), (&Forma::Rect(310.0, 120.0, 380.0, 210.0), Some(4.0)));
        assert!(falta_decir_que("Luna, necesito que me dibujes.") && falta_decir_que("dibújame un"));
        assert!(!falta_decir_que("Necesito que dibujes una playa."));
        let r = retoque("rellénalo de color verde.", &[f.clone()]).expect("relleno");
        assert_eq!((r[0].color, r[0].borde, &r[0].forma), ([34, 177, 76], None, &f.forma));
        assert!(retoque("Rellalo de color verde.", &[f.clone()]).is_some(), "mal oído");
        assert!(retoque("no lo pintes de verde", &[f.clone()]).is_none());
        assert!(retoque("Oye, abre el correo verde", &[f.clone()]).is_none());
        assert!(retoque("rellénalo de verde", &[f.clone(), f]).is_none(), "¿cuál de las dos? que lo decida la IA");
    }

    #[test]
    fn figuras_sueltas_en_varios_idiomas() {
        let c = |t: &str| suelta(t).map(|f| f.color);
        assert_eq!(c("Oye, dibuja un círculo rojo grande a la izquierda"), Some([237, 28, 36]));
        assert_eq!(c("Draw a small blue star at the top"), Some([63, 72, 204]));
        assert_eq!(c("desenha um quadrado amarelo"), Some([255, 242, 0]));
        assert_eq!(c("dessine un triangle vert"), Some([34, 177, 76]));
        assert_eq!(c("disegna un cuore rosso"), Some([237, 28, 36]));
        assert_eq!(c("Zeichne einen Kreis"), Some([0, 0, 0]));
        for otra in ["dibuja un paisaje nocturno", "dibuja dos círculos", "dibuja un círculo y un cuadrado", "abre el círculo rojo", "dibuja un círculo verde oscuro"] {
            assert_eq!(c(otra), None, "{otra}");
        }
        for t in ["un corazón", "una estrella grande", "un hexágono abajo", "un rectángulo grande a la derecha", "un rombo arriba"] {
            let Caja(x0, y0, x1, y1) = suelta(&format!("dibuja {t}")).unwrap_or_else(|| panic!("{t}")).caja();
            assert!(x0 >= 0.0 && y0 >= 0.0 && x1 <= ANCHO && y1 <= ALTO, "{t} se sale: {x0} {y0} {x1} {y1}");
        }
    }

    #[test]
    fn reconoce_un_dibujo_en_cualquier_idioma() {
        for t in ["Necesito que dibujes un paisaje nocturno", "нарисуй кота", "猫を描いて", "画一只猫", "고양이 그려줘", "ارسم قطة", "narysuj kota", "rajzolj egy macskát"] {
            assert!(es_dibujo(t), "{t}");
        }
        for t in ["abre Paint", "open paint", "cierra la pantalla", "打开画面", "[Quizá no te hablan a ti] dibuja un gato"] {
            assert!(!es_dibujo(t), "{t}");
        }
    }

    #[test]
    fn dicta_y_se_pinta_segun_llega() {
        let mut d = Dictado::default();
        assert!(d.llega("rect #102040 0 0 10").is_empty(), "a medias");
        let t = d.llega("00 450\nelipse amarillo 700,40 80 80\nClaro, aquí tienes:\npoli #0a0 1,2 3");
        assert_eq!(t.len(), 2);
        assert!(matches!(&t[0], Trazo::Pintar(Figura { color: [16, 32, 64], forma: Forma::Rect(0.0, 0.0, 1000.0, 450.0), .. })));
        let (resto, escena) = {
            d.llega(",4 5,6");
            d.termina().expect("escena")
        };
        assert_eq!((resto.len(), escena.len()), (1, 3), "el último renglón sin salto también cuenta");
    }

    #[test]
    fn cambia_lo_ya_dibujado() {
        let f = |t: &str| leer_figura(t).unwrap();
        let antes = vec![f("rect azul 0 0 1000 450"), f("elipse blanco 700 40 80 80"), f("linea negro 4 1,1 9,9")];
        let mut d = Dictado::sobre(&antes);
        assert!(d.llega("quita 2\nrect rojo 5 5 5 5\n").is_empty(), "al quitar algo se repinta todo al final");
        let (trazos, escena) = d.termina().unwrap();
        assert_eq!(escena, vec![antes[0].clone(), antes[2].clone(), f("rect rojo 5 5 5 5")]);
        assert!(matches!(trazos[0], Trazo::Limpiar(_)) && trazos.len() == 4);
        // Un dibujo distinto borra el anterior y va por partes.
        let mut d = Dictado::sobre(&antes);
        assert_eq!(d.llega("limpia\nrect rojo 1 1 5 5\n").len(), 2);
        assert_eq!(d.termina().unwrap().1.len(), 1);
        // No era para el dibujo.
        let mut d = Dictado::sobre(&antes);
        d.llega("otra");
        assert!(d.termina().is_none());
        assert!(Dictado::default().termina().is_none());
    }

    #[test]
    fn lo_dictado_se_escribe_igual_y_lo_roto_se_ignora() {
        for t in ["rect #102040 0 0 1000 450", "poli #00aa00 1,2 3,4 5,6 borde 4", "linea #ffffff 3 1,2 3,4"] {
            assert_eq!(leer_figura(t).unwrap().to_string(), t);
        }
        for t in ["rect azul 1 2 3", "rect nada 1 2 3 4", "rect azul 1 2 NaN 4", "rect azul 1 2 -3 4", "poli azul 1,2 3,4", "", "rect #é12345 1 2 3 4"] {
            assert!(leer_figura(t).is_none(), "{t}");
        }
        assert!(pedido("quita la luna", &[leer_figura("rect azul 1 2 3 4").unwrap()]).contains("1. rect #3f48cc 1 2 3 4"));
    }
}
