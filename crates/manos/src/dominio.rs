//! Reglas puras de las manos: no tocan Windows, por eso se prueban solas.

/// Teclas que el cerebro puede pedir, con nombres en español o en inglés.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tecla {
    Ctrl,
    Alt,
    Mayus,
    Win,
    Enter,
    Esc,
    Tab,
    Espacio,
    Retroceso,
    Suprimir,
    Arriba,
    Abajo,
    Izquierda,
    Derecha,
    Inicio,
    Fin,
    RePag,
    AvPag,
    F(u8),
    PlayPausa,
    Caracter(char),
}

impl Tecla {
    pub fn es_modificador(self) -> bool {
        matches!(self, Tecla::Ctrl | Tecla::Alt | Tecla::Mayus | Tecla::Win)
    }

    fn desde_nombre(nombre: &str) -> Option<Tecla> {
        let n = nombre.trim().to_lowercase();
        let t = match n.as_str() {
            "ctrl" | "control" => Tecla::Ctrl,
            "alt" | "option" | "opcion" | "opción" => Tecla::Alt,
            "shift" | "mayus" | "mayús" | "mayusculas" => Tecla::Mayus,
            "win" | "windows" | "super" | "meta" | "cmd" | "command" | "comando" => Tecla::Win,
            "enter" | "intro" | "return" | "entrar" => Tecla::Enter,
            "esc" | "escape" => Tecla::Esc,
            "tab" | "tabulador" => Tecla::Tab,
            "space" | "espacio" => Tecla::Espacio,
            "backspace" | "retroceso" | "borrar" => Tecla::Retroceso,
            "delete" | "del" | "suprimir" | "supr" => Tecla::Suprimir,
            "up" | "arriba" => Tecla::Arriba,
            "down" | "abajo" => Tecla::Abajo,
            "left" | "izquierda" => Tecla::Izquierda,
            "right" | "derecha" => Tecla::Derecha,
            "home" | "inicio" => Tecla::Inicio,
            "end" | "fin" => Tecla::Fin,
            "pageup" | "repag" => Tecla::RePag,
            "pagedown" | "avpag" => Tecla::AvPag,
            "playpause" | "play" | "pausa" | "reproducir" => Tecla::PlayPausa,
            _ => {
                if let Some(num) = n.strip_prefix('f').and_then(|r| r.parse::<u8>().ok()) {
                    if (1..=12).contains(&num) {
                        return Some(Tecla::F(num));
                    }
                }
                let mut chars = nombre.trim().chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) => Tecla::Caracter(c.to_ascii_lowercase()),
                    _ => return None,
                }
            }
        };
        Some(t)
    }
}

/// Convierte "ctrl+shift+t" o "Ctrl + L" en teclas: primero los modificadores, al final una tecla normal.
pub fn parsear_combinacion(texto: &str) -> Result<Vec<Tecla>, String> {
    let partes: Vec<&str> = if texto.trim() == "+" { vec!["+"] } else { texto.split('+').collect() };
    if partes.iter().any(|p| p.trim().is_empty()) {
        return Err(format!("combinación vacía o mal escrita: «{texto}»"));
    }
    let teclas: Vec<Tecla> = partes
        .iter()
        .map(|p| Tecla::desde_nombre(p).ok_or_else(|| format!("no conozco la tecla «{}»", p.trim())))
        .collect::<Result<_, _>>()?;
    let normales = teclas.iter().filter(|t| !t.es_modificador()).count();
    if normales > 1 {
        return Err(format!("solo puede haber una tecla normal en «{texto}»"));
    }
    if let Some(i) = teclas.iter().position(|t| !t.es_modificador()) {
        if i != teclas.len() - 1 {
            return Err(format!("la tecla normal va al final en «{texto}»"));
        }
    }
    Ok(teclas)
}

/// El mismo atajo en Mac: las recetas y los modelos piensan en los de Windows. Cmd va como `Win`. Sirve también para el que
/// ya viene escrito a la manera de Mac («cmd+s»).
pub fn atajo_en_mac(c: &[Tecla]) -> Vec<Tecla> {
    use Tecla::{Abajo, Alt, Arriba, Caracter, Ctrl, Derecha, Espacio, F, Fin, Inicio, Izquierda, Tab, Win};
    let suyo = |t: &[Tecla]| t.to_vec();
    match c {
        // La tecla Windows sola abre el buscador de programas: aquí, Spotlight.
        [Win] => return suyo(&[Win, Espacio]),
        [Alt, F(4)] => return suyo(&[Win, Caracter('w')]),
        [Alt, Tab] => return suyo(&[Win, Tab]),
        [Alt, Caracter('d')] => return suyo(&[Win, Caracter('l')]),
        [Alt, t @ (Izquierda | Derecha)] => return suyo(&[Win, *t]),
        [F(5)] => return suyo(&[Win, Caracter('r')]),
        [F(11)] => return suyo(&[Ctrl, Win, Caracter('f')]),
        _ => {}
    }
    let Some((ultima, antes)) = c.split_last() else { return Vec::new() };
    // Cambiar de pestaña es igual en los tres sistemas; y quien ya pide Cmd sabe lo que quiere.
    if *ultima == Tab || antes.contains(&Win) {
        return suyo(c);
    }
    let con_ctrl = antes.contains(&Ctrl);
    let mut v: Vec<Tecla> = antes.iter().map(|t| if *t == Ctrl { Win } else { *t }).collect();
    // Principio y fin de la línea o, con Ctrl, del documento.
    v.push(match ultima {
        Inicio if con_ctrl => Arriba,
        Fin if con_ctrl => Abajo,
        Inicio => Izquierda,
        Fin => Derecha,
        t => *t,
    });
    if matches!(ultima, Inicio | Fin) && !con_ctrl {
        v.insert(0, Win);
    }
    v
}

/// El marco en el que el cerebro ve la pantalla: la captura reducida. Todas las coordenadas
/// que entran y salen de las herramientas están en este marco.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marco {
    pub origen_x: i32,
    pub origen_y: i32,
    pub ancho_pantalla: u32,
    pub alto_pantalla: u32,
    pub ancho: u32,
    pub alto: u32,
}

impl Marco {
    /// Reduce la pantalla para que el lado mayor no pase de `lado_max` (las imágenes grandes cuestan más).
    pub fn para(origen_x: i32, origen_y: i32, ancho_pantalla: u32, alto_pantalla: u32, lado_max: u32) -> Marco {
        let mayor = ancho_pantalla.max(alto_pantalla).max(1);
        let f = (lado_max as f64 / mayor as f64).min(1.0);
        Marco {
            origen_x,
            origen_y,
            ancho_pantalla,
            alto_pantalla,
            ancho: ((ancho_pantalla as f64 * f).round() as u32).max(1),
            alto: ((alto_pantalla as f64 * f).round() as u32).max(1),
        }
    }

    /// Píxeles de pantalla por cada unidad del marco.
    pub fn escala(&self) -> f64 {
        self.ancho_pantalla as f64 / self.ancho as f64
    }

    /// De coordenadas del marco a píxeles reales de la pantalla.
    pub fn a_pantalla(&self, x: i32, y: i32) -> (i32, i32) {
        let x = x.clamp(0, self.ancho as i32 - 1);
        let y = y.clamp(0, self.alto as i32 - 1);
        let e = self.escala();
        (self.origen_x + (x as f64 * e).round() as i32, self.origen_y + (y as f64 * e).round() as i32)
    }

    /// De píxeles reales de la pantalla a coordenadas del marco (None si queda fuera).
    pub fn a_marco(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        let e = self.escala();
        let mx = ((x - self.origen_x) as f64 / e).round() as i32;
        let my = ((y - self.origen_y) as f64 / e).round() as i32;
        ((0..self.ancho as i32).contains(&mx) && (0..self.alto as i32).contains(&my)).then_some((mx, my))
    }
}

/// ¿Es una dirección web? Si lo es, la devuelve completa (con https://).
pub fn direccion_web(texto: &str) -> Option<String> {
    let t = texto.trim();
    let minus = t.to_lowercase();
    if minus.starts_with("http://") || minus.starts_with("https://") {
        return Some(t.to_string());
    }
    if minus.starts_with("www.") || (!t.contains(' ') && !t.contains('\\') && tiene_dominio(&minus)) {
        return Some(format!("https://{t}"));
    }
    None
}

fn tiene_dominio(t: &str) -> bool {
    const FINALES: [&str; 10] = [".com", ".co", ".org", ".net", ".io", ".es", ".dev", ".app", ".tv", ".edu"];
    let host = t.split('/').next().unwrap_or("");
    FINALES.iter().any(|f| host.ends_with(f) || host.contains(&format!("{f}.")))
}

/// Detecta "Esc dos veces": la segunda pulsación dentro de `ventana_ms` frena todo.
#[derive(Debug, Default)]
pub struct DetectorEsc {
    ultima_ms: Option<u64>,
}

impl DetectorEsc {
    pub const VENTANA_MS: u64 = 650;

    pub const fn nuevo() -> Self {
        DetectorEsc { ultima_ms: None }
    }

    /// Registra una pulsación real de Esc. Devuelve true si hay que frenar.
    pub fn pulsacion(&mut self, ahora_ms: u64) -> bool {
        let frenar = matches!(self.ultima_ms, Some(t) if ahora_ms.saturating_sub(t) <= Self::VENTANA_MS);
        self.ultima_ms = if frenar { None } else { Some(ahora_ms) };
        frenar
    }
}

/// Un control de la ventana, tal como se lo mostramos al cerebro.
#[derive(Clone, Debug, PartialEq)]
pub struct Elemento {
    pub numero: u32,
    pub tipo: String,
    pub nombre: String,
    pub valor: String,
    pub centro: (i32, i32),
}

/// El control que mejor encaja con `nombre`: primero el de nombre igual, luego el que empieza así y luego el que lo
/// contiene; a igualdad, uno que se pulsa (botón, enlace, menú, pestaña…) antes que un texto, y el de nombre más corto.
pub fn mejor_control<'a>(elementos: &'a [Elemento], nombre: &str) -> Option<&'a Elemento> {
    let normal = nombre_de_control;
    let n = normal(nombre);
    if n.is_empty() {
        return None;
    }
    elementos
        .iter()
        .filter_map(|e| {
            let en = normal(&e.nombre);
            let grado = if en == n {
                0
            } else if en.starts_with(&n) {
                1
            } else if contiene_desde_palabra(&en, &n) {
                // Desde el principio de una palabra: «Iniciar» no es «Reiniciar» (21-12: reinició el cronómetro).
                2
            } else {
                return None;
            };
            Some(((grado, !es_pulsable(&e.tipo), en.chars().count()), e))
        })
        .min_by_key(|(clave, _)| *clave)
        .map(|(_, e)| e)
}

