//! El transporte para Linux y macOS: HTTP/1.1 sobre un enchufe del sistema.
//!
//! La conexión se guarda al terminar cada respuesta y sirve para el pedido siguiente, igual que en Windows.

use std::cell::RefCell;
use std::io::{self, BufReader, ErrorKind, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Result, anyhow, bail};

use crate::red::{Cortado, Corte, Direccion, Opciones, Pedido};

mod cifrado;
mod enchufe;
mod proxy;
mod respuesta;
mod salto;

use enchufe::Flujo;
use proxy::Proxy;
use respuesta::Cuerpo;

/// Corta el pedido desde otro hilo: quien esté esperando en él vuelve al momento.
pub fn cerrar(h: usize) {
    enchufe::cortar(h);
}

/// El pedido terminó bien: la conexión sigue abierta para el siguiente.
pub fn soltar(h: usize) {
    enchufe::olvidar(h);
}

/// Una conexión abierta con el servidor.
struct Canal {
    tcp: TcpStream,
    lector: BufReader<Box<dyn Flujo>>,
}

/// La conexión que espera al pedido siguiente.
type Guardada = Arc<Mutex<Option<Canal>>>;

pub struct Conexion {
    direccion: Direccion,
    opciones: Opciones,
    guardada: Guardada,
}

impl Conexion {
    pub fn abrir(direccion: &Direccion, opciones: Opciones) -> Result<Self> {
        if direccion.servidor.chars().any(|c| c.is_control() || c.is_whitespace()) {
            bail!("dirección no válida");
        }
        Ok(Conexion { direccion: direccion.clone(), opciones, guardada: Guardada::default() })
    }

    /// Envía el pedido y espera el encabezado de la respuesta. El corte queda como dueño del pedido.
    /// Si el servidor manda a otro sitio, se va; a uno de otro dueño, sin las cabeceras (llevan la clave) y solo a pedir.
    pub fn enviar(&self, pedido: &Pedido, corte: &Corte) -> Result<(Respuesta, u32)> {
        let (mut respuesta, mut codigo, mut a) = self.enviar_una(pedido, corte)?;
        let (mut otra, mut ruta, mut cabeceras) = (None::<Conexion>, pedido.ruta.to_string(), pedido.cabeceras);
        for _ in 0..salto::TOPE {
            let aqui = otra.as_ref().unwrap_or(self);
            let Some((d, r)) = a.filter(|_| salto::se_sigue(codigo, pedido.metodo)).and_then(|a| salto::destino(&aqui.direccion, &ruta, &a)) else { break };
            if !salto::mismo_dueno(&aqui.direccion, &d) {
                if pedido.metodo == "POST" {
                    break;
                }
                // Desde qué byte seguir una descarga no es secreto, y sin eso empezaría de cero.
                cabeceras = cabeceras.split_inclusive("\r\n").find(|c| c.to_ascii_lowercase().starts_with("range:")).unwrap_or("");
            }
            // Lo que venga de cuerpo se lee para poder usar otra vez la conexión.
            respuesta.esperar_menos(2_000);
            let mut leido = 0;
            let _ = respuesta.leer(corte, &mut |t| {
                leido += t.len();
                leido < 64 * 1024
            });
            corte.terminar();
            if corte.cortado() {
                return Err(Cortado.into());
            }
            ruta = r;
            if d != aqui.direccion {
                otra = Some(Conexion::abrir(&d, self.opciones.clone())?);
            }
            let siguiente = Pedido { metodo: pedido.metodo, ruta: &ruta, cabeceras, cuerpo: pedido.cuerpo, recibir_ms: pedido.recibir_ms };
            (respuesta, codigo, a) = otra.as_ref().unwrap_or(self).enviar_una(&siguiente, corte)?;
        }
        Ok((respuesta, codigo))
    }

    /// Y lo que diga `Location`.
    fn enviar_una(&self, pedido: &Pedido, corte: &Corte) -> Result<(Respuesta, u32, Option<String>)> {
        let proxy = proxy::para(&self.direccion).map_err(|e| anyhow!(e))?;
        let mensaje = mensaje(&self.direccion, self.opciones.agente, pedido, proxy.as_ref().filter(|_| !self.direccion.segura))?;
        loop {
            let guardada = self.guardada.lock().ok().and_then(|mut g| g.take()).filter(|c| enchufe::viva(&c.tcp));
            let repetible = guardada.is_some();
            match self.intentar(guardada, &mensaje, pedido, corte, proxy.as_ref()) {
                Ok(r) => return Ok(r),
                Err(_) if corte.cortado() => return Err(Cortado.into()),
                // El servidor cerró la conexión guardada justo ahora: se repite una vez con una nueva. Si lo que pasó es
                // que tardó demasiado no se repite: ya podría estar trabajando en el pedido.
                Err(e) if repetible && !es_espera(&e) => {}
                Err(e) => {
                    let por = proxy.as_ref().map(|p| format!(" por el proxy {}:{}", p.servidor, p.puerto)).unwrap_or_default();
                    return Err(anyhow!("no pude hablar con {}{por}: {}", self.direccion.servidor, explicar(&e)));
                }
            }
        }
    }

