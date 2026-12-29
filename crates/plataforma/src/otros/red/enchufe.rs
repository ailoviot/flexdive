//! Abrir la conexión con el servidor y poder cortarla desde otro hilo.

use std::collections::HashMap;
use std::io::{self, BufReader, ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use super::proxy::Proxy;
use crate::red::{Corte, Direccion, Tiempos};

/// Por donde van y vienen los datos: el enchufe tal cual o cifrado.
pub(super) trait Flujo: Read + Write + Send {}
impl<T: Read + Write + Send> Flujo for T {}

/// Las conexiones con un pedido en curso, por su número (nunca 0).
#[derive(Default)]
struct EnCurso {
    ultimo: usize,
    conexiones: HashMap<usize, TcpStream>,
}

static EN_CURSO: LazyLock<Mutex<EnCurso>> = LazyLock::new(Mutex::default);

pub(super) fn apuntar(tcp: &TcpStream) -> io::Result<usize> {
    let copia = tcp.try_clone()?;
    let mut e = EN_CURSO.lock().map_err(|_| io::Error::other("registro de conexiones dañado"))?;
    e.ultimo += 1;
    let h = e.ultimo;
    e.conexiones.insert(h, copia);
    Ok(h)
}

pub(super) fn olvidar(h: usize) -> Option<TcpStream> {
    EN_CURSO.lock().ok()?.conexiones.remove(&h)
}

pub(super) fn cortar(h: usize) {
    if let Some(tcp) = olvidar(h) {
        let _ = tcp.shutdown(Shutdown::Both);
    }
}

/// ¿Sigue abierta una conexión guardada? Si el servidor la cerró mientras tanto, se nota sin enviar nada.
pub(super) fn viva(tcp: &TcpStream) -> bool {
    if tcp.set_nonblocking(true).is_err() {
        return false;
    }
    let abierta = match tcp.peek(&mut [0u8]) {
        Ok(n) => n > 0,
        Err(e) => e.kind() == ErrorKind::WouldBlock,
    };
    tcp.set_nonblocking(false).is_ok() && abierta
}

/// El canal por el que se habla: cifrado si la dirección es https.
pub(super) fn envolver(tcp: &TcpStream, direccion: &Direccion, proxy: Option<&Proxy>) -> io::Result<Box<dyn Flujo>> {
    if direccion.segura {
        if let Some(p) = proxy {
            pedir_paso(tcp, direccion, p)?;
        }
        return Ok(Box::new(super::cifrado::cifrar(tcp.try_clone()?, &direccion.servidor)?));
    }
    Ok(Box::new(tcp.try_clone()?))
}

/// Le pide al proxy un camino hasta el servidor. Lo que pase por él ya va cifrado: el proxy no lo puede leer.
fn pedir_paso(mut tcp: &TcpStream, d: &Direccion, p: &Proxy) -> io::Result<()> {
    let servidor = if d.servidor.contains(':') { format!("[{}]", d.servidor) } else { d.servidor.clone() };
    let m = format!("CONNECT {servidor}:{0} HTTP/1.1\r\nHost: {servidor}:{0}\r\n{1}\r\n", d.puerto, p.cabecera());
    tcp.write_all(m.as_bytes())?;
    // De byte en byte: lo que venga detrás ya es del servidor.
    let e = super::respuesta::encabezado(&mut BufReader::with_capacity(1, tcp), "CONNECT")?;
    match e.codigo {
        200..=299 => Ok(()),
        407 => Err(io::Error::other("el proxy pide usuario y contraseña")),
        c => Err(io::Error::other(format!("el proxy no dejó pasar ({c})"))),
    }
}

enum Aviso {
    Direcciones(io::Result<Vec<SocketAddr>>),
    Conexion(io::Result<TcpStream>),
}

/// Lo que se espera a una dirección antes de probar también la siguiente (RFC 8305): si IPv6 no va, no se nota.
const VENTAJA: Duration = Duration::from_millis(250);

/// Busca el servidor y se conecta. Va en hilos aparte para poder dejarlo al instante si cortan.
pub(super) fn conectar(direccion: &Direccion, proxy: Option<&Proxy>, tiempos: Tiempos, corte: &Corte) -> io::Result<TcpStream> {
    // Los certificados del sistema se leen una vez del disco, que puede ir lento: mientras se busca el servidor.
    let cifrado = if direccion.segura { Some(aparte(super::cifrado::preparado)?) } else { None };
    let (servidor, puerto) = proxy.map_or((&direccion.servidor, direccion.puerto), |p| (&p.servidor, p.puerto));
    let tcp = alcanzar(servidor, puerto, tiempos, corte)?;
    if let Some(c) = cifrado {
        esperar(&c, limite(tiempos.conectar), corte)?;
    }
    Ok(tcp)
}

/// Hace `f` en otro hilo; el resultado llega por el canal, y así esperarlo se puede cortar.
fn aparte<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> io::Result<Receiver<T>> {
    let (avisar, aviso) = channel();
    lanzar(move || {
        let _ = avisar.send(f());
    })?;
    Ok(aviso)
}

/// Hasta cuándo se espera; 0 es sin límite.
fn limite(ms: i32) -> Instant {
    Instant::now() + Duration::from_millis(if ms > 0 { ms as u64 } else { 24 * 3_600_000 })
}

fn alcanzar(servidor: &str, puerto: u16, tiempos: Tiempos, corte: &Corte) -> io::Result<TcpStream> {
    let (avisar, avisos) = channel();
    let (nombre, a) = (servidor.to_string(), avisar.clone());
    lanzar(move || {
        let _ = a.send(Aviso::Direcciones((nombre.as_str(), puerto).to_socket_addrs().map(Iterator::collect)));
    })?;
    let Some(Aviso::Direcciones(direcciones)) = esperar(&avisos, limite(tiempos.resolver), corte)? else {
        return Err(io::Error::new(ErrorKind::TimedOut, "no encontré el servidor a tiempo"));
    };
    let mut pendientes = direcciones?.into_iter();
    let fin = limite(tiempos.conectar);
    let mut en_marcha = 0;
    let mut ultimo = io::Error::new(ErrorKind::NotFound, "el servidor no tiene dirección");
    loop {
        if let Some(d) = pendientes.next() {
            probar(d, fin, avisar.clone())?;
            en_marcha += 1;
        } else if en_marcha == 0 {
            return Err(ultimo);
        }
        let hasta = if pendientes.len() > 0 { fin.min(Instant::now() + VENTAJA) } else { fin };
        match esperar(&avisos, hasta, corte)? {
            Some(Aviso::Conexion(Ok(tcp))) => {
                // Los trozos pequeños salen sin esperar a juntarse.
                let _ = tcp.set_nodelay(true);
                return Ok(tcp);
            }
            Some(Aviso::Conexion(Err(e))) => {
                en_marcha -= 1;
                ultimo = e;
            }
            _ if Instant::now() >= fin => return Err(ErrorKind::TimedOut.into()),
            _ => {}
        }
    }
}

fn probar(d: SocketAddr, fin: Instant, avisar: Sender<Aviso>) -> io::Result<()> {
    let queda = fin.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
    lanzar(move || {
        let _ = avisar.send(Aviso::Conexion(TcpStream::connect_timeout(&d, queda)));
    })
}

fn lanzar(f: impl FnOnce() + Send + 'static) -> io::Result<()> {
    std::thread::Builder::new().name("conectar".into()).spawn(f).map(drop)
}

/// El aviso siguiente, o `None` si se acabó el tiempo. Un corte se nota en 20 ms.
fn esperar<T>(avisos: &Receiver<T>, hasta: Instant, corte: &Corte) -> io::Result<Option<T>> {
    loop {
        if corte.cortado() {
            return Err(io::Error::other("cortado"));
        }
        let queda = hasta.saturating_duration_since(Instant::now());
        match avisos.recv_timeout(queda.min(Duration::from_millis(20))) {
            Ok(a) => return Ok(Some(a)),
            Err(RecvTimeoutError::Timeout) if queda.is_zero() => return Ok(None),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err(io::Error::other("la conexión no respondió")),
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lo_lento_se_deja_al_cortar() {
        // Como leer los certificados con el disco ocupado.
        let lento = aparte(|| std::thread::sleep(Duration::from_secs(3))).unwrap();
        let corte = Corte::default();
        corte.cortar();
        let t = Instant::now();
        assert!(esperar(&lento, limite(0), &corte).is_err());
        assert!(t.elapsed() < Duration::from_millis(100), "{:?}", t.elapsed());
    }
}