/// Dónde girar la rueda en una ventana (izquierda, arriba, derecha, abajo): en el ratón si está sobre el contenido (así
/// baja la columna que se mira) y, si no, en el centro. Sobre las pestañas, la barra de direcciones o un borde, la
/// rueda no mueve la página (22-12: el ratón estaba en la esquina y «baja la página» no hacía nada).
pub fn punto_de_rueda((izq, arr, der, aba): (i32, i32, i32, i32), raton: Option<(i32, i32)>) -> (i32, i32) {
    let (ancho, alto) = (der - izq, aba - arr);
    let contenido = |(x, y): &(i32, i32)| {
        // Las barras de arriba ocupan hasta ~150 px; a los lados y abajo, los bordes y la barra de desplazamiento.
        let barras = 160.min(alto / 4);
        (izq + ancho / 50..der - ancho / 50).contains(x) && (arr + barras..aba - alto / 25).contains(y)
    };
    raton.filter(contenido).unwrap_or((izq + ancho / 2, arr + alto / 2))
}

/// ¿Se le hace clic a un control de ese tipo (botón, enlace, menú, pestaña…)?
pub fn es_pulsable(tipo: &str) -> bool {
    const PULSABLES: [&str; 10] =
        ["Button", "Hyperlink", "MenuItem", "ListItem", "TabItem", "SplitButton", "CheckBox", "RadioButton", "TreeItem", "DataItem"];
    PULSABLES.contains(&tipo)
}

/// ¿`parte` aparece en `texto` empezando una palabra? («guardar» en «Guardar como» o «Sí, guardar»; no en «resguardar»).
fn contiene_desde_palabra(texto: &str, parte: &str) -> bool {
    texto.match_indices(parte).any(|(i, _)| texto[..i].chars().next_back().is_none_or(|c| !c.is_alphanumeric()))
}

/// Un nombre de control para comparar: sin mayúsculas ni espacios de más.
fn nombre_de_control(s: &str) -> String {
    s.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// ¿El control se llama exactamente así? (sin contar mayúsculas ni espacios de más).
pub fn es_nombre_igual(control: &str, pedido: &str) -> bool {
    nombre_de_control(control) == nombre_de_control(pedido)
}

/// Tipos de control con los que se puede hacer algo (o que dan contexto útil).
pub fn tipo_util(tipo: &str) -> bool {
    const UTILES: [&str; 22] = [
        "Button", "Edit", "Hyperlink", "ListItem", "MenuItem", "TabItem", "CheckBox", "RadioButton", "ComboBox",
        "Slider", "SplitButton", "TreeItem", "DataItem", "Text", "Image", "Document", "MenuBar", "ToolBar",
        "Spinner", "Tab", "Menu", "Header",
    ];
    UTILES.contains(&tipo)
}

pub fn formatear_lista(titulo: &str, elementos: &[Elemento], recortados: usize) -> String {
    let mut s = format!("Ventana: «{titulo}». Controles visibles (número, tipo, nombre, centro x,y en el marco de la captura):\n");
    for e in elementos {
        let valor = if e.valor.is_empty() { String::new() } else { format!(" = «{}»", recortar(&e.valor, 60)) };
        s.push_str(&format!("[{}] {} «{}»{} ({}, {})\n", e.numero, e.tipo, recortar(&e.nombre, 90), valor, e.centro.0, e.centro.1));
    }
    if recortados > 0 {
        s.push_str(&format!("… y {recortados} controles más que no caben. Pide más con max_elementos o usa una captura.\n"));
    }
    s
}

pub fn recortar(texto: &str, max: usize) -> String {
    let limpio: String = texto.split_whitespace().collect::<Vec<_>>().join(" ");
    if limpio.chars().count() <= max {
        limpio
    } else {
        format!("{}…", limpio.chars().take(max).collect::<String>())
    }
}

/// Un programa del menú Inicio: su nombre visible y su identificador para abrirlo
/// (`shell:AppsFolder\<id>` abre igual una app de la Tienda, Office o un programa clásico).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Programa {
    pub nombre: String,
    pub id: String,
}

fn plano(s: &str) -> String {
    let sin_tildes: String = s
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect();
    sin_tildes.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Entradas del menú Inicio que no son el programa (desinstaladores, ayudas, léeme).
fn es_accesorio(nombre: &str) -> bool {
    let n = plano(nombre);
    ["desinstalar", "uninstall", "leeme", "readme", "ayuda", "help", "manual", "documentation", "release notes"]
        .iter()
        .any(|p| n.contains(p))
}

/// El programa que mejor encaja con lo pedido: nombre exacto, luego que empiece igual, luego que lo contenga
/// (entre varios, el nombre más corto: «Paint» antes que «Paint 3D»).
pub fn elegir_programa<'a>(lista: &'a [Programa], pedido: &str) -> Option<&'a Programa> {
    let p = plano(pedido.trim().trim_end_matches(".exe"));
    if p.is_empty() {
        return None;
    }
    let candidatos = || lista.iter().filter(|x| !es_accesorio(&x.nombre));
    let mejor = |f: &dyn Fn(&str) -> bool| candidatos().filter(|x| f(&plano(&x.nombre))).min_by_key(|x| x.nombre.chars().count());
    let palabra = format!("{p} ");
    mejor(&|n| n == p)
        .or_else(|| mejor(&|n| n.starts_with(&palabra)))
        .or_else(|| mejor(&|n| n.split(' ').any(|w| w == p)))
        .or_else(|| (p.chars().count() >= 4).then(|| mejor(&|n| n.contains(&p))).flatten())
}

/// Botones que descartan los cambios al cerrar un programa, en los 30 idiomas.
const NO_GUARDAR: &[&str] = &[
    "no guardar", "don't save", "dont save", "do not save", "ne pas enregistrer", "non salvare", "nicht speichern",
    "não salvar", "não guardar", "nao salvar", "لا تحفظ", "عدم الحفظ", "保存しない", "不保存", "저장 안 함", "저장하지 않음",
    "सहेजें नहीं", "सेव न करें",
    "без запазване", "neukládat", "gem ikke", "χωρίς αποθήκευση", "ära salvesta", "älä tallenna",
    "ne spremaj", "ne mentse", "neįrašyti", "nesaglabāt", "issejvjax", "niet opslaan",
    "nie zapisuj", "nu salva", "не сохранять", "neukladať", "ne shrani", "spara inte",
    "не зберігати",
];

/// ¿Este botón es «No guardar»? Sin mayúsculas, sin «&» de atajo y con el apóstrofo curvo como el recto.
pub fn es_boton_no_guardar(nombre: &str) -> bool {
    let n = nombre.replace('&', "").replace('\u{2019}', "'").to_lowercase();
    let n = n.trim().trim_end_matches(['.', '…']).trim();
    NO_GUARDAR.contains(&n)
}