    fn intentar(
        &self,
        guardada: Option<Canal>,
        mensaje: &[u8],
        pedido: &Pedido,
        corte: &Corte,
        proxy: Option<&Proxy>,
    ) -> io::Result<(Respuesta, u32, Option<String>)> {
        let tiempos = self.opciones.tiempos;
        let (tcp, listo) = match guardada {
            Some(c) => (c.tcp, Some(c.lector)),
            None => (enchufe::conectar(&self.direccion, proxy, tiempos, corte)?, None),
        };
        // Desde aquí el corte ya puede cerrar la conexión, también durante el saludo del cifrado.
        let h = enchufe::apuntar(&tcp)?;
        if !corte.tomar(h) {
            enchufe::olvidar(h);
            return Err(io::Error::other("cortado"));
        }
        let r = (|| {
            tcp.set_write_timeout(espera(tiempos.enviar))?;
            tcp.set_read_timeout(espera(pedido.recibir_ms.unwrap_or(tiempos.recibir)))?;
            let mut lector = match listo {
                Some(l) => l,
                None => BufReader::with_capacity(16 * 1024, enchufe::envolver(&tcp, &self.direccion, proxy)?),
            };
            lector.get_mut().write_all(mensaje)?;
            lector.get_mut().flush()?;
            let e = respuesta::encabezado(&mut lector, pedido.metodo)?;
            let estado = Estado { canal: Some(Canal { tcp, lector }), cuerpo: e.cuerpo, reutilizable: e.reutilizable };
            Ok((Respuesta { estado: RefCell::new(estado), guardada: self.guardada.clone() }, e.codigo, e.destino))
        })();
        if r.is_err() {
            corte.terminar();
        }
        r
    }
}

struct Estado {
    canal: Option<Canal>,
    cuerpo: Cuerpo,
    reutilizable: bool,
}

/// La respuesta en curso. La puede cerrar el corte.
pub struct Respuesta {
    estado: RefCell<Estado>,
    guardada: Guardada,
}

impl Respuesta {
    pub fn esperar_menos(&self, recibir_ms: i32) {
        if let Some(c) = &self.estado.borrow().canal {
            let _ = c.tcp.set_read_timeout(espera(recibir_ms));
        }
    }

    /// Lee el cuerpo trozo a trozo hasta el final, hasta que `f` devuelva `false` o hasta que corten.
    pub fn leer(&self, corte: &Corte, f: &mut dyn FnMut(&[u8]) -> bool) -> Result<()> {
        let mut estado = self.estado.borrow_mut();
        let Estado { canal, cuerpo, reutilizable } = &mut *estado;
        let Some(c) = canal else { return Ok(()) };
        let leido = cuerpo.leer(&mut c.lector, &mut |t| !corte.cortado() && f(t));
        if corte.cortado() {
            *canal = None;
            return Err(Cortado.into());
        }
        if let Err(e) = leido {
            *canal = None;
            bail!("se cortó la respuesta: {}", explicar(&e));
        }
        if cuerpo.terminado()
            && let Some(c) = canal.take()
            && *reutilizable
            && let Ok(mut g) = self.guardada.lock()
        {
            *g = Some(c);
        }
        Ok(())
    }
}

/// El pedido entero, listo para enviar de una vez. `por`: el proxy al que se le da sin cifrar, con la dirección entera.
fn mensaje(d: &Direccion, agente: &str, p: &Pedido, por: Option<&Proxy>) -> Result<Vec<u8>> {
    // Una línea vacía o suelta dentro de las cabeceras colaría otro pedido.
    let sueltas = p.cabeceras.replace("\r\n", "");
    if sueltas.contains(['\r', '\n', '\0']) || p.cabeceras.contains("\r\n\r\n") || p.cabeceras.starts_with("\r\n") {
        bail!("cabeceras no válidas");
    }
    if !p.cabeceras.is_empty() && !p.cabeceras.ends_with("\r\n") {
        bail!("a la última cabecera le falta el final");
    }
    let servidor = if d.servidor.contains(':') { format!("[{}]", d.servidor) } else { d.servidor.clone() };
    let puerto = if d.puerto == if d.segura { 443 } else { 80 } { String::new() } else { format!(":{}", d.puerto) };
    let (donde, al_proxy) = por.map(|x| (format!("http://{servidor}{puerto}"), x.cabecera())).unwrap_or_default();
    let mut m = format!(
        "{} {donde}{} HTTP/1.1\r\nHost: {servidor}{puerto}\r\nUser-Agent: {agente}\r\n{al_proxy}{}",
        p.metodo,
        ruta(p.ruta),
        p.cabeceras
    );
    if !p.cuerpo.is_empty() || p.metodo == "POST" {
        m += &format!("Content-Length: {}\r\n", p.cuerpo.len());
    }
    m += "\r\n";
    let mut m = m.into_bytes();
    m.extend_from_slice(p.cuerpo);
    Ok(m)
}

/// La ruta sin espacios, saltos ni letras fuera de ASCII (van como «%C3%B1»).
fn ruta(r: &str) -> String {
    let mut s = String::with_capacity(r.len() + 1);
    if !r.starts_with('/') {
        s.push('/');
    }
    for b in r.bytes() {
        if b.is_ascii_graphic() {
            s.push(b as char);
        } else {
            s += &format!("%{b:02X}");
        }
    }
    s
}

/// Milisegundos → tiempo de espera; 0 es sin límite.
fn espera(ms: i32) -> Option<Duration> {
    (ms > 0).then(|| Duration::from_millis(ms as u64))
}

fn es_espera(e: &io::Error) -> bool {
    matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock)
}

fn explicar(e: &io::Error) -> String {
    if let Some(e) = cifrado::explicar(e) {
        return e;
    }
    match e.kind() {
        ErrorKind::TimedOut | ErrorKind::WouldBlock => "tardó demasiado en responder".into(),
        ErrorKind::UnexpectedEof => "el servidor cerró la conexión antes de terminar".into(),
        ErrorKind::ConnectionRefused => "no hay nadie escuchando en esa dirección".into(),
        _ => e.to_string(),
    }
}

#[cfg(test)]
mod pruebas;
