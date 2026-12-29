//! Los números, en palabras, para decirlos en voz alta: «2.099.899 pesos» → «dos millones noventa y nueve mil
//! ochocientos noventa y nueve pesos». La voz los recibía en cifras y los improvisaba (22-12, con una factura).
//! En pantalla se siguen viendo en cifras: esto es solo para la voz.
//! Solo en español (importes, fechas, horas, decimales, porcentajes, códigos, NIT). En los demás idiomas la voz sigue
//! leyendo las cifras: los números cortos salen bien y los largos no (`herramientas/probar_numeros.py`).

use crate::Idioma;

const MESES: [&str; 12] = [
    "enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre",
];

/// Unidades pegadas o separadas del número: en singular y en plural.
const UNIDADES: &[(&str, &str, &str)] = &[
    ("GB", "giga", "gigas"), ("MB", "mega", "megas"), ("KB", "kilobyte", "kilobytes"), ("TB", "tera", "teras"),
    ("GHz", "gigahercio", "gigahercios"), ("MHz", "megahercio", "megahercios"), ("Hz", "hercio", "hercios"),
    ("Mbps", "megabit por segundo", "megabits por segundo"), ("km/h", "kilómetro por hora", "kilómetros por hora"),
    ("km", "kilómetro", "kilómetros"), ("cm", "centímetro", "centímetros"), ("mm", "milímetro", "milímetros"), ("m", "metro", "metros"),
    ("kg", "kilo", "kilos"), ("g", "gramo", "gramos"), ("ms", "milisegundo", "milisegundos"), ("min", "minuto", "minutos"),
    ("s", "segundo", "segundos"), ("h", "hora", "horas"), ("px", "píxel", "píxeles"), ("p", "pe", "pe"), ("W", "vatio", "vatios"), ("V", "voltio", "voltios"),
    ("mAh", "miliamperio hora", "miliamperios hora"), ("°C", "grado", "grados"), ("ºC", "grado", "grados"), ("°", "grado", "grados"),
    ("K", "ka", "ka"),
];

/// El texto listo para la voz, con los números en palabras.
pub fn en_palabras(texto: &str, idioma: Idioma) -> String {
    if idioma != Idioma::Es || !texto.chars().any(|c| c.is_ascii_digit()) {
        return texto.to_string();
    }
    espanol(texto)
}

/// Dónde acaba un número con sus puntos y comas (el punto final de la frase no es suyo).
fn fin_de_cifras(c: &[char], desde: usize) -> usize {
    let mut i = desde;
    while i < c.len() && (c[i].is_ascii_digit() || (matches!(c[i], '.' | ',') && c.get(i + 1).is_some_and(char::is_ascii_digit))) {
        i += 1;
    }
    i
}

/// ¿Grupos de tres tras el primero, todos con ese separador? («2.099.899», no «0.125» ni «3.14»)
fn de_miles(trozo: &str, separador: char) -> bool {
    let mut grupos = trozo.split(separador);
    let primero = grupos.next().unwrap_or_default();
    let resto: Vec<&str> = grupos.collect();
    (1..=3).contains(&primero.len())
        && !primero.starts_with('0')
        && !resto.is_empty()
        && primero.chars().all(|c| c.is_ascii_digit())
        && resto.iter().all(|g| g.len() == 3 && g.chars().all(|c| c.is_ascii_digit()))
}