/// Un círculo como polígono (para rellenarlo como cualquier figura).
pub fn circulo(cx: f64, cy: f64, r: f64) -> Vec<(f64, f64)> {
    let lados = ((r * 0.6) as usize).clamp(16, 96);
    (0..lados)
        .map(|i| {
            let a = i as f64 / lados as f64 * std::f64::consts::TAU;
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

/// El mismo trazo con menos puntos: sobran los que se apartan menos de `margen` píxeles de la recta entre sus vecinos.
pub fn simplificar(puntos: &[(i32, i32)], margen: f64) -> Vec<(i32, i32)> {
    if puntos.len() < 3 {
        return puntos.to_vec();
    }
    let mut quedan = vec![false; puntos.len()];
    (quedan[0], quedan[puntos.len() - 1]) = (true, true);
    let mut tramos = vec![(0, puntos.len() - 1)];
    while let Some((a, b)) = tramos.pop() {
        let ((ax, ay), (bx, by)) = (puntos[a], puntos[b]);
        let (dx, dy) = (f64::from(bx - ax), f64::from(by - ay));
        let largo = dx.hypot(dy);
        // Un trazo cerrado empieza y acaba en el mismo punto: ahí cuenta la distancia a él.
        let lejos = |i: usize| {
            let (px, py) = (f64::from(puntos[i].0 - ax), f64::from(puntos[i].1 - ay));
            if largo < 1.0 { px.hypot(py) } else { (px * dy - py * dx).abs() / largo }
        };
        let peor = (a + 1..b).map(|i| (i, lejos(i))).max_by(|x, y| x.1.total_cmp(&y.1));
        if let Some((i, _)) = peor.filter(|(_, d)| *d > margen) {
            quedan[i] = true;
            tramos.extend([(a, i), (i, b)]);
        }
    }
    puntos.iter().zip(quedan).filter_map(|(p, q)| q.then_some(*p)).collect()
}

/// Los trazos que rellenan un polígono con un pincel de `separacion` píxeles: rayas horizontales de borde a borde.
/// Las filas con un solo tramo (figuras convexas: soles, montañas, cielos) se unen en un zigzag de un solo trazo
/// (sin soltar el botón: mucho más rápido); con varios tramos por fila, cada tramo es un trazo aparte.
pub fn rayas_de_relleno(poligono: &[(f64, f64)], separacion: f64) -> Vec<Vec<(i32, i32)>> {
    let n = poligono.len();
    if n < 3 || separacion <= 0.0 {
        return Vec::new();
    }
    let ymin = poligono.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let ymax = poligono.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    let mut trazos: Vec<Vec<(i32, i32)>> = Vec::new();
    let mut zigzag: Vec<(i32, i32)> = Vec::new();
    let mut a_la_derecha = true;
    let mut fila = 0usize;
    // La primera y la última raya van medio pincel hacia dentro, para no pasarse del borde.
    let mut y = ymin + separacion / 2.0;
    let filas = ((ymax - ymin) / separacion).ceil().max(1.0) as usize;
    while fila < filas {
        let yy = y.min(ymax - separacion / 2.0).max(ymin);
        let mut cortes: Vec<f64> = Vec::new();
        for i in 0..n {
            let (a, b) = (poligono[i], poligono[(i + 1) % n]);
            // Regla medio abierta: cada vértice cuenta una sola vez.
            if (a.1 <= yy && b.1 > yy) || (b.1 <= yy && a.1 > yy) {
                cortes.push(a.0 + (yy - a.1) / (b.1 - a.1) * (b.0 - a.0));
            }
        }
        cortes.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let tramos: Vec<(i32, i32)> = cortes
            .chunks_exact(2)
            .map(|c| (c[0].round() as i32, c[1].round() as i32))
            .filter(|(a, b)| b >= a)
            .collect();
        let yi = yy.round() as i32;
        if tramos.len() == 1 {
            let (x0, x1) = tramos[0];
            let (desde, hasta) = if a_la_derecha { (x0, x1) } else { (x1, x0) };
            zigzag.push((desde, yi));
            zigzag.push((hasta, yi));
            a_la_derecha = !a_la_derecha;
        } else {
            if zigzag.len() >= 2 {
                trazos.push(std::mem::take(&mut zigzag));
            }
            zigzag.clear();
            a_la_derecha = true;
            for (x0, x1) in tramos {
                trazos.push(vec![(x0, yi), (x1.max(x0 + 1), yi)]);
            }
        }
        fila += 1;
        y += separacion;
    }
    if zigzag.len() >= 2 {
        trazos.push(zigzag);
    }
    trazos
}

/// Grosor de una raya horizontal recién pintada que pasa por `(x, y)`: cuántos píxeles seguidos, arriba y abajo,
/// tienen su mismo color (`color` lee la pantalla; `None` fuera de ella). `None` si no se distingue de lo que hay
/// alrededor (pasa de `tope`: pintar blanco sobre blanco) o si cae fuera.
pub fn grosor_de_raya(color: impl Fn(i32, i32) -> Option<[u8; 3]>, x: i32, y: i32, tope: u32) -> Option<u32> {
    let base = color(x, y)?;
    let igual = |c: [u8; 3]| (0..3).all(|i| c[i].abs_diff(base[i]) <= 40);
    let mut alto = 1u32;
    for paso in [-1i32, 1] {
        let mut yy = y + paso;
        while color(x, yy).is_some_and(igual) {
            alto += 1;
            if alto > tope {
                return None;
            }
            yy += paso;
        }
    }
    Some(alto)
}

/// Dónde corta la fila `y` a un polígono: sus tramos de izquierda a derecha (regla medio abierta: cada vértice
/// cuenta una sola vez).
fn tramos_en(poligono: &[(f64, f64)], y: f64) -> Vec<(f64, f64)> {
    let n = poligono.len();
    let mut cortes: Vec<f64> = Vec::new();
    for i in 0..n {
        let (a, b) = (poligono[i], poligono[(i + 1) % n]);
        if (a.1 <= y && b.1 > y) || (b.1 <= y && a.1 > y) {
            cortes.push(a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0));
        }
    }
    cortes.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    cortes.chunks_exact(2).map(|c| (c[0], c[1])).filter(|(a, b)| b >= a).collect()
}

/// Las rayas para rellenar un polígono con un pincel redondo de `grosor` px sin salirse: cada raya va medio pincel
/// hacia dentro de todos los bordes (también los inclinados: el tramo de cada fila es el que cabe en toda la franja
/// que tapa el pincel) y algo más juntas que el pincel, sin huecos. Lo que es más estrecho que el pincel queda como
/// un toque en su centro. Filas de un solo tramo, en zigzag sin soltar el botón; con varios, un trazo por tramo.
pub fn rayas_con_pincel(poligono: &[(f64, f64)], grosor: f64) -> Vec<Vec<(i32, i32)>> {
    if poligono.len() < 3 || grosor <= 0.0 {
        return Vec::new();
    }
    let m = grosor / 2.0;
    let separacion = (grosor * 0.8).max(1.0);
    let ymin = poligono.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let ymax = poligono.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    if ymax - ymin <= 0.0 {
        return Vec::new();
    }
    let (desde, hasta) = if ymax - ymin > 2.0 * m { (ymin + m, ymax - m) } else { ((ymin + ymax) / 2.0, (ymin + ymax) / 2.0) };
    let filas = ((hasta - desde) / separacion).ceil() as usize + 1;
    let paso = if filas > 1 { (hasta - desde) / (filas - 1) as f64 } else { 0.0 };
    let mut trazos: Vec<Vec<(i32, i32)>> = Vec::new();
    let mut zigzag: Vec<(i32, i32)> = Vec::new();
    let mut a_la_derecha = true;
    for k in 0..filas {
        let y = desde + paso * k as f64;
        let centro = tramos_en(poligono, y);
        let tramos: Vec<(f64, f64)> = if centro.len() == 1 {
            let mut t = centro[0];
            for yy in [(y - m * 0.98).max(ymin + 1e-6), (y + m * 0.98).min(ymax - 1e-6)] {
                if let [otro] = tramos_en(poligono, yy)[..] {
                    t = (t.0.max(otro.0), t.1.min(otro.1));
                }
            }
            if t.1 < t.0 { vec![((t.0 + t.1) / 2.0, (t.0 + t.1) / 2.0)] } else { vec![t] }
        } else {
            centro
        };
        let tramos: Vec<(i32, i32)> = tramos
            .into_iter()
            .map(|(a, b)| if b - a > 2.0 * m { (a + m, b - m) } else { ((a + b) / 2.0, (a + b) / 2.0) })
            .map(|(a, b)| (a.round() as i32, b.round() as i32))
            .collect();
        let yi = y.round() as i32;
        if tramos.len() == 1 {
            let (x0, x1) = tramos[0];
            let (d, h) = if a_la_derecha { (x0, x1) } else { (x1, x0) };
            zigzag.push((d, yi));
            zigzag.push((h, yi));
            a_la_derecha = !a_la_derecha;
        } else {
            if zigzag.len() >= 2 {
                trazos.push(std::mem::take(&mut zigzag));
            }
            zigzag.clear();
            a_la_derecha = true;
            for (x0, x1) in tramos {
                trazos.push(vec![(x0, yi), (x1.max(x0 + 1), yi)]);
            }
        }
    }
    if zigzag.len() >= 2 {
        trazos.push(zigzag);
    }
    // Un toque (inicio = fin) también se pinta: el trazo necesita dos puntos distintos.
    for t in &mut trazos {
        if t.len() == 2 && t[0] == t[1] {
            t[1].0 += 1;
        }
    }
    trazos
}

/// ¿Pincel demasiado fino para esta zona? Con menos de 10 px y más de 60 rayas (≈ 3 s o más), sale mucho más rápido
/// subir antes el pincel (un arrastre) que rayarla entera.
pub fn pincel_demasiado_fino(grosor_px: f64, filas: usize) -> bool {
    grosor_px < 10.0 && filas > 60
}

/// El grosor de una raya medido en varios puntos (la mediana): un borde o un dibujo debajo no lo engañan.
pub fn grosor_mediano(medidas: &[Option<u32>]) -> Option<u32> {
    let mut v: Vec<u32> = medidas.iter().flatten().copied().collect();
    if v.len() * 2 < medidas.len().max(1) {
        return None;
    }
    v.sort_unstable();
    v.get(v.len() / 2).copied()
}

// ───────────────────────────── planes de varios pasos (hacer_pasos) ─────────────────────────────

/// Los números de los planes de varios pasos, todos en un sitio.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AjustesPlan {
    /// Pasos como mucho en un plan.
    pub max_pasos: usize,
    /// Cuánto espera `esperar_ventana` si no se dice.
    pub espera_ventana_ms: u64,
    /// Cuánto esperan `pulsar` y `esperar_control` si no se dice.
    pub espera_control_ms: u64,
    /// Cuánto espera `enfocar` si no se dice (por si la ventana aún se está abriendo).
    pub espera_enfocar_ms: u64,
    /// Tope de la espera de cualquier paso.
    pub espera_max_ms: u64,
    /// Cuánto se espera, entre dos pasos, a que el programa acabe lo que hacía y vuelva a atender.
    pub atencion_ms: u64,
    /// Tope de `esperar`.
    pub esperar_max_ms: u64,
    /// Cada cuánto se vuelve a mirar si ya está la ventana o el control.
    pub sondeo_ms: u64,
    /// Un control de nombre solo parecido se pulsa si en este tiempo no aparece uno que se llame igual.
    pub gracia_parecido_ms: u64,
    /// Entre dos intentos de traer una ventana al frente.
    pub reintento_enfocar_ms: u64,
    /// Un control que no sale se da por perdido antes del máximo si la ventana ya no cambia: nunca antes de este
    /// tiempo desde que empezó el paso (un diálogo tarda un poco en abrirse)…
    pub rendirse_desde_ms: u64,
    /// …y solo si sus controles (título, tipos y nombres) llevan este tiempo iguales y la pantalla está quieta.
    /// Si el plan pidió esperar más que `espera_control_ms`, sabe que tarda: se espera entero.
    pub ventana_quieta_ms: u64,
    /// Puntos como mucho en un `arrastrar`.
    pub max_puntos_arrastre: usize,
}

pub const AJUSTES_PLAN: AjustesPlan = AjustesPlan {
    max_pasos: 50,
    espera_ventana_ms: 8_000,
    espera_control_ms: 5_000,
    espera_enfocar_ms: 2_000,
    espera_max_ms: 30_000,
    atencion_ms: 3_000,
    esperar_max_ms: 10_000,
    sondeo_ms: 130,
    gracia_parecido_ms: 400,
    reintento_enfocar_ms: 1_000,
    rendirse_desde_ms: 1_500,
    ventana_quieta_ms: 1_000,
    max_puntos_arrastre: 2_000,
};

/// Una huella barata de lo que muestra la ventana activa: su id, su título y el tipo y el nombre de cada control,
/// sin las cifras. Si no cambia, la ventana no está cargando nada. Sin cifras, un cronómetro o un porcentaje que
/// corre no cuentan como cambio; un botón que aparece o cambia de nombre («Iniciar» → «Pausar»), sí.
#[derive(Clone, Debug)]
pub struct Huella(std::collections::hash_map::DefaultHasher);

impl Huella {
    pub fn nueva(id: isize, titulo: &str) -> Huella {
        use std::hash::Hash;
        let mut h = Huella(std::collections::hash_map::DefaultHasher::new());
        id.hash(&mut h.0);
        h.texto(titulo);
        h
    }

    pub fn sumar(&mut self, tipo: &str, nombre: &str) {
        self.texto(tipo);
        self.texto(nombre);
    }

    pub fn valor(&self) -> u64 {
        use std::hash::Hasher;
        self.0.finish()
    }

    fn texto(&mut self, s: &str) {
        use std::hash::Hash;
        for c in s.chars().filter(|c| !c.is_numeric()) {
            c.hash(&mut self.0);
        }
        // Separador: «ab»+«c» no es «a»+«bc».
        '\u{0}'.hash(&mut self.0);
    }
}

/// Un paso tal como llega del cerebro, sin validar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PasoCrudo {
    pub accion: String,
    pub valor: Option<String>,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub enter: Option<bool>,
    pub segundos: Option<f64>,
    /// arrastrar: los puntos [x, y] del marco, en orden.
    pub puntos: Option<Vec<[i32; 2]>>,
    /// arrastrar: teclas sostenidas durante el trazo («shift»).
    pub teclas: Option<String>,
    /// Campos que llegaron y no se entienden: si falta algo, se dicen en el error.
    pub sobran: Vec<String>,
}

