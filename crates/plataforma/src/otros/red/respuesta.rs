//! Leer una respuesta HTTP/1.1: el encabezado y el cuerpo según va llegando. Lo que manda el servidor no es de fiar:
//! todo tiene un tope y lo que no cuadra es un error.

use std::io::{self, BufRead, ErrorKind, Read};

/// Lo más largo que puede ser un encabezado entero.
const TOPE_ENCABEZADO: u64 = 64 * 1024;

pub(super) struct Encabezado {
    pub(super) codigo: u32,
    pub(super) cuerpo: Cuerpo,
    /// La conexión sirve para otro pedido cuando se lea el cuerpo entero.
    pub(super) reutilizable: bool,
    /// A dónde manda, si manda a otro sitio.
    pub(super) destino: Option<String>,
}

/// Por dónde va la lectura del cuerpo.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Cuerpo {
    Terminado,
    /// Lo que falta de un cuerpo de tamaño conocido.
    Faltan(u64),
    /// Viene el tamaño del trozo siguiente.
    Tamano,
    /// Lo que falta del trozo.
    Trozo(u64),
    /// Viene el salto de línea que cierra el trozo.
    FinDeTrozo,
    /// El servidor no dijo cuánto: hasta que cierre.
    HastaCierre,
}

fn mal(que: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, format!("respuesta no válida: {que}"))
}

/// Una línea sin su final. `tope` baja con lo leído.
fn linea(r: &mut impl BufRead, tope: &mut u64) -> io::Result<String> {
    let mut l = Vec::new();
    r.by_ref().take(*tope).read_until(b'\n', &mut l)?;
    *tope -= l.len() as u64;
    if l.pop() != Some(b'\n') {
        return Err(if *tope == 0 { mal("línea demasiado larga") } else { ErrorKind::UnexpectedEof.into() });
    }
    if l.last() == Some(&b'\r') {
        l.pop();
    }
    Ok(String::from_utf8_lossy(&l).into_owned())
}

pub(super) fn encabezado(r: &mut impl BufRead, metodo: &str) -> io::Result<Encabezado> {
    let mut tope = TOPE_ENCABEZADO;
    loop {
        let estado = linea(r, &mut tope)?;
        let mut partes = estado.split(' ');
        let version = partes.next().unwrap_or("");
        let codigo = partes.next().filter(|c| c.len() == 3).and_then(|c| c.parse::<u32>().ok());
        let (true, Some(codigo)) = (version.starts_with("HTTP/1."), codigo) else { return Err(mal("no es HTTP/1.1")) };
        let mut abierta = version != "HTTP/1.0";
        let (mut largo, mut a_trozos, mut destino) = (None, false, None);
        loop {
            let l = linea(r, &mut tope)?;
            if l.is_empty() {
                break;
            }
            let Some((nombre, valor)) = l.split_once(':') else { return Err(mal("cabecera sin «:»")) };
            let valor = valor.trim();
            if nombre.eq_ignore_ascii_case("content-length") {
                if valor.is_empty() || !valor.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(mal("tamaño"));
                }
                let n = valor.parse::<u64>().map_err(|_| mal("tamaño"))?;
                if largo.is_some_and(|x| x != n) {
                    return Err(mal("dos tamaños distintos"));
                }
                largo = Some(n);
            } else if nombre.eq_ignore_ascii_case("transfer-encoding") {
                if !valor.eq_ignore_ascii_case("chunked") {
                    return Err(mal("forma de envío desconocida"));
                }
                a_trozos = true;
            } else if nombre.eq_ignore_ascii_case("location") {
                destino = Some(valor.to_string());
            } else if nombre.eq_ignore_ascii_case("connection") {
                for v in valor.split(',').map(str::trim) {
                    if v.eq_ignore_ascii_case("close") {
                        abierta = false;
                    } else if v.eq_ignore_ascii_case("keep-alive") && version == "HTTP/1.0" {
                        abierta = true;
                    }
                }
            }
        }
        if (100..200).contains(&codigo) {
            // «Sigue», «espera»…: la respuesta de verdad viene detrás.
            continue;
        }
        let cuerpo = if metodo == "HEAD" || metodo == "CONNECT" || codigo == 204 || codigo == 304 {
            Cuerpo::Terminado
        } else if a_trozos {
            Cuerpo::Tamano
        } else {
            match largo {
                Some(0) => Cuerpo::Terminado,
                Some(n) => Cuerpo::Faltan(n),
                None => Cuerpo::HastaCierre,
            }
        };
        // Con las dos medidas a la vez no hay que fiarse de lo que venga después.
        let reutilizable = abierta && cuerpo != Cuerpo::HastaCierre && !(a_trozos && largo.is_some());
        return Ok(Encabezado { codigo, cuerpo, reutilizable, destino });
    }
}

impl Cuerpo {
    pub(super) fn terminado(&self) -> bool {
        *self == Cuerpo::Terminado
    }

    /// Entrega lo que va llegando hasta el final o hasta que `f` devuelva `false`; después se puede seguir.
    pub(super) fn leer(&mut self, r: &mut impl BufRead, f: &mut dyn FnMut(&[u8]) -> bool) -> io::Result<()> {
        loop {
            match self {
                Cuerpo::Terminado => return Ok(()),
                Cuerpo::Tamano => {
                    let mut tope = 1024;
                    let l = linea(r, &mut tope)?;
                    let n = l.split(';').next().unwrap_or("").trim();
                    if n.is_empty() || !n.bytes().all(|b| b.is_ascii_hexdigit()) {
                        return Err(mal("tamaño de un trozo"));
                    }
                    let n = u64::from_str_radix(n, 16).map_err(|_| mal("tamaño de un trozo"))?;
                    if n > 0 {
                        *self = Cuerpo::Trozo(n);
                        continue;
                    }
                    let mut tope = TOPE_ENCABEZADO;
                    while !linea(r, &mut tope)?.is_empty() {}
                    *self = Cuerpo::Terminado;
                }
                Cuerpo::FinDeTrozo => {
                    if !linea(r, &mut 2)?.is_empty() {
                        return Err(mal("trozo sin cerrar"));
                    }
                    *self = Cuerpo::Tamano;
                }
                Cuerpo::Faltan(n) | Cuerpo::Trozo(n) => {
                    let datos = llegado(r)?;
                    if datos.is_empty() {
                        return Err(ErrorKind::UnexpectedEof.into());
                    }
                    let k = datos.len().min(usize::try_from(*n).unwrap_or(usize::MAX));
                    let seguir = f(&datos[..k]);
                    r.consume(k);
                    *n -= k as u64;
                    if *n == 0 {
                        *self = if matches!(self, Cuerpo::Trozo(_)) { Cuerpo::FinDeTrozo } else { Cuerpo::Terminado };
                    }
                    if !seguir {
                        return Ok(());
                    }
                }
                Cuerpo::HastaCierre => {
                    let datos = llegado(r)?;
                    let k = datos.len();
                    if k == 0 {
                        *self = Cuerpo::Terminado;
                    } else {
                        let seguir = f(datos);
                        r.consume(k);
                        if !seguir {
                            return Ok(());
                        }
                    }
                }
            }
        }
    }
}

/// Lo que haya llegado (espera si no hay nada); vacío si el servidor cerró.
fn llegado(r: &mut impl BufRead) -> io::Result<&[u8]> {
    loop {
        match r.fill_buf() {
            Ok(_) => break,
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    r.fill_buf()
}