/// Entero y decimales de lo escrito: «2.099.899,50» → (2099899, "50"). `None`: no es una cantidad («1.19.2»).
fn cantidad(trozo: &str) -> Option<(u64, String)> {
    for (miles, decimal) in [('.', ','), (',', '.')] {
        let (entero, decimales) = trozo.split_once(decimal).unwrap_or((trozo, ""));
        if de_miles(entero, miles) && decimales.chars().all(|c| c.is_ascii_digit()) {
            return Some((entero.replace(miles, "").parse().ok()?, decimales.to_string()));
        }
    }
    let partes: Vec<&str> = trozo.split(['.', ',']).collect();
    match partes[..] {
        [e] => Some((e.parse().ok()?, String::new())),
        [e, d] => Some((e.parse().ok()?, d.to_string())),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Genero {
    /// Solo, sin nada detrás: «uno», «veintiuno».
    Suelto,
    /// Delante de un nombre: «un motor», «veintiún pesos», «doscientos correos».
    Masculino,
    /// «una silla», «doscientas páginas».
    Femenino,
}

fn hasta_mil(n: u64, g: Genero) -> String {
    const HASTA_29: [&str; 30] = [
        "cero", "uno", "dos", "tres", "cuatro", "cinco", "seis", "siete", "ocho", "nueve", "diez", "once", "doce", "trece", "catorce", "quince",
        "dieciséis", "diecisiete", "dieciocho", "diecinueve", "veinte", "veintiuno", "veintidós", "veintitrés", "veinticuatro", "veinticinco",
        "veintiséis", "veintisiete", "veintiocho", "veintinueve",
    ];
    const DECENAS: [&str; 10] = ["", "", "", "treinta", "cuarenta", "cincuenta", "sesenta", "setenta", "ochenta", "noventa"];
    const CIENTOS: [&str; 10] = [
        "", "ciento", "doscientos", "trescientos", "cuatrocientos", "quinientos", "seiscientos", "setecientos", "ochocientos", "novecientos",
    ];
    if n == 100 {
        return "cien".into();
    }
    let (c, r) = ((n / 100) as usize, (n % 100) as usize);
    let mut partes = Vec::new();
    if c > 0 {
        partes.push(if g == Genero::Femenino && c > 1 { CIENTOS[c].replace("ientos", "ientas") } else { CIENTOS[c].to_string() });
    }
    if r > 0 || c == 0 {
        let uno = match g {
            Genero::Suelto => "uno",
            Genero::Masculino => "un",
            Genero::Femenino => "una",
        };
        partes.push(match r {
            1 => uno.to_string(),
            21 if g == Genero::Masculino => "veintiún".into(),
            21 if g == Genero::Femenino => "veintiuna".into(),
            0..=29 => HASTA_29[r].to_string(),
            _ if r % 10 == 0 => DECENAS[r / 10].to_string(),
            _ if r % 10 == 1 => format!("{} y {uno}", DECENAS[r / 10]),
            _ => format!("{} y {}", DECENAS[r / 10], HASTA_29[r % 10]),
        });
    }
    partes.join(" ")
}

fn entero(n: u64, g: Genero) -> String {
    if n < 1_000 {
        return hasta_mil(n, g);
    }
    let detras = |resto: u64| if resto == 0 { String::new() } else { format!(" {}", entero(resto, g)) };
    if n < 1_000_000 {
        let (m, r) = (n / 1_000, n % 1_000);
        // «Veintiún mil», «doscientas mil páginas».
        let delante = if g == Genero::Femenino { Genero::Femenino } else { Genero::Masculino };
        let miles = if m == 1 { "mil".to_string() } else { format!("{} mil", hasta_mil(m, if m % 10 == 1 { Genero::Masculino } else { delante })) };
        return miles + &detras(r);
    }
    let (escala, uno, varios) =
        if n < 1_000_000_000_000 { (1_000_000, "un millón", "millones") } else { (1_000_000_000_000, "un billón", "billones") };
    let (m, r) = (n / escala, n % escala);
    let grandes = if m == 1 { uno.to_string() } else { format!("{} {varios}", entero(m, Genero::Masculino)) };
    grandes + &detras(r)
}

/// Cifra a cifra, de tres en tres para poder seguirlas: «901823184» → «nueve cero uno, ocho dos tres, uno ocho cuatro».
fn cifras(d: &str) -> String {
    let d: Vec<char> = d.chars().collect();
    d.chunks(if d.len() == 4 { 4 } else { 3 })
        .map(|t| t.iter().filter_map(|c| c.to_digit(10)).map(|x| hasta_mil(u64::from(x), Genero::Suelto)).collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Los números de un código («FE2472», «MX88»): cortos enteros, de cuatro en dos parejas y lo demás cifra a cifra.
fn de_codigo(d: &str) -> String {
    let valor = |t: &str| t.parse().unwrap_or(0);
    match d.len() {
        1..=3 if !d.starts_with('0') || d.len() == 1 => entero(valor(d), Genero::Suelto),
        4 if !d.starts_with('0') && !d[2..].starts_with('0') => {
            format!("{} {}", entero(valor(&d[..2]), Genero::Suelto), entero(valor(&d[2..]), Genero::Suelto))
        }
        _ => cifras(d),
    }
}

/// «FE» → «efe e».
fn deletrea(letras: &str) -> String {
    let nombre = |c: char| match c.to_ascii_uppercase() {
        'A' => "a", 'B' => "be", 'C' => "ce", 'D' => "de", 'E' => "e", 'F' => "efe", 'G' => "ge", 'H' => "hache", 'I' => "i", 'J' => "jota",
        'K' => "ka", 'L' => "ele", 'M' => "eme", 'N' => "ene", 'Ñ' => "eñe", 'O' => "o", 'P' => "pe", 'Q' => "cu", 'R' => "erre", 'S' => "ese",
        'T' => "te", 'U' => "u", 'V' => "uve", 'W' => "doble uve", 'X' => "equis", 'Y' => "ye", 'Z' => "zeta",
        _ => "",
    };
    letras.chars().map(nombre).filter(|n| !n.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Cómo va el número según la palabra de detrás («1 motor», «21 páginas», «1 de 3»).
fn genero(siguiente: &str) -> Genero {
    const NO_SON_NOMBRES: &[&str] = &[
        "de", "del", "y", "o", "a", "al", "en", "por", "para", "con", "que", "es", "son", "a.", "p.", "am", "pm", "más", "menos", "el", "la", "los",
        "las", "sin", "se", "como", "hasta", "desde", "entre", "e", "u", "ya", "no", "si", "está", "era", "fue",
    ];
    const MASCULINOS: &[&str] = &["día", "días", "problema", "problemas", "programa", "programas", "sistema", "sistemas", "tema", "temas", "idioma", "idiomas", "mapa", "mapas", "diagrama", "diagramas"];
    const FEMENINOS: &[&str] = &["vez", "veces", "imagen", "imágenes", "noche", "noches", "clave", "claves", "parte", "partes", "red", "redes", "web", "webs"];
    let p = siguiente.to_lowercase();
    if p.is_empty() || NO_SON_NOMBRES.contains(&p.as_str()) {
        Genero::Suelto
    } else if MASCULINOS.contains(&p.as_str()) {
        Genero::Masculino
    } else if FEMENINOS.contains(&p.as_str()) || ["a", "as", "ción", "ciones", "sión", "siones", "dad", "dades"].iter().any(|f| p.ends_with(f)) {
        Genero::Femenino
    } else {
        Genero::Masculino
    }
}

fn con_decimales(n: u64, decimales: &str, g: Genero) -> String {
    if decimales.is_empty() {
        return entero(n, g);
    }
    // «3,5» → «tres coma cinco»; «0,05» → «cero coma cero cinco».
    let cola = if decimales.len() <= 2 && !decimales.starts_with('0') {
        entero(decimales.parse().unwrap_or(0), Genero::Suelto)
    } else {
        decimales.chars().filter_map(|c| c.to_digit(10)).map(|d| hasta_mil(u64::from(d), Genero::Suelto)).collect::<Vec<_>>().join(" ")
    };
    format!("{} coma {cola}", entero(n, Genero::Suelto))
}

/// Un importe con su moneda en singular y en plural.
fn importe(n: u64, decimales: &str, moneda: (&str, &str)) -> String {
    let de = if n >= 1_000_000 && n % 1_000_000 == 0 { " de" } else { "" };
    let centavos: u64 = format!("{decimales:0<2}")[..2].parse().unwrap_or(0);
    let mut s = format!("{}{de} {}", entero(n, Genero::Masculino), if n == 1 { moneda.0 } else { moneda.1 });
    if centavos > 0 {
        s += &format!(" con {}", entero(centavos, Genero::Suelto));
    }
    s
}

struct Lector<'a> {
    c: &'a [char],
    i: usize,
    sale: String,
}

impl Lector<'_> {
    fn en(&self, i: usize) -> char {
        self.c.get(i).copied().unwrap_or(' ')
    }

    /// Las cifras seguidas desde `i`, sin puntos.
    fn numero(&self, i: usize) -> Option<(String, usize)> {
        let fin = (i..self.c.len()).find(|&j| !self.c[j].is_ascii_digit()).unwrap_or(self.c.len());
        (fin > i).then(|| (self.c[i..fin].iter().collect(), fin))
    }

    /// La palabra que empieza en `i` (tras los espacios).
    fn palabra(&self, i: usize) -> (String, usize) {
        let desde = (i..self.c.len()).find(|&j| self.c[j] != ' ').unwrap_or(self.c.len());
        let fin = (desde..self.c.len()).find(|&j| !self.c[j].is_alphabetic()).unwrap_or(self.c.len());
        (self.c[desde..fin].iter().collect(), fin)
    }

    /// La última palabra ya dicha, en minúsculas.
    fn anterior(&self) -> String {
        self.sale.split(|c: char| !c.is_alphanumeric()).rfind(|p| !p.is_empty()).unwrap_or_default().to_lowercase()
    }

    /// Escribe `dicho` separado de lo de antes y de lo de después, y sigue en `fin`.
    fn pon(&mut self, dicho: &str, fin: usize) {
        if self.sale.chars().last().is_some_and(char::is_alphanumeric) {
            self.sale.push(' ');
        }
        self.sale.push_str(dicho);
        if self.en(fin).is_alphanumeric() {
            self.sale.push(' ');
        }
        self.i = fin;
    }

    /// «21/12/2026», «21-12-2026», «2026-12-21».
    fn fecha(&self) -> Option<(String, usize)> {
        let (a, i) = self.numero(self.i)?;
        let s = self.en(i);
        if !matches!(s, '/' | '-') {
            return None;
        }
        let (b, j) = self.numero(i + 1)?;
        if self.en(j) != s {
            return None;
        }
        let (c, fin) = self.numero(j + 1)?;
        let (dia, mes, ano) = match (a.len(), b.len(), c.len()) {
            (1..=2, 1..=2, 4 | 2) => (a, b, c),
            (4, 2, 2) => (c, b, a),
            _ => return None,
        };
        let (dia, mes, ano): (u64, usize, u64) = (dia.parse().ok()?, mes.parse().ok()?, ano.parse().ok()?);
        if !(1..=31).contains(&dia) || !(1..=12).contains(&mes) {
            return None;
        }
        let ano = if ano < 100 { 2_000 + ano } else { ano };
        let dia = if dia == 1 { "primero".to_string() } else { entero(dia, Genero::Suelto) };
        Some((format!("{dia} de {} de {}", MESES[mes - 1], entero(ano, Genero::Suelto)), fin))
    }

    /// «14:41», «3:05 p. m.», «1:02:30».
    fn hora(&self) -> Option<(String, usize)> {
        let (h, i) = self.numero(self.i)?;
        let (m, mut fin) = (self.en(i) == ':').then(|| self.numero(i + 1))??;
        if h.len() > 2 || m.len() != 2 || m.as_str() > "59" {
            return None;
        }
        let (h, m): (u64, u64) = (h.parse().ok()?, m.parse().ok()?);
        if self.en(fin) == ':' {
            let (s, f) = self.numero(fin + 1).filter(|(s, _)| s.len() == 2)?;
            let s: u64 = s.parse().ok()?;
            let de = |n: u64, uno: &str, varios: &str, g| format!("{} {}", entero(n, g), if n == 1 { uno } else { varios });
            let partes = [
                de(h, "hora", "horas", Genero::Femenino),
                de(m, "minuto", "minutos", Genero::Masculino),
                de(s, "segundo", "segundos", Genero::Masculino),
            ];
            return Some((format!("{}, {} y {}", partes[0], partes[1], partes[2]), f));
        }
        let mut s = entero(h, Genero::Femenino);
        if m > 0 {
            s += &format!(" y {}", entero(m, Genero::Suelto));
        }
        let cola: String = self.c[fin..].iter().take(6).collect::<String>().to_lowercase();
        let sin_espacio = cola.strip_prefix(' ').unwrap_or(&cola);
        for (marca, manana) in [("a. m.", true), ("p. m.", false), ("a.m.", true), ("p.m.", false), ("am", true), ("pm", false)] {
            if sin_espacio.starts_with(marca) && !(marca.len() == 2 && sin_espacio.chars().nth(2).is_some_and(char::is_alphanumeric)) {
                fin += (cola.len() - sin_espacio.len()) + marca.len();
                s += if manana { " de la mañana" } else if (7..12).contains(&h) { " de la noche" } else { " de la tarde" };
                break;
            }
        }
        Some((s, fin))
    }

    fn cifra(&mut self) {
        let pegada = self.i > 0 && self.c[self.i - 1].is_alphabetic();
        if !pegada {
            if let Some((dicho, fin)) = self.fecha().or_else(|| self.hora()) {
                return self.pon(&dicho, fin);
            }
        }
        let fin = fin_de_cifras(self.c, self.i);
        let trozo: String = self.c[self.i..fin].iter().collect();
        if pegada {
            let (d, fin) = self.numero(self.i).unwrap_or_default();
            return self.pon(&de_codigo(&d), fin);
        }
        let Some((n, decimales)) = cantidad(&trozo) else {
            // Una versión («1.19.2») o algo más largo que cualquier cantidad.
            let partes: Vec<String> = trozo.split(['.', ',']).map(|p| if p.len() > 4 { cifras(p) } else { entero(p.parse().unwrap_or(0), Genero::Suelto) }).collect();
            return self.pon(&partes.join(" punto "), fin);
        };
        let (despues, tras_palabra) = self.palabra(fin);
        let seguida = despues.to_lowercase();
        let moneda = match despues.as_str() {
            "USD" => Some(("dólar", "dólares")),
            "COP" | "MXN" => Some(("peso", "pesos")),
            "EUR" => Some(("euro", "euros")),
            _ => None,
        };
        if let Some(m) = moneda {
            return self.pon(&importe(n, &decimales, m), tras_palabra);
        }
        if self.en(fin) == '€' || (self.en(fin) == ' ' && self.en(fin + 1) == '€') {
            let f = if self.en(fin) == '€' { fin + 1 } else { fin + 2 };
            return self.pon(&importe(n, &decimales, ("euro", "euros")), f);
        }
        let plata = seguida.starts_with("peso") || seguida.starts_with("dólar") || seguida.starts_with("euro");
        // Un NIT, una cédula, un teléfono: cifra a cifra (y su dígito de control).
        let largo = trozo.chars().all(|c| c.is_ascii_digit()) && !plata && (trozo.len() >= 7 || (trozo.len() > 1 && trozo.starts_with('0')));
        let numerado = matches!(self.anterior().as_str(), "nit" | "cédula" | "cedula" | "teléfono" | "celular" | "código" | "cuenta");
        if largo || (numerado && n >= 100_000) {
            let solo: String = trozo.chars().filter(char::is_ascii_digit).collect();
            let mut dicho = cifras(&solo);
            let mut f = fin;
            if self.en(fin) == '-' && self.en(fin + 1).is_ascii_digit() && !self.en(fin + 2).is_ascii_digit() {
                dicho += &format!(", guion {}", cifras(&self.en(fin + 1).to_string()));
                f = fin + 2;
            }
            return self.pon(&dicho, f);
        }
        let salta = if self.en(fin) == ' ' { fin + 1 } else { fin };
        if self.en(salta) == '%' {
            return self.pon(&format!("{} por ciento", con_decimales(n, &decimales, Genero::Suelto)), salta + 1);
        }
        // «2.º», «3ª», «1er».
        if matches!(self.en(fin), 'º' | 'ª') && self.en(fin + 1) != 'C' || self.en(fin) == '.' && matches!(self.en(fin + 1), 'º' | 'ª') {
            const ORDEN: [&str; 11] = ["", "primer", "segund", "tercer", "cuart", "quint", "sext", "séptim", "octav", "noven", "décim"];
            let f = if self.en(fin) == '.' { fin + 1 } else { fin };
            let letra = if self.en(f) == 'ª' { 'a' } else { 'o' };
            let dicho = ORDEN.get(n as usize).filter(|o| !o.is_empty()).map_or_else(|| entero(n, Genero::Suelto), |o| format!("{o}{letra}"));
            return self.pon(&dicho, f + 1);
        }
        // Unidades: la más larga que encaje y no siga con otra letra.
        let encaja = |u: &str| {
            let l: Vec<char> = u.chars().collect();
            self.c.get(salta..).is_some_and(|r| r.starts_with(&l)) && !self.en(salta + l.len()).is_alphanumeric()
        };
        if let Some((u, uno, varios)) = UNIDADES.iter().filter(|(u, _, _)| encaja(u)).max_by_key(|(u, _, _)| u.len()) {
            // «5 p», «4 K» separadas no son unidades.
            if !(matches!(*u, "p" | "K") && salta != fin) {
                let nombre = if n == 1 && decimales.is_empty() { uno } else { varios };
                let dicho = format!("{} {nombre}", con_decimales(n, &decimales, if *u == "h" { Genero::Femenino } else { Genero::Masculino }));
                return self.pon(&dicho, salta + u.chars().count());
            }
        }
        // «10-20» → «diez a veinte»; «125x48» → «por».
        if let Some(union) = match (self.en(fin), self.en(fin + 1).is_ascii_digit()) {
            ('-' | '–', true) => Some("a"),
            ('x' | '×', true) => Some("por"),
            ('/', true) => Some("sobre"),
            _ => None,
        } {
            return self.pon(&format!("{} {union} ", con_decimales(n, &decimales, Genero::Suelto)), fin + 1);
        }
        let hay_palabra = self.en(fin) == ' ' && !despues.is_empty();
        let mut g = if hay_palabra { genero(&despues) } else { Genero::Suelto };
        // «A la 1», «las 21».
        if g == Genero::Suelto && matches!(self.anterior().as_str(), "la" | "las") && n < 25 {
            g = Genero::Femenino;
        }
        let de = if plata && n >= 1_000_000 && n % 1_000_000 == 0 { " de" } else { "" };
        let dicho = con_decimales(n, &decimales, g) + de;
        self.pon(&dicho, fin);
    }

    /// Un signo que va con un número: `true` si ya lo dijo.
    fn signo(&mut self) -> bool {
        let (c, siguiente) = (self.c[self.i], self.en(self.i + 1));
        let resto: String = self.c[self.i..].iter().take(4).collect();
        let suelta = self.i == 0 || !self.c[self.i - 1].is_alphanumeric();
        // «$ 2.099.899», «US$30», «€20».
        let marca = if resto.starts_with("US$") && suelta { 3 } else { 1 };
        if marca == 3 || matches!(c, '$' | '€') {
            let mut j = self.i + marca;
            if self.en(j) == ' ' {
                j += 1;
            }
            if self.en(j).is_ascii_digit() {
                let mut fin = fin_de_cifras(self.c, j);
                let trozo: String = self.c[j..fin].iter().collect();
                if let Some((n, decimales)) = cantidad(&trozo) {
                    let (despues, tras) = self.palabra(fin);
                    let dice = despues.to_lowercase();
                    // «$19.99» va escrito como en Estados Unidos.
                    let dolares = marca == 3 || despues == "USD" || dice.starts_with("dólar") || (trozo.contains('.') && decimales.len() == 2 && !trozo.contains(','));
                    if matches!(despues.as_str(), "USD" | "COP" | "MXN") || dice.starts_with("dólar") || dice.starts_with("peso") {
                        fin = tras;
                    }
                    let moneda = if c == '€' { ("euro", "euros") } else if dolares { ("dólar", "dólares") } else { ("peso", "pesos") };
                    self.pon(&importe(n, &decimales, moneda), fin);
                    return true;
                }
            }
            return false;
        }
        let entre_numeros = self.i >= 2 && siguiente == ' ' && self.c[self.i - 1] == ' ';
        let dicho = match c {
            '-' | '−' if siguiente.is_ascii_digit() && suelta => "menos ",
            '+' if siguiente.is_ascii_digit() => "más ",
            '#' if siguiente.is_ascii_digit() => "número ",
            '×' if entre_numeros => "por",
            '÷' if entre_numeros => "entre",
            '+' if entre_numeros => "más",
            '=' if entre_numeros => "igual a",
            _ => return false,
        };
        self.pon(dicho, self.i + 1);
        true
    }

    /// «n.º 5», «N° 5» → «número 5»; «FE2472» → «efe e» y el número.
    fn letras(&mut self) {
        let (p, fin) = self.palabra(self.i);
        // La «º» cuenta como letra: «n.º» y «nº».
        let resto: String = self.c[self.i..].iter().take(3).collect::<String>().to_lowercase();
        for marca in ["n.º", "n.°", "nº", "n°"] {
            if resto.starts_with(marca) {
                return self.pon("número", self.i + marca.chars().count());
            }
        }
        if self.en(fin).is_ascii_digit() && p.chars().count() <= 4 && p.chars().all(char::is_uppercase) {
            return self.pon(&deletrea(&p), fin);
        }
        // Tras un guion, el número de un código no es negativo («COVID-19», «FE-2472»).
        self.sale.push_str(&p);
        self.i = fin;
        if self.en(fin) == '-' && self.en(fin + 1).is_ascii_digit() {
            self.sale.push(' ');
            self.i += 1;
        }
    }
}

fn espanol(texto: &str) -> String {
    let c: Vec<char> = texto.chars().collect();
    let mut l = Lector { c: &c, i: 0, sale: String::with_capacity(texto.len() * 2) };
    while l.i < c.len() {
        let actual = c[l.i];
        if actual.is_ascii_digit() {
            l.cifra();
        } else if l.signo() {
        } else if actual.is_alphabetic() {
            l.letras();
        } else {
            l.sale.push(actual);
            l.i += 1;
        }
    }
    // Los espacios que sobran de juntar piezas.
    l.sale.split(' ').filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn dice(casos: &[(&str, &str)]) {
        for (texto, dicho) in casos {
            assert_eq!(en_palabras(texto, Idioma::Es), *dicho, "«{texto}»");
        }
    }

    #[test]
    fn la_factura_del_22_12() {
        dice(&[
            ("El valor total es de 2.099.899 pesos.", "El valor total es de dos millones noventa y nueve mil ochocientos noventa y nueve pesos."),
            ("Aquí es el 21/12/2026, el mismo día.", "Aquí es el veintiuno de diciembre de dos mil veintiséis, el mismo día."),
            ("emitida el 21 de diciembre de 2026 a tu nombre", "emitida el veintiuno de diciembre de dos mil veintiséis a tu nombre"),
            ("la FE2472.", "la efe e veinticuatro setenta y dos."),
            ("Kabboa (NIT 901823184-7) y", "Kabboa (NIT nueve cero uno, ocho dos tres, uno ocho cuatro, guion siete) y"),
            ("un marco de 1 motor y una silla MX88.", "un marco de un motor y una silla eme equis ochenta y ocho."),
            ("Adelantado 30 segundos.", "Adelantado treinta segundos."),
        ]);
    }

    #[test]
    fn importes() {
        dice(&[
            ("$2.099.899", "dos millones noventa y nueve mil ochocientos noventa y nueve pesos"),
            ("$ 2.099.899,50 COP", "dos millones noventa y nueve mil ochocientos noventa y nueve pesos con cincuenta"),
            ("Cuesta 2.000.000 pesos", "Cuesta dos millones de pesos"),
            ("$1.000.000", "un millón de pesos"),
            ("US$30 o 30 USD", "treinta dólares o treinta dólares"),
            ("$19.99", "diecinueve dólares con noventa y nueve"),
            ("1.234.567.890 pesos", "mil doscientos treinta y cuatro millones quinientos sesenta y siete mil ochocientos noventa pesos"),
            ("20 €", "veinte euros"),
            ("IVA del 19 %, 335.278 pesos", "IVA del diecinueve por ciento, trescientos treinta y cinco mil doscientos setenta y ocho pesos"),
        ]);
    }

    #[test]
    fn cantidades_y_genero() {
        dice(&[
            ("180.", "ciento ochenta."),
            ("0", "cero"),
            ("21 páginas, 31 correos y 1 mensaje", "veintiuna páginas, treinta y un correos y un mensaje"),
            ("200 personas, 21.000 pesos, 1 de 3", "doscientas personas, veintiún mil pesos, uno de tres"),
            ("100 días y 101 días", "cien días y ciento un días"),
            ("3,5 y 0,05 y 3.14", "tres coma cinco y cero coma cero cinco y tres coma catorce"),
            ("12 × 15 = 180", "doce por quince igual a ciento ochenta"),
            ("125x48", "ciento veinticinco por cuarenta y ocho"),
            ("de 10-20 minutos", "de diez a veinte minutos"),
            ("a -5 °C", "a menos cinco grados"),
            ("8 GB, 1 GB y 1,5 km", "ocho gigas, un giga y uno coma cinco kilómetros"),
            ("versión 1.19.2", "versión uno punto diecinueve punto dos"),
            ("el 2.º y la 3ª", "el segundo y la tercera"),
            ("factura n.º 25", "factura número veinticinco"),
            ("(135) YouTube", "(ciento treinta y cinco) YouTube"),
            ("300 123 4567", "trescientos ciento veintitrés cuatro mil quinientos sesenta y siete"),
        ]);
    }

    #[test]
    fn horas_y_codigos() {
        dice(&[
            ("a las 14:41", "a las catorce y cuarenta y uno"),
            ("a la 1:30 p. m.", "a la una y treinta de la tarde"),
            ("a las 8:00 pm.", "a las ocho de la noche."),
            ("a la 1", "a la una"),
            ("COVID-19 y MP3", "COVID diecinueve y eme pe tres"),
            ("Windows 11 en 1080p", "Windows once en mil ochenta pe"),
            ("Sin números, igual.", "Sin números, igual."),
        ]);
    }

    #[test]
    fn los_demas_idiomas_se_dejan_como_estan() {
        assert_eq!(en_palabras("It is 2,099,899 pesos.", Idioma::En), "It is 2,099,899 pesos.");
        assert_eq!(en_palabras("21/12/2026", Idioma::Fr), "21/12/2026");
    }
}