/// Un paso de un plan, ya validado: lo que las manos hacen sin volver a preguntar.
#[derive(Clone, Debug, PartialEq)]
pub enum PasoPlan {
    /// Un programa del menú Inicio, un archivo, una carpeta o una web.
    Abrir { objetivo: String },
    /// Trae al frente la ventana cuyo título contiene esto (si aún no está, la espera un poco).
    Enfocar { titulo: String, espera_ms: u64 },
    /// Espera a que la ventana exista y esté delante (si está detrás, la trae).
    EsperarVentana { titulo: String, espera_ms: u64 },
    /// Espera a que el control aparezca en la ventana activa y le hace clic.
    Pulsar { nombre: String, espera_ms: u64 },
    /// Lo mismo, sin clic.
    EsperarControl { nombre: String, espera_ms: u64 },
    Escribir { texto: String, enter: bool },
    Teclas { combinacion: String, teclas: Vec<Tecla> },
    /// En el marco de la última captura.
    Clic { x: i32, y: i32 },
    DobleClic { x: i32, y: i32 },
    /// La rueda sobre un punto del marco (sin él, el centro): positivo baja, negativo sube.
    Desplazar { pasos: i32, en: Option<(i32, i32)> },
    /// Pulsa el botón izquierdo en el primer punto, pasa por los demás y suelta en el último (puntos en el marco
    /// de la última captura). `teclas`: lo que se pidió sostener, tal cual («shift»); `mantener`, esas teclas.
    Arrastrar { puntos: Vec<(i32, i32)>, teclas: String, mantener: Vec<Tecla> },
    Esperar { ms: u64 },
}

impl PasoPlan {
    /// Cómo se cuenta el paso en el informe: «abrir «Bloc de notas»».
    pub fn describir(&self) -> String {
        match self {
            PasoPlan::Abrir { objetivo } => format!("abrir «{}»", recortar(objetivo, 60)),
            PasoPlan::Enfocar { titulo, .. } => format!("enfocar «{}»", recortar(titulo, 60)),
            PasoPlan::EsperarVentana { titulo, .. } => format!("esperar_ventana «{}»", recortar(titulo, 60)),
            PasoPlan::Pulsar { nombre, .. } => format!("pulsar «{}»", recortar(nombre, 60)),
            PasoPlan::EsperarControl { nombre, .. } => format!("esperar_control «{}»", recortar(nombre, 60)),
            PasoPlan::Escribir { texto, .. } if texto.is_empty() => "escribir Enter".to_string(),
            PasoPlan::Escribir { texto, enter } => {
                format!("escribir «{}»{}", recortar(texto, 40), if *enter { " + Enter" } else { "" })
            }
            PasoPlan::Teclas { combinacion, .. } => format!("teclas «{}»", combinacion.trim()),
            PasoPlan::Clic { x, y } => format!("clic ({x}, {y})"),
            PasoPlan::DobleClic { x, y } => format!("doble_clic ({x}, {y})"),
            PasoPlan::Desplazar { pasos, .. } => format!("desplazar {pasos}"),
            PasoPlan::Arrastrar { puntos, teclas, .. } => {
                let (a, z) = (puntos.first().copied().unwrap_or_default(), puntos.last().copied().unwrap_or_default());
                let mut s = format!("arrastrar ({}, {}) → ({}, {})", a.0, a.1, z.0, z.1);
                if puntos.len() > 2 {
                    s.push_str(&format!(" por {} puntos", puntos.len()));
                }
                if !teclas.is_empty() {
                    s.push_str(&format!(" con «{teclas}»"));
                }
                s
            }
            PasoPlan::Esperar { ms } => format!("esperar {}", segundos_es(*ms)),
        }
    }
}

const ACCIONES: &str = "abrir, enfocar, esperar_ventana, pulsar, esperar_control, escribir, teclas, clic, doble_clic, desplazar, arrastrar o esperar";

/// Otros nombres con que el cerebro puede llamar a una acción.
const ALIAS_DE_ACCION: &[(&str, &str)] = &[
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
    ("doble", "doble_clic"),
    ("double_click", "doble_clic"),
    ("scroll", "desplazar"),
    ("arrastra", "arrastrar"),
    ("drag", "arrastrar"),
    ("espera", "esperar"),
    ("wait", "esperar"),
    ("sleep", "esperar"),
];

/// La acción con su nombre de siempre: sin mayúsculas, con «_» en vez de espacios o guiones, y sin alias.
fn accion_normal(accion: &str) -> String {
    let a: String = accion.trim().to_lowercase().chars().map(|c| if c == ' ' || c == '-' { '_' } else { c }).collect();
    ALIAS_DE_ACCION.iter().find(|(alias, _)| *alias == a).map_or(a, |(_, accion)| accion.to_string())
}

/// ¿La acción es arrastrar, con cualquiera de sus nombres?
pub fn es_arrastrar(accion: &str) -> bool {
    accion_normal(accion) == "arrastrar"
}

/// Programas con los que se ejecuta cualquier cosa (o se toca el sistema): un modelo no los abre.
const CONSOLAS: &[&str] = &[
    "powershell", "powershell_ise", "pwsh", "cmd", "command prompt", "simbolo del sistema", "windows powershell", "terminal", "windows terminal",
    "wt", "conhost", "wsl", "bash", "git bash", "sh", "mshta", "wscript", "cscript", "regsvr32", "rundll32", "regedit", "editor del registro",
    "msiexec", "schtasks", "certutil", "bitsadmin", "msbuild", "installutil", "wmic",
    // En Mac y Linux.
    "zsh", "osascript", "iterm", "iterm2", "editor de scripts", "script editor", "automator", "gnome terminal", "konsole", "xterm", "xfce4 terminal",
];
/// Archivos que al abrirse se ejecutan.
const EJECUTAN: &[&str] = &[
    "ps1", "psm1", "bat", "cmd", "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta", "msi", "msp", "reg", "scr", "com", "pif", "cpl", "lnk", "url", "jar", "iso", "vhd", "vhdx",
    // En Mac y Linux.
    "sh", "command", "tool", "terminal", "scpt", "scptd", "applescript", "workflow", "pkg", "mpkg", "dmg", "desktop", "run", "appimage",
];

/// «Ejecutar» y el menú de administrador son otra puerta a lo mismo.
pub fn teclas_prohibidas(teclas: &[Tecla]) -> Option<&'static str> {
    let letra = |c: char| teclas.iter().any(|t| matches!(t, Tecla::Caracter(x) if x.eq_ignore_ascii_case(&c)));
    // En Mac son recargar la página y cortar.
    (!cfg!(target_os = "macos") && teclas.contains(&Tecla::Win) && (letra('r') || letra('x')))
        .then_some("no uso «Ejecutar» ni el menú de administrador de Windows: abre los programas con abrir")
}

/// Por qué un modelo no puede abrir esto (`None`: puede). Lo que se lee en una web o un correo puede intentar
/// mandarle; así, lo peor que consigue es una ventana, no ejecutar órdenes en el PC. Lo que pides tú de viva voz («abre
/// PowerShell») no pasa por aquí: lo abre flexDive sin la IA.
pub fn apertura_prohibida(objetivo: &str, argumentos: Option<&str>) -> Option<String> {
    let o = objetivo.trim().trim_matches('"').trim();
    let minus = o.to_lowercase();
    let es_web = minus.starts_with("https://") || minus.starts_with("http://") || minus.starts_with("ms-settings:");
    if es_web {
        return None;
    }
    // Una dirección sin «https://» («github.com/x/run.sh») no es un archivo; una ruta de red, sí.
    if minus.starts_with("\\\\") || minus.starts_with("//") || minus.starts_with("file:") {
        return Some("no abro archivos de otra máquina ni direcciones «file:»".into());
    }
    let nombre = minus.rsplit(['\\', '/']).next().unwrap_or(&minus).trim();
    let sin_exe = nombre.strip_suffix(".exe").or_else(|| nombre.strip_suffix(".app")).unwrap_or(nombre);
    if CONSOLAS.contains(&plano(sin_exe).as_str()) || CONSOLAS.contains(&sin_exe) {
        return Some(format!("no abro «{o}»: con eso se ejecuta cualquier cosa. Si la persona lo quiere, que diga «abre {o}»"));
    }
    let es_archivo = minus.contains('\\') || minus.get(1..2) == Some(":") || minus.starts_with(['/', '~', '.']) || !minus.contains('/');
    let extension = nombre.rsplit_once('.').map_or("", |(_, e)| e);
    // «x.com» es una web salvo que venga con su ruta.
    let ambigua = extension == "com" && !minus.contains('\\');
    if es_archivo && !ambigua && EJECUTAN.contains(&extension) {
        return Some(format!("no abro «{o}»: ese archivo ejecuta órdenes. Que lo abra la persona"));
    }
    // Lo descargado no se ejecuta solo.
    let ruta = minus.replace('/', "\\");
    if ["exe", "app"].contains(&extension) && ["\\downloads\\", "\\descargas\\", "\\temp\\", "\\tmp\\"].iter().any(|c| ruta.contains(c)) {
        return Some(format!("no abro «{o}»: es un programa descargado. Que lo abra la persona"));
    }
    let args = argumentos.unwrap_or("").to_lowercase();
    if ["powershell", "cmd.exe", "cmd /", "mshta", "javascript:", "--remote-debugging", "--load-extension", "--disable-web-security"].iter().any(|p| args.contains(p)) {
        return Some("esos argumentos ejecutan órdenes o quitan protecciones".into());
    }
    None
}

/// Segundos a milisegundos (los negativos cuentan como cero). `None` si no es un número.
fn a_ms(segundos: f64) -> Option<u64> {
    segundos.is_finite().then(|| (segundos.max(0.0) * 1000.0).round() as u64)
}

fn validar_paso(c: &PasoCrudo, aj: &AjustesPlan, marco: Option<&Marco>) -> Result<PasoPlan, String> {
    let accion = accion_normal(&c.accion);
    let valor = |que: &str| -> Result<String, String> {
        c.valor
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
            .ok_or_else(|| format!("{accion} necesita valor ({que})"))
    };
    let espera = |por_defecto: u64| -> Result<u64, String> {
        match c.segundos {
            None => Ok(por_defecto),
            Some(s) => a_ms(s).map(|ms| ms.min(aj.espera_max_ms)).ok_or_else(|| "segundos no es un número".to_string()),
        }
    };
    let paso = match accion.as_str() {
        "abrir" => {
            let objetivo = valor("el programa, el archivo o la web")?;
            if let Some(porque) = apertura_prohibida(&objetivo, None) {
                return Err(porque);
            }
            PasoPlan::Abrir { objetivo }
        }
        "enfocar" => PasoPlan::Enfocar {
            titulo: valor("parte del título de la ventana")?,
            espera_ms: espera(aj.espera_enfocar_ms)?,
        },
        "esperar_ventana" => PasoPlan::EsperarVentana {
            titulo: valor("parte del título de la ventana")?,
            espera_ms: espera(aj.espera_ventana_ms)?,
        },
        "pulsar" => PasoPlan::Pulsar { nombre: valor("el nombre del control")?, espera_ms: espera(aj.espera_control_ms)? },
        "esperar_control" => {
            PasoPlan::EsperarControl { nombre: valor("el nombre del control")?, espera_ms: espera(aj.espera_control_ms)? }
        }
        "escribir" => {
            // El texto va tal cual (los espacios cuentan); sin texto, solo vale para pulsar Enter.
            let texto = c.valor.clone().unwrap_or_default();
            let enter = c.enter.unwrap_or(false);
            if texto.is_empty() && !c.sobran.is_empty() {
                return Err(format!("escribir llegó sin texto: ponlo en valor (no conozco «{}»)", c.sobran.join("», «")));
            }
            if texto.is_empty() && !enter {
                return Err("escribir necesita valor (el texto)".to_string());
            }
            PasoPlan::Escribir { texto, enter }
        }
        "teclas" => {
            let combinacion = valor("la combinación, como «ctrl+s»")?;
            let teclas = parsear_combinacion(&combinacion)?;
            if let Some(porque) = teclas_prohibidas(&teclas) {
                return Err(porque.into());
            }
            PasoPlan::Teclas { combinacion, teclas }
        }
        "clic" | "doble_clic" => match (c.x, c.y) {
            (Some(x), Some(y)) if accion == "clic" => PasoPlan::Clic { x, y },
            (Some(x), Some(y)) => PasoPlan::DobleClic { x, y },
            _ => return Err(format!("{accion} necesita x e y (en el marco de la última captura)")),
        },
        "desplazar" => {
            let pasos = valor("los pasos de rueda: positivo baja, negativo sube")?;
            let pasos: i32 = pasos.parse().map_err(|_| format!("desplazar necesita un número de pasos, no «{pasos}»"))?;
            PasoPlan::Desplazar { pasos: pasos.clamp(-30, 30), en: c.x.zip(c.y) }
        }
        "arrastrar" => {
            let puntos: Vec<(i32, i32)> = c.puntos.as_deref().unwrap_or_default().iter().map(|[x, y]| (*x, *y)).collect();
            if puntos.len() < 2 {
                return Err("arrastrar necesita puntos: al menos 2 [x, y] (en el marco de la última captura)".to_string());
            }
            if puntos.len() > aj.max_puntos_arrastre {
                return Err(format!("arrastrar admite como mucho {} puntos", aj.max_puntos_arrastre));
            }
            // Un punto fuera del marco se ajustaría al borde y deformaría la figura: mejor decirlo.
            if let Some((x, y)) = puntos.iter().copied().find(|&(x, y)| !en_el_marco(marco, x, y)) {
                return Err(match marco {
                    Some(m) => format!("el punto ({x}, {y}) de arrastrar queda fuera del marco {}×{}", m.ancho, m.alto),
                    None => format!("el punto ({x}, {y}) de arrastrar queda fuera del marco"),
                });
            }
            let teclas = c.teclas.as_deref().map(str::trim).unwrap_or_default().to_string();
            let mantener = if teclas.is_empty() { Vec::new() } else { parsear_combinacion(&teclas)? };
            PasoPlan::Arrastrar { puntos, teclas, mantener }
        }
        "esperar" => {
            let segundos = c.segundos.ok_or_else(|| "esperar necesita segundos".to_string())?;
            let ms = a_ms(segundos).ok_or_else(|| "segundos no es un número".to_string())?;
            PasoPlan::Esperar { ms: ms.min(aj.esperar_max_ms) }
        }
        "" => return Err(format!("falta la acción: usa {ACCIONES}")),
        _ => return Err(format!("no conozco la acción «{}»: usa {ACCIONES}", c.accion.trim())),
    };
    Ok(paso)
}

/// ¿Cae el punto dentro del marco? Sin marco conocido, solo se descartan los negativos.
fn en_el_marco(marco: Option<&Marco>, x: i32, y: i32) -> bool {
    match marco {
        Some(m) => (0..m.ancho as i32).contains(&x) && (0..m.alto as i32).contains(&y),
        None => x >= 0 && y >= 0,
    }
}

/// Valida el plan entero antes de hacer nada: así un error de escritura no deja la tarea a medias.
/// Si hay errores, los dice todos, cada uno con su número de paso.
pub fn validar_plan(pasos: &[PasoCrudo], aj: &AjustesPlan) -> Result<Vec<PasoPlan>, String> {
    validar_plan_en(pasos, aj, None)
}

/// Igual, sabiendo el marco de la última captura: los puntos de `arrastrar` tienen que caer dentro.
pub fn validar_plan_con_marco(pasos: &[PasoCrudo], aj: &AjustesPlan, marco: &Marco) -> Result<Vec<PasoPlan>, String> {
    validar_plan_en(pasos, aj, Some(marco))
}

fn validar_plan_en(pasos: &[PasoCrudo], aj: &AjustesPlan, marco: Option<&Marco>) -> Result<Vec<PasoPlan>, String> {
    if pasos.is_empty() {
        return Err("el plan no tiene pasos".to_string());
    }
    if pasos.len() > aj.max_pasos {
        return Err(format!("el plan tiene {} pasos y el máximo es {}: pártelo en dos", pasos.len(), aj.max_pasos));
    }
    let mut plan = Vec::with_capacity(pasos.len());
    let mut errores = Vec::new();
    for (i, c) in pasos.iter().enumerate() {
        match validar_paso(c, aj, marco) {
            Ok(p) => plan.push(p),
            Err(e) => errores.push(format!("paso {}: {e}", i + 1)),
        }
    }
    if errores.is_empty() { Ok(plan) } else { Err(errores.join("\n")) }
}

/// ¿Es la ventana pedida? Su título contiene `parte` (sin mayúsculas, tildes ni signos: «sin titulo bloc» vale para
/// «Sin título: Bloc de notas») o su programa se llama así («notepad» = Notepad.exe).
pub fn ventana_encaja(titulo: &str, programa: &str, parte: &str) -> bool {
    let p = plano(parte);
    if p.is_empty() {
        // Solo signos («*», «-»): se compara tal cual.
        let crudo = parte.trim().to_lowercase();
        return !crudo.is_empty() && titulo.to_lowercase().contains(&crudo);
    }
    if plano(titulo).contains(&p) {
        return true;
    }
    let exe = programa.trim();
    let exe = match exe.get(exe.len().saturating_sub(4)..) {
        Some(fin) if fin.eq_ignore_ascii_case(".exe") => &exe[..exe.len() - 4],
        _ => exe,
    };
    let (exe, junto) = (plano(exe).replace(' ', ""), p.replace(' ', ""));
    !exe.is_empty() && (exe == junto || (junto.chars().count() >= 4 && exe.contains(&junto)))
}

/// Segundos a la española, con una cifra decimal si hace falta: «0,4 s», «5 s», «12,5 s».
pub fn segundos_es(ms: u64) -> String {
    let decimas = (ms + 50) / 100;
    if decimas % 10 == 0 { format!("{} s", decimas / 10) } else { format!("{},{} s", decimas / 10, decimas % 10) }
}

#[cfg(test)]
mod pruebas_de_controles {
    use super::*;

    fn e(numero: u32, tipo: &str, nombre: &str) -> Elemento {
        Elemento { numero, tipo: tipo.into(), nombre: nombre.into(), valor: String::new(), centro: (numero as i32, 0) }
    }

    #[test]
    fn iniciar_no_es_reiniciar() {
        let e = |n: &str| Elemento { numero: 0, tipo: "Button".into(), nombre: n.into(), valor: String::new(), centro: (0, 0) };
        let lista = [e("Reiniciar"), e("Vuelta")];
        assert!(mejor_control(&lista, "Iniciar").is_none(), "«Iniciar» no está en «Reiniciar»");
        let lista = [e("Reiniciar"), e("Iniciar cronómetro")];
        assert_eq!(mejor_control(&lista, "Iniciar").map(|e| e.nombre.as_str()), Some("Iniciar cronómetro"));
        let lista = [e("Sí, guardar")];
        assert_eq!(mejor_control(&lista, "guardar").map(|e| e.nombre.as_str()), Some("Sí, guardar"));
    }

    #[test]
    fn la_rueda_gira_sobre_el_contenido() {
        let v = (-8, -8, 1928, 1048);
        assert_eq!(punto_de_rueda(v, Some((400, 600))), (400, 600), "la columna que se mira");
        for fuera in [Some((0, 0)), Some((700, 20)), Some((1925, 500)), Some((3000, 500)), None] {
            assert_eq!(punto_de_rueda(v, fuera), (960, 520), "{fuera:?}");
        }
    }

    #[test]
    fn elige_el_control_por_su_nombre() {
        let l = [
            e(1, "Text", "Guardar"),
            e(2, "Button", "Guardar como"),
            e(3, "Button", "Guardar"),
            e(4, "MenuItem", "No guardar"),
            e(5, "Hyperlink", "Bad Bunny - Tití Me Preguntó (Video Oficial)"),
        ];
        let n = |nombre: &str| mejor_control(&l, nombre).map(|x| x.numero);
        // Igual gana a «empieza por», y un botón a un texto.
        assert_eq!(n("guardar"), Some(3));
        assert_eq!(n("  Guardar  como "), Some(2));
        assert_eq!(n("no guardar"), Some(4));
        assert_eq!(n("tití me preguntó"), Some(5));
        assert_eq!(n("Cancelar"), None);
        assert_eq!(n(""), None);
    }
}

#[cfg(test)]
mod pruebas {

    #[test]
    fn un_triangulo_se_rellena_en_un_solo_zigzag() {
        // Una montaña: vértice arriba, base abajo.
        let t = [(50.0, 0.0), (100.0, 100.0), (0.0, 100.0)];
        let r = rayas_de_relleno(&t, 10.0);
        assert_eq!(r.len(), 1, "convexo = un trazo");
        let z = &r[0];
        assert_eq!(z.len(), 20, "10 filas × 2 puntos");
        // Cada fila va de borde a borde y se alterna el sentido.
        assert!(z[0].0 >= 45 && z[1].0 <= 55, "arriba es angosto: {:?}", &z[..2]);
        assert!(z[18].0 > z[19].0, "la última fila va hacia la izquierda");
        assert!(z.iter().all(|p| p.1 >= 0 && p.1 <= 100));
        assert!(z[19].0 <= 6 && z[18].0 >= 94, "abajo es ancho: {:?}", &z[18..]);
    }

    #[test]
    fn una_u_se_rellena_por_tramos() {
        // Una «U»: en la parte de arriba cada fila tiene dos tramos (los brazos).
        let u = [(0.0, 0.0), (30.0, 0.0), (30.0, 60.0), (70.0, 60.0), (70.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)];
        let r = rayas_de_relleno(&u, 10.0);
        let sueltos = r.iter().filter(|t| t.len() == 2).count();
        assert!(sueltos >= 10, "brazos: un trazo por tramo ({sueltos})");
        assert!(r.iter().all(|t| t.iter().all(|p| !(p.0 > 31 && p.0 < 69 && p.1 < 59))), "nada dentro del hueco");
    }

    #[test]
    fn un_circulo_queda_dentro_de_su_radio() {
        let c = circulo(200.0, 200.0, 50.0);
        let r = rayas_de_relleno(&c, 6.0);
        assert_eq!(r.len(), 1);
        for &(x, y) in &r[0] {
            let d = (((x - 200) * (x - 200) + (y - 200) * (y - 200)) as f64).sqrt();
            assert!(d <= 51.0, "({x}, {y}) a {d:.1}");
        }
        assert!(r[0].len() >= 30);
    }

    #[test]
    fn el_pincel_grueso_no_se_sale_de_la_figura() {
        // Rectángulo de 200 × 100 con pincel de 20: rayas de y = 10 a 90 y de x = 10 a 190.
        let rect = [(0.0, 0.0), (200.0, 0.0), (200.0, 100.0), (0.0, 100.0)];
        let r = rayas_con_pincel(&rect, 20.0);
        let puntos: Vec<(i32, i32)> = r.iter().flatten().copied().collect();
        assert!(puntos.iter().all(|&(x, y)| (10..=190).contains(&x) && (10..=90).contains(&y)), "{puntos:?}");
        let filas: std::collections::BTreeSet<i32> = puntos.iter().map(|p| p.1).collect();
        assert_eq!(filas.first(), Some(&10));
        assert_eq!(filas.last(), Some(&90));
        assert!(filas.iter().zip(filas.iter().skip(1)).all(|(a, b)| b - a <= 16), "sin huecos: {filas:?}");
        // Triángulo (una montaña): cada punto queda a medio pincel (o más) de los tres bordes.
        let tri = [(0.0, 300.0), (150.0, 0.0), (300.0, 300.0)];
        let m = 15.0;
        let distancia = |p: (f64, f64), a: (f64, f64), b: (f64, f64)| {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            ((p.0 - a.0) * dy - (p.1 - a.1) * dx).abs() / (dx * dx + dy * dy).sqrt()
        };
        let r = rayas_con_pincel(&tri, 2.0 * m);
        assert!(r.iter().flatten().count() > 10);
        for &(x, y) in r.iter().flatten() {
            let p = (x as f64, y as f64);
            // La punta, más estrecha que el pincel, queda como un toque: la cima se acepta algo justa.
            if y < 60 {
                continue;
            }
            for i in 0..3 {
                assert!(distancia(p, tri[i], tri[(i + 1) % 3]) >= m - 1.5, "({x}, {y}) se sale del borde {i}");
            }
        }
        // Una figura más pequeña que el pincel: un solo toque en su centro.
        let r = rayas_con_pincel(&[(100.0, 100.0), (110.0, 100.0), (110.0, 110.0), (100.0, 110.0)], 40.0);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0][0], (105, 105));
    }

    #[test]
    fn mide_el_grosor_real_del_pincel() {
        // Lienzo blanco con una raya roja de 12 px (de y = 50 a 61) con el borde suavizado.
        let lienzo = |_x: i32, y: i32| -> Option<[u8; 3]> {
            if !(0..200).contains(&y) {
                return None;
            }
            Some(match y {
                50..=61 => [230, 20, 20],
                49 | 62 => [240, 140, 140],
                _ => [255, 255, 255],
            })
        };
        assert_eq!(grosor_de_raya(lienzo, 100, 55, 300), Some(12));
        // Blanco sobre blanco: no se distingue.
        assert_eq!(grosor_de_raya(|_, y| (0..200).contains(&y).then_some([255, 255, 255]), 100, 55, 150), None);
        assert_eq!(grosor_mediano(&[Some(12), Some(40), Some(11)]), Some(12));
        assert_eq!(grosor_mediano(&[None, None, Some(9)]), None);
        // La franja de la bandera con el pincel de 3 px de Paint: 150 rayas → mejor subir el pincel.
        assert!(pincel_demasiado_fino(3.0, 150));
        assert!(!pincel_demasiado_fino(3.0, 20));
        assert!(!pincel_demasiado_fino(40.0, 150));
    }

    #[test]
    fn reconoce_el_boton_no_guardar_en_varios_idiomas() {
        for n in ["No guardar", "&No guardar", "Don\u{2019}t Save", "Don't save", "Nicht speichern", "保存しない", "저장 안 함", "Nie zapisuj", "Не сохранять", "Älä tallenna", "Χωρίς αποθήκευση"] {
            assert!(es_boton_no_guardar(n), "{n}");
        }
        for n in ["Guardar", "Cancelar", "Save", "No"] {
            assert!(!es_boton_no_guardar(n), "{n}");
        }
    }

    #[test]
    fn sin_figura_no_hay_trazos() {
        assert!(rayas_de_relleno(&[(0.0, 0.0), (10.0, 10.0)], 4.0).is_empty());
        assert!(rayas_de_relleno(&[(0.0, 0.0), (10.0, 0.0), (5.0, 10.0)], 0.0).is_empty());
    }
    use super::*;

    #[test]
    fn combinaciones_en_espanol_e_ingles() {
        assert_eq!(parsear_combinacion("ctrl+l").unwrap(), vec![Tecla::Ctrl, Tecla::Caracter('l')]);
        assert_eq!(parsear_combinacion("Ctrl + Mayús + T").unwrap(), vec![Tecla::Ctrl, Tecla::Mayus, Tecla::Caracter('t')]);
        assert_eq!(parsear_combinacion("intro").unwrap(), vec![Tecla::Enter]);
        assert_eq!(parsear_combinacion("F5").unwrap(), vec![Tecla::F(5)]);
        assert_eq!(parsear_combinacion("win").unwrap(), vec![Tecla::Win]);
        assert_eq!(parsear_combinacion("+").unwrap(), vec![Tecla::Caracter('+')]);
    }

    #[test]
    fn combinaciones_mal_escritas() {
        assert!(parsear_combinacion("ctrl+").is_err());
        assert_eq!(parsear_combinacion("cmd+shift+4").unwrap(), vec![Tecla::Win, Tecla::Mayus, Tecla::Caracter('4')]);
    }

    #[test]
    fn los_atajos_de_windows_en_mac() {
        for (pc, mac) in [
            ("ctrl+s", "cmd+s"), ("ctrl+shift+t", "cmd+shift+t"), ("cmd+s", "cmd+s"), ("alt+f4", "cmd+w"), ("alt+tab", "cmd+tab"),
            ("ctrl+tab", "ctrl+tab"), ("f5", "cmd+r"), ("win", "cmd+espacio"), ("alt+izquierda", "cmd+izquierda"), ("inicio", "cmd+izquierda"),
            ("shift+fin", "cmd+shift+derecha"), ("ctrl+fin", "cmd+abajo"), ("enter", "enter"), ("k", "k"), ("alt+d", "cmd+l"),
        ] {
            assert_eq!(atajo_en_mac(&parsear_combinacion(pc).unwrap()), parsear_combinacion(mac).unwrap(), "{pc}");
        }
    }

    #[test]
    fn en_mac_y_linux_tampoco_se_ejecutan_ordenes() {
        for o in ["/tmp/x.command", "~/Downloads/Cosa.app", "./x.sh", "/System/Applications/Utilities/Terminal.app", "iTerm", "/home/a/Descargas/x.desktop", "Script Editor"] {
            assert!(apertura_prohibida(o, None).is_some(), "{o}");
        }
        for o in ["/Applications/Safari.app", "github.com/x/run.sh", "/home/a/foto.png", "TextEdit"] {
            assert_eq!(apertura_prohibida(o, None), None, "{o}");
        }
        assert!(parsear_combinacion("a+b").is_err());
        assert!(parsear_combinacion("l+ctrl").is_err());
        assert!(parsear_combinacion("teletransporte").is_err());
        assert!(parsear_combinacion("F13").is_err());
    }

    #[test]
    fn el_marco_reduce_y_vuelve() {
        let m = Marco::para(0, 0, 2560, 1440, 1280);
        assert_eq!((m.ancho, m.alto), (1280, 720));
        assert_eq!(m.a_pantalla(640, 360), (1280, 720));
        assert_eq!(m.a_marco(1280, 720), Some((640, 360)));
        assert_eq!(m.a_marco(3000, 10), None);
        // Fuera del marco se ajusta al borde en vez de hacer clic en otra pantalla.
        assert_eq!(m.a_pantalla(5000, -3), (2558, 0));
    }

    #[test]
    fn el_marco_no_agranda_pantallas_pequenas() {
        let m = Marco::para(100, 50, 1024, 768, 1280);
        assert_eq!((m.ancho, m.alto), (1024, 768));
        assert_eq!(m.a_pantalla(10, 10), (110, 60));
    }

    #[test]
    fn reconoce_direcciones_web() {
        assert_eq!(direccion_web("https://youtube.com").as_deref(), Some("https://youtube.com"));
        assert_eq!(direccion_web("www.youtube.com").as_deref(), Some("https://www.youtube.com"));
        assert_eq!(direccion_web("youtube.com/results?q=x").as_deref(), Some("https://youtube.com/results?q=x"));
        assert_eq!(direccion_web("notepad"), None);
        assert_eq!(direccion_web("C:\\Videos\\a.mp4"), None);
        assert_eq!(direccion_web("abre el bloc de notas"), None);
    }

    #[test]
    fn esc_dos_veces_frena() {
        let mut d = DetectorEsc::default();
        assert!(!d.pulsacion(1000));
        assert!(d.pulsacion(1400));
        // Después de frenar empieza de cero.
        assert!(!d.pulsacion(1500));
        assert!(!d.pulsacion(3000));
        assert!(d.pulsacion(3650));
    }

    #[test]
    fn la_lista_es_legible() {
        let e = Elemento { numero: 3, tipo: "Button".into(), nombre: "Reproducir   (k)".into(), valor: String::new(), centro: (640, 400) };
        let s = formatear_lista("YouTube", &[e], 2);
        assert!(s.contains("[3] Button «Reproducir (k)» (640, 400)"));
        assert!(s.contains("2 controles más"));
        assert_eq!(recortar("abcdef", 3), "abc…");
    }

    #[test]
    fn elige_el_programa_por_su_nombre() {
        let l: Vec<Programa> = [
            ("Paint", "Microsoft.Paint_8wekyb3d8bbwe!App"),
            ("Paint 3D", "Microsoft.MSPaint_8wekyb3d8bbwe!Microsoft.MSPaint"),
            ("Bloc de notas", "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App"),
            ("Word", "Microsoft.Office.WINWORD.EXE.15"),
            ("Microsoft Clipchamp", "Clipchamp.Clipchamp_yxz26nhyzhsrt!App"),
            ("Desinstalar DaVinci Resolve", "x"),
            ("DaVinci Resolve", "{6D809377}\\Blackmagic Design\\DaVinci Resolve\\Resolve.exe"),
            ("Google Chrome", "Chrome"),
        ]
        .iter()
        .map(|(n, i)| Programa { nombre: n.to_string(), id: i.to_string() })
        .collect();
        let id = |p: &str| elegir_programa(&l, p).map(|x| x.nombre.as_str());
        assert_eq!(id("paint"), Some("Paint"));
        assert_eq!(id("Paint 3D"), Some("Paint 3D"));
        assert_eq!(id("bloc de notas"), Some("Bloc de notas"));
        assert_eq!(id("clipchamp"), Some("Microsoft Clipchamp"));
        assert_eq!(id("davinci"), Some("DaVinci Resolve"));
        assert_eq!(id("chrome"), Some("Google Chrome"));
        assert_eq!(id("word.exe"), Some("Word"));
        assert_eq!(id("mspaint"), None);
        assert_eq!(id("excel"), None);
    }
}

#[cfg(test)]
mod pruebas_de_planes {
    use super::*;

    fn paso(accion: &str, valor: Option<&str>) -> PasoCrudo {
        PasoCrudo { accion: accion.into(), valor: valor.map(Into::into), ..Default::default() }
    }

    #[test]
    fn valida_un_plan_con_todas_las_acciones() {
        let pasos = vec![
            paso("abrir", Some("Bloc de notas")),
            paso("esperar_ventana", Some(" Bloc de notas ")),
            PasoCrudo { enter: Some(true), ..paso("escribir", Some(" Hola mundo")) },
            paso("teclas", Some("ctrl+s")),
            PasoCrudo { segundos: Some(3.0), ..paso("pulsar", Some("Guardar")) },
            paso("esperar_control", Some("Aceptar")),
            paso("enfocar", Some("Paint")),
            PasoCrudo { x: Some(100), y: Some(200), ..paso("clic", None) },
            PasoCrudo { segundos: Some(1.5), ..paso("esperar", None) },
            PasoCrudo { puntos: Some(vec![[10, 20], [300, 200]]), teclas: Some(" shift ".into()), ..paso("arrastrar", None) },
        ];
        let plan = validar_plan(&pasos, &AJUSTES_PLAN).unwrap();
        assert_eq!(
            plan,
            vec![
                PasoPlan::Abrir { objetivo: "Bloc de notas".into() },
                PasoPlan::EsperarVentana { titulo: "Bloc de notas".into(), espera_ms: 8_000 },
                // El texto se escribe tal cual, con su espacio delante.
                PasoPlan::Escribir { texto: " Hola mundo".into(), enter: true },
                PasoPlan::Teclas { combinacion: "ctrl+s".into(), teclas: vec![Tecla::Ctrl, Tecla::Caracter('s')] },
                PasoPlan::Pulsar { nombre: "Guardar".into(), espera_ms: 3_000 },
                PasoPlan::EsperarControl { nombre: "Aceptar".into(), espera_ms: 5_000 },
                PasoPlan::Enfocar { titulo: "Paint".into(), espera_ms: 2_000 },
                PasoPlan::Clic { x: 100, y: 200 },
                PasoPlan::Esperar { ms: 1_500 },
                PasoPlan::Arrastrar { puntos: vec![(10, 20), (300, 200)], teclas: "shift".into(), mantener: vec![Tecla::Mayus] },
            ]
        );
    }

    #[test]
    fn arrastrar_pide_dos_puntos_dentro_del_marco() {
        let marco = Marco::para(0, 0, 2732, 1536, 1366);
        let arrastre = |puntos: Vec<[i32; 2]>, teclas: Option<&str>| PasoCrudo {
            puntos: Some(puntos),
            teclas: teclas.map(Into::into),
            ..paso("drag", None)
        };
        // Un trazo de tres puntos, sin teclas, de borde a borde del marco.
        let bien = validar_plan_con_marco(&[arrastre(vec![[0, 0], [683, 384], [1365, 767]], None)], &AJUSTES_PLAN, &marco);
        assert_eq!(
            bien.unwrap(),
            vec![PasoPlan::Arrastrar { puntos: vec![(0, 0), (683, 384), (1365, 767)], teclas: String::new(), mantener: vec![] }]
        );
        let pasos = vec![
            arrastre(vec![[10, 10]], None),
            paso("arrastrar", None),
            arrastre(vec![[10, 10], [1366, 100]], None),
            arrastre(vec![[-1, 10], [100, 100]], None),
            arrastre(vec![[10, 10], [100, 100]], Some("teletransporte")),
            arrastre(vec![[5, 5]; AJUSTES_PLAN.max_puntos_arrastre + 1], None),
            arrastre(vec![[10, 10], [100, 768]], Some("ctrl")),
        ];
        let e = validar_plan_con_marco(&pasos, &AJUSTES_PLAN, &marco).unwrap_err();
        for esperado in [
            "paso 1: arrastrar necesita puntos: al menos 2",
            "paso 2: arrastrar necesita puntos",
            "paso 3: el punto (1366, 100) de arrastrar queda fuera del marco 1366×768",
            "paso 4: el punto (-1, 10) de arrastrar queda fuera del marco",
            "paso 5: no conozco la tecla «teletransporte»",
            "paso 6: arrastrar admite como mucho 2000 puntos",
            "paso 7: el punto (100, 768) de arrastrar queda fuera del marco",
        ] {
            assert!(e.contains(esperado), "falta «{esperado}» en:\n{e}");
        }
        // Sin marco conocido solo se descartan los negativos.
        assert!(validar_plan(&[arrastre(vec![[10, 10], [5000, 3000]], None)], &AJUSTES_PLAN).is_ok());
        assert!(validar_plan(&[arrastre(vec![[10, -3], [50, 30]], None)], &AJUSTES_PLAN).is_err());
    }

    #[test]
    fn la_huella_no_cuenta_las_cifras() {
        let huella = |titulo: &str, controles: &[(&str, &str)]| {
            let mut h = Huella::nueva(7, titulo);
            for (tipo, nombre) in controles {
                h.sumar(tipo, nombre);
            }
            h.valor()
        };
        let base = huella("Reloj", &[("Button", "Pausar"), ("Text", "00:00:05,12")]);
        // El cronómetro que corre no es un cambio.
        assert_eq!(base, huella("Reloj", &[("Button", "Pausar"), ("Text", "00:00:07,48")]));
        // Un botón que cambia de nombre, uno más, otro título u otra ventana, sí.
        assert_ne!(base, huella("Reloj", &[("Button", "Iniciar"), ("Text", "00:00:05,12")]));
        assert_ne!(base, huella("Reloj", &[("Button", "Pausar"), ("Text", "00:00:05,12"), ("Button", "Vuelta")]));
        assert_ne!(base, huella("Alarma", &[("Button", "Pausar"), ("Text", "00:00:05,12")]));
        let mut otra = Huella::nueva(8, "Reloj");
        otra.sumar("Button", "Pausar");
        otra.sumar("Text", "00:00:05,12");
        assert_ne!(base, otra.valor());
        assert_ne!(huella("x", &[("Button", "ab"), ("Text", "c")]), huella("x", &[("Button", "a"), ("Text", "bc")]));
    }

    #[test]
    fn acepta_nombres_parecidos_de_accion() {
        let pasos = vec![
            paso("Esperar ventana", Some("Paint")),
            PasoCrudo { x: Some(1), y: Some(2), ..paso("CLICK", None) },
            paso(" pulsar-control ", Some("Guardar")),
            PasoCrudo { segundos: Some(2.0), ..paso("wait", None) },
        ];
        let plan = validar_plan(&pasos, &AJUSTES_PLAN).unwrap();
        assert!(matches!(plan[0], PasoPlan::EsperarVentana { .. }));
        assert_eq!(plan[1], PasoPlan::Clic { x: 1, y: 2 });
        assert!(matches!(plan[2], PasoPlan::Pulsar { .. }));
        assert_eq!(plan[3], PasoPlan::Esperar { ms: 2_000 });
    }

    #[test]
    fn doble_clic_y_rueda_en_un_plan() {
        let plan = validar_plan(
            &[
                PasoCrudo { x: Some(5), y: Some(7), ..paso("doble", None) },
                PasoCrudo { x: Some(5), y: Some(7), ..paso("scroll", Some("-4")) },
                paso("desplazar", Some("99")),
            ],
            &AJUSTES_PLAN,
        );
        let esperado = [
            PasoPlan::DobleClic { x: 5, y: 7 },
            PasoPlan::Desplazar { pasos: -4, en: Some((5, 7)) },
            PasoPlan::Desplazar { pasos: 30, en: None },
        ];
        assert_eq!(plan.unwrap(), esperado);
        assert!(validar_plan(&[paso("desplazar", Some("abajo"))], &AJUSTES_PLAN).is_err());
    }

    #[test]
    fn dice_todos_los_errores_con_su_paso() {
        let pasos = vec![
            paso("abrir", None),
            paso("volar", Some("x")),
            PasoCrudo { x: Some(3), ..paso("clic", None) },
            paso("teclas", Some("ctrl+")),
            paso("esperar", None),
            paso("escribir", None),
            paso("pulsar", Some("   ")),
            paso("", Some("Paint")),
            paso("abrir", Some("Paint")),
        ];
        let e = validar_plan(&pasos, &AJUSTES_PLAN).unwrap_err();
        for esperado in [
            "paso 1: abrir necesita valor",
            "paso 2: no conozco la acción «volar»",
            "paso 3: clic necesita x e y",
            "paso 4: combinación vacía",
            "paso 5: esperar necesita segundos",
            "paso 6: escribir necesita valor",
            "paso 7: pulsar necesita valor",
            "paso 8: falta la acción",
        ] {
            assert!(e.contains(esperado), "falta «{esperado}» en:\n{e}");
        }
        assert!(!e.contains("paso 9"), "el paso 9 está bien:\n{e}");
        assert!(validar_plan(&[], &AJUSTES_PLAN).unwrap_err().contains("no tiene pasos"));
        let muchos = vec![paso("abrir", Some("Paint")); AJUSTES_PLAN.max_pasos + 1];
        assert!(validar_plan(&muchos, &AJUSTES_PLAN).unwrap_err().contains("el máximo es 50"));
    }

    #[test]
    fn un_modelo_no_ejecuta_ordenes_del_sistema() {
        for o in [
            "powershell", "PowerShell.exe", r"C:\Windows\System32\cmd.exe", "Símbolo del sistema", "Windows PowerShell", "wt", "mshta",
            r"C:\Users\yo\Downloads\factura.pdf.js", r"C:\Users\yo\Downloads\instalador.exe", "cosa.bat", r"\\servidor\x\y.docx", "file:///C:/x.hta",
            r"D:\x\acceso.lnk", r"C:\x\viejo.com",
        ] {
            assert!(apertura_prohibida(o, None).is_some(), "{o}");
        }
        for o in [
            "Paint", "Word", "youtube.com", "https://github.com/a/b/run.ps1", "ms-settings:sound", r"C:\Users\yo\Downloads\factura.pdf", "Terminal de ventas",
            r"C:\Users\yo\Downloads", "notepad", r"C:\Users\yo\Downloads\z0901.zip", "Clipchamp", r"D:\flexDive\programa\flexdive.exe",
        ] {
            assert_eq!(apertura_prohibida(o, None), None, "{o}");
        }
        assert!(apertura_prohibida("chrome", Some("--remote-debugging-port=9222")).is_some());
        assert_eq!(apertura_prohibida("chrome", Some("--incognito youtube.com")), None);
        // En Mac es Cmd+R: recargar la página.
        if cfg!(target_os = "macos") {
            assert!(validar_plan(&[paso("teclas", Some("win+r"))], &AJUSTES_PLAN).is_ok());
        } else {
            assert!(validar_plan(&[paso("teclas", Some("win+r"))], &AJUSTES_PLAN).unwrap_err().contains("Ejecutar"));
        }
        assert!(validar_plan(&[paso("teclas", Some("win+d"))], &AJUSTES_PLAN).is_ok());
        assert!(validar_plan(&[paso("abrir", Some("powershell"))], &AJUSTES_PLAN).is_err());
    }

    #[test]
    fn las_esperas_tienen_tope() {
        let uno = |c: PasoCrudo| validar_plan(&[c], &AJUSTES_PLAN);
        let esperar = |s: f64| uno(PasoCrudo { segundos: Some(s), ..paso("esperar", None) });
        assert_eq!(esperar(25.0).unwrap(), vec![PasoPlan::Esperar { ms: 10_000 }]);
        assert_eq!(esperar(-2.0).unwrap(), vec![PasoPlan::Esperar { ms: 0 }]);
        assert!(esperar(f64::NAN).unwrap_err().contains("no es un número"));
        let pulsar = uno(PasoCrudo { segundos: Some(120.0), ..paso("pulsar", Some("Aceptar")) }).unwrap();
        assert_eq!(pulsar, vec![PasoPlan::Pulsar { nombre: "Aceptar".into(), espera_ms: 30_000 }]);
        // Escribir sin texto pero con Enter: solo pulsa Enter.
        let enter = uno(PasoCrudo { enter: Some(true), ..paso("escribir", None) }).unwrap();
        assert_eq!(enter, vec![PasoPlan::Escribir { texto: String::new(), enter: true }]);
    }

    #[test]
    fn reconoce_la_ventana_por_su_titulo_o_su_programa() {
        let notas = |parte: &str| ventana_encaja("Sin título: Bloc de notas", "Notepad.exe", parte);
        assert!(notas("bloc de notas"));
        assert!(notas("Sin titulo"), "sin tildes");
        assert!(notas("título: Bloc"), "sin signos");
        assert!(notas("notepad"), "por el programa");
        assert!(!notas("Excel"));
        assert!(!notas(""));
        assert!(ventana_encaja("Documento1 - Word", "WINWORD.EXE", "word"));
        assert!(ventana_encaja("Calculadora", "CalculatorApp.exe", "calculator"));
        assert!(!ventana_encaja("Sin título: Paint", "mspaint.exe", "spa"), "programa: corto no vale a medias");
        assert!(ventana_encaja("*Sin título - Bloc de notas", "notepad.exe", "*"));
        assert!(ventana_encaja("Guardar como", "Notepad.exe", "Guardar como"));
    }

    #[test]
    fn nombres_de_control_iguales() {
        assert!(es_nombre_igual("Guardar", "  guardar "));
        assert!(es_nombre_igual("No   guardar", "no guardar"));
        assert!(!es_nombre_igual("Guardar como", "Guardar"));
    }

    #[test]
    fn cuenta_los_pasos_y_los_segundos() {
        assert_eq!(segundos_es(400), "0,4 s");
        assert_eq!(segundos_es(5_000), "5 s");
        assert_eq!(segundos_es(12_460), "12,5 s");
        assert_eq!(segundos_es(1_960), "2 s");
        assert_eq!(segundos_es(0), "0 s");
        assert_eq!(PasoPlan::Abrir { objetivo: "Bloc de notas".into() }.describir(), "abrir «Bloc de notas»");
        assert_eq!(PasoPlan::Escribir { texto: "Hola".into(), enter: true }.describir(), "escribir «Hola» + Enter");
        assert_eq!(PasoPlan::Escribir { texto: String::new(), enter: true }.describir(), "escribir Enter");
        assert_eq!(PasoPlan::Clic { x: 5, y: 7 }.describir(), "clic (5, 7)");
        let elipse = PasoPlan::Arrastrar { puntos: vec![(10, 20), (200, 120)], teclas: "shift".into(), mantener: vec![Tecla::Mayus] };
        assert_eq!(elipse.describir(), "arrastrar (10, 20) → (200, 120) con «shift»");
        let trazo = PasoPlan::Arrastrar { puntos: vec![(1, 2), (3, 4), (5, 6)], teclas: String::new(), mantener: vec![] };
        assert_eq!(trazo.describir(), "arrastrar (1, 2) → (5, 6) por 3 puntos");
        assert_eq!(PasoPlan::Esperar { ms: 1_500 }.describir(), "esperar 1,5 s");
    }
}

#[cfg(test)]
mod pruebas_de_trazos {
    use super::simplificar;

    #[test]
    fn menos_puntos_y_la_misma_figura() {
        assert_eq!(simplificar(&[(0, 0), (5, 0), (10, 0), (10, 5), (10, 10)], 1.0), [(0, 0), (10, 0), (10, 10)]);
        let circulo: Vec<(i32, i32)> = (0..=48).map(|i| f64::from(i) / 48.0 * std::f64::consts::TAU).map(|a| ((90.0 * a.cos()) as i32, (90.0 * a.sin()) as i32)).collect();
        let s = simplificar(&circulo, 1.0);
        assert!((16..=36).contains(&s.len()), "{}", s.len());
        assert_eq!((s.first(), s.last()), (circulo.first(), circulo.last()));
        assert_eq!(simplificar(&[(1, 1), (2, 2)], 1.0).len(), 2);
    }
}
