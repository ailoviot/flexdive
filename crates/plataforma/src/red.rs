//! Cliente HTTP mínimo: cada sistema pone el transporte (en Windows, WinHTTP, que respeta el proxy del sistema).
//!
//! - Una sesión y una conexión por servidor que se reutilizan: la conexión queda abierta entre pedidos (keep-alive), así
//!   cada vuelta al modelo se ahorra el saludo TCP y TLS.
//! - El cuerpo se lee por líneas a medida que llega (para SSE), y un `Corte` lo corta al instante desde otro hilo.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Result, bail};

use crate::so::red as so;

/// Una dirección base ya partida: `https://api.openai.com/v1` → servidor, puerto y ruta `/v1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Direccion {
    pub segura: bool,
    pub servidor: String,
    pub puerto: u16,
    /// Ruta base sin la barra final («/v1»; vacía si no hay).
    pub ruta: String,
    /// Lo que va tras «?» (Azure lo usa para `api-version`); vacío si no hay.
    pub consulta: String,
}

impl Direccion {
    /// La ruta de un recurso bajo la base: `recurso("/chat/completions")` → «/v1/chat/completions».
    pub fn recurso(&self, recurso: &str) -> String {
        let mut r = format!("{}/{}", self.ruta, recurso.trim_start_matches('/'));
        if !self.consulta.is_empty() {
            r.push(if r.contains('?') { '&' } else { '?' });
            r.push_str(&self.consulta);
        }
        r
    }
}

impl Direccion {
    /// ¿El servidor es este PC o está en tu red (LM Studio, Ollama…)?
    pub fn es_de_casa(&self) -> bool {
        use std::net::IpAddr;
        let s = self.servidor.trim_matches(['[', ']']).to_ascii_lowercase();
        match s.parse::<IpAddr>() {
            Ok(IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
            Ok(IpAddr::V6(ip)) => ip.is_loopback(),
            Err(_) => s == "localhost" || s.ends_with(".local") || !s.contains('.'),
        }
    }
}

/// Parte una dirección `http(s)://servidor[:puerto][/ruta][?consulta]`.
pub fn partir(url: &str) -> Result<Direccion> {
    let u = url.trim();
    let minus = u.to_ascii_lowercase();
    let (segura, resto) = if minus.starts_with("https://") {
        (true, &u[8..])
    } else if minus.starts_with("http://") {
        (false, &u[7..])
    } else {
        bail!("la dirección debe empezar por http:// o https:// («{u}»)");
    };
    let (sin_consulta, consulta) = match resto.split_once('?') {
        Some((a, c)) => (a, c.to_string()),
        None => (resto, String::new()),
    };
    let (autoridad, ruta) = match sin_consulta.find('/') {
        Some(i) => (&sin_consulta[..i], &sin_consulta[i..]),
        None => (sin_consulta, ""),
    };
    // Sin usuario ni contraseña en la dirección.
    let autoridad = autoridad.rsplit_once('@').map_or(autoridad, |(_, a)| a);
    let (servidor, puerto) = if let Some(v6) = autoridad.strip_prefix('[') {
        let (dentro, tras) = v6.split_once(']').ok_or_else(|| anyhow::anyhow!("dirección IPv6 sin «]» («{u}»)"))?;
        (dentro.to_string(), tras.strip_prefix(':').unwrap_or(""))
    } else {
        match autoridad.rsplit_once(':') {
            Some((s, p)) => (s.to_string(), p),
            None => (autoridad.to_string(), ""),
        }
    };
    if servidor.is_empty() {
        bail!("falta el servidor en la dirección («{u}»)");
    }
    let puerto = if puerto.is_empty() {
        if segura { 443 } else { 80 }
    } else {
        puerto.parse::<u16>().map_err(|_| anyhow::anyhow!("puerto no válido en la dirección («{u}»)"))?
    };
    Ok(Direccion { segura, servidor, puerto, ruta: ruta.trim_end_matches('/').to_string(), consulta })
}

/// El servidor respondió con un código que no es 2xx.
#[derive(Debug, Clone)]
pub struct ErrorHttp {
    pub codigo: u32,
    pub cuerpo: String,
}

impl std::fmt::Display for ErrorHttp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "el servidor respondió {}: {}", self.codigo, mensaje_de_error(&self.cuerpo))
    }
}

impl std::error::Error for ErrorHttp {}

/// El mensaje legible de un cuerpo de error (`{"error":{"message":…}}` y variantes), o el cuerpo recortado.
pub fn mensaje_de_error(cuerpo: &str) -> String {
    let v = serde_json::from_str::<serde_json::Value>(cuerpo.trim()).ok();
    let de_json = v.as_ref().and_then(|v| {
        let e = v.get("error").unwrap_or(v);
        e.get("message")
            .or_else(|| e.get("detail"))
            .or_else(|| e.get("msg"))
            .and_then(|m| m.as_str())
            .map(str::to_string)
            .or_else(|| e.as_str().map(str::to_string))
            .or_else(|| v.get("message").and_then(|m| m.as_str()).map(str::to_string))
    });
    let m = de_json.unwrap_or_else(|| cuerpo.trim().to_string());
    let m = m.split_whitespace().collect::<Vec<_>>().join(" ");
    if m.chars().count() > 300 { m.chars().take(300).collect::<String>() + "…" } else { m }
}

/// Se cortó a propósito (un freno), no es un fallo de la red.
#[derive(Debug, Clone, Copy)]
pub struct Cortado;

impl std::fmt::Display for Cortado {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("cortado")
    }
}

impl std::error::Error for Cortado {}

/// Para cortar desde otro hilo el pedido en curso (y los que vengan después con el mismo corte).
/// Cerrar el pedido mientras otro hilo espera en él hace volver esa lectura al momento.
#[derive(Default)]
pub struct Corte {
    cortado: AtomicBool,
    /// El manejador del pedido en curso (0 si no hay ninguno).
    pedido: Mutex<usize>,
}

impl Corte {
    pub fn cortar(&self) {
        self.cortado.store(true, Ordering::SeqCst);
        let h = self.pedido.lock().map(|mut p| std::mem::take(&mut *p)).unwrap_or(0);
        if h != 0 {
            so::cerrar(h);
        }
    }

    pub fn cortado(&self) -> bool {
        self.cortado.load(Ordering::SeqCst)
    }

    /// Queda como dueño del pedido; `false` si ya estaba cortado (el pedido no se debe hacer).
    pub(crate) fn tomar(&self, h: usize) -> bool {
        let Ok(mut p) = self.pedido.lock() else { return false };
        if self.cortado() {
            return false;
        }
        *p = h;
        true
    }

    /// Cierra el pedido en curso, si nadie lo cortó antes.
    pub(crate) fn terminar(&self) {
        let h = self.pedido.lock().map(|mut p| std::mem::take(&mut *p)).unwrap_or(0);
        if h != 0 {
            so::soltar(h);
        }
    }
}

/// Parte en líneas lo que va llegando (sin el «\r\n»). Una línea partida entre dos trozos espera al siguiente.
#[derive(Default)]
pub struct Lineas {
    pendiente: Vec<u8>,
}

impl Lineas {
    pub fn empujar(&mut self, trozo: &[u8]) -> Vec<String> {
        self.pendiente.extend_from_slice(trozo);
        let mut salida = Vec::new();
        let mut inicio = 0;
        while let Some(p) = self.pendiente[inicio..].iter().position(|&b| b == b'\n') {
            let fin = inicio + p;
            let mut l = &self.pendiente[inicio..fin];
            if l.last() == Some(&b'\r') {
                l = &l[..l.len() - 1];
            }
            salida.push(String::from_utf8_lossy(l).into_owned());
            inicio = fin + 1;
        }
        self.pendiente.drain(..inicio);
        salida
    }

    /// La última línea, si el cuerpo no terminó en salto de línea.
    pub fn resto(&mut self) -> Option<String> {
        let mut l = std::mem::take(&mut self.pendiente);
        if l.last() == Some(&b'\r') {
            l.pop();
        }
        (!l.is_empty()).then(|| String::from_utf8_lossy(&l).into_owned())
    }
}

/// Tiempos de espera en milisegundos.
#[derive(Clone, Copy, Debug)]
pub struct Tiempos {
    pub resolver: i32,
    pub conectar: i32,
    pub enviar: i32,
    /// Entre trozo y trozo de la respuesta.
    pub recibir: i32,
}

#[derive(Clone, Debug)]
pub struct Opciones {
    /// Con qué nombre se presenta.
    pub agente: &'static str,
    pub tiempos: Tiempos,
    /// Va a hacer muchos pedidos: un fallo se repite una vez (la conexión guardada podía estar muerta porque el servidor la
    /// cerró por inactividad) y la conexión se deja lista para el siguiente.
    pub muchos: bool,
}

impl Default for Opciones {
    /// Para un modelo de IA. Recibir es largo: uno que razona puede tardar en soltar el primer trozo.
    fn default() -> Self {
        Opciones {
            agente: "flexDive",
            tiempos: Tiempos { resolver: 10_000, conectar: 10_000, enviar: 30_000, recibir: 180_000 },
            muchos: true,
        }
    }
}

/// Lo que se le pide al servidor.
pub(crate) struct Pedido<'a> {
    pub metodo: &'a str,
    pub ruta: &'a str,
    /// «Nombre: valor\r\n» por cada una.
    pub cabeceras: &'a str,
    pub cuerpo: &'a [u8],
    /// Otro tiempo de espera para recibir.
    pub recibir_ms: Option<i32>,
}

/// Un servidor con su sesión y su conexión abiertas, para hacerle muchos pedidos seguidos.
pub struct Cliente {
    direccion: Direccion,
    conexion: so::Conexion,
    muchos: bool,
}

/// Lo que se lee, como mucho, de una respuesta de error.
const TOPE_ERROR: usize = 64 * 1024;

impl Cliente {
    pub fn nuevo(url_base: &str) -> Result<Cliente> {
        Self::con(url_base, Opciones::default())
    }

    pub fn con(url_base: &str, opciones: Opciones) -> Result<Cliente> {
        let direccion = partir(url_base)?;
        let muchos = opciones.muchos;
        let conexion = so::Conexion::abrir(&direccion, opciones)?;
        Ok(Cliente { direccion, conexion, muchos })
    }

    pub fn direccion(&self) -> &Direccion {
        &self.direccion
    }

    /// Hace el pedido y entrega el cuerpo trozo a trozo a `por_trozo` (que devuelve `false` para dejar de leer).
    /// Con un código que no es 2xx devuelve `ErrorHttp` con el cuerpo; si cortan, `Cortado`.
    fn pedir(&self, pedido: &Pedido, corte: &Corte, mut por_trozo: impl FnMut(&[u8]) -> bool) -> Result<()> {
        let (respuesta, codigo) = self.conexion.enviar(pedido, corte)?;
        let r = if (200..300).contains(&codigo) {
            let mut seguir = true;
            let r = respuesta.leer(corte, &mut |t| {
                seguir = por_trozo(t);
                seguir
            });
            if r.is_ok() && !seguir && self.muchos {
                // Ya no hace falta nada más («[DONE]»), pero se lee lo que quede (el cierre del cuerpo): así la conexión
                // sirve para la vuelta siguiente. Sin esperar mucho, por si el servidor no lo cierra.
                respuesta.esperar_menos(2_000);
                let mut resto = 0usize;
                let _ = respuesta.leer(corte, &mut |t| {
                    resto += t.len();
                    resto < 64 * 1024
                });
            }
            r
        } else {
            let mut cuerpo = Vec::new();
            respuesta
                .leer(corte, &mut |t| {
                    cuerpo.extend_from_slice(t);
                    cuerpo.len() < TOPE_ERROR
                })
                .and_then(|()| Err(ErrorHttp { codigo, cuerpo: String::from_utf8_lossy(&cuerpo).into_owned() }.into()))
        };
        corte.terminar();
        r
    }

    /// POST; la respuesta llega línea a línea.
    pub fn post_lineas(
        &self,
        ruta: &str,
        cabeceras: &str,
        cuerpo: &[u8],
        corte: &Corte,
        mut por_linea: impl FnMut(&str) -> bool,
    ) -> Result<()> {
        let mut lineas = Lineas::default();
        let mut seguir = true;
        self.post_trozos(ruta, cabeceras, cuerpo, corte, |trozo| {
            for l in lineas.empujar(trozo) {
                if seguir {
                    seguir = por_linea(&l);
                }
            }
            seguir
        })?;
        if seguir && let Some(l) = lineas.resto() {
            por_linea(&l);
        }
        Ok(())
    }

    /// POST; la respuesta llega a trozos, según va llegando (el audio de una voz).
    pub fn post_trozos(
        &self,
        ruta: &str,
        cabeceras: &str,
        cuerpo: &[u8],
        corte: &Corte,
        por_trozo: impl FnMut(&[u8]) -> bool,
    ) -> Result<()> {
        self.pedir(&Pedido { metodo: "POST", ruta, cabeceras, cuerpo, recibir_ms: None }, corte, por_trozo)
    }

    /// HEAD (solo para abrir la conexión de antemano); devuelve el código.
    pub fn cabeza(&self, ruta: &str, cabeceras: &str, corte: &Corte, espera_ms: i32) -> Result<u32> {
        let pedido = Pedido { metodo: "HEAD", ruta, cabeceras, cuerpo: &[], recibir_ms: Some(espera_ms) };
        let (respuesta, codigo) = self.conexion.enviar(&pedido, corte)?;
        let r = respuesta.leer(corte, &mut |_| true);
        corte.terminar();
        r.map(|_| codigo)
    }

    /// GET; devuelve el cuerpo.
    pub fn get(&self, ruta: &str, cabeceras: &str, corte: &Corte, espera_ms: i32) -> Result<Vec<u8>> {
        self.get_hasta(ruta, cabeceras, corte, Some(espera_ms), |cuerpo| cuerpo.len() >= 8 << 20)
    }

    /// GET que deja de leer cuando lo que va llegando ya basta.
    pub fn get_hasta(
        &self,
        ruta: &str,
        cabeceras: &str,
        corte: &Corte,
        espera_ms: Option<i32>,
        mut basta: impl FnMut(&[u8]) -> bool,
    ) -> Result<Vec<u8>> {
        let mut cuerpo = Vec::new();
        self.get_trozos(ruta, cabeceras, corte, espera_ms, |t| {
            cuerpo.extend_from_slice(t);
            !basta(&cuerpo)
        })?;
        Ok(cuerpo)
    }

    /// GET; la respuesta llega a trozos y no se guarda en memoria (una descarga grande).
    pub fn get_trozos(
        &self,
        ruta: &str,
        cabeceras: &str,
        corte: &Corte,
        espera_ms: Option<i32>,
        por_trozo: impl FnMut(&[u8]) -> bool,
    ) -> Result<()> {
        self.pedir(&Pedido { metodo: "GET", ruta, cabeceras, cuerpo: &[], recibir_ms: espera_ms }, corte, por_trozo)
    }
}

/// ¿El error es un corte a propósito?
pub fn es_corte(e: &anyhow::Error) -> bool {
    e.is::<Cortado>()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn parte_direcciones() {
        let d = partir("https://api.openai.com/v1/").unwrap();
        assert_eq!(d, Direccion { segura: true, servidor: "api.openai.com".into(), puerto: 443, ruta: "/v1".into(), consulta: "".into() });
        assert_eq!(d.recurso("/chat/completions"), "/v1/chat/completions");
        let d = partir("http://127.0.0.1:11434/v1").unwrap();
        assert_eq!((d.segura, d.servidor.as_str(), d.puerto, d.ruta.as_str()), (false, "127.0.0.1", 11434, "/v1"));
        let d = partir("HTTP://localhost").unwrap();
        assert_eq!((d.puerto, d.recurso("models").as_str()), (80, "/models"));
        for (url, casa) in [("http://127.0.0.1:1234/v1", true), ("http://192.168.1.5/v1", true), ("http://mipc:11434", true), ("http://api.ejemplo.com/v1", false), ("http://8.8.8.8", false)] {
            assert_eq!(partir(url).unwrap().es_de_casa(), casa, "{url}");
        }
        let d = partir("http://[::1]:8080/api").unwrap();
        assert_eq!((d.servidor.as_str(), d.puerto, d.ruta.as_str()), ("::1", 8080, "/api"));
        let d = partir("https://x.openai.azure.com/openai/deployments/d?api-version=2024-10-21").unwrap();
        assert_eq!(d.recurso("chat/completions"), "/openai/deployments/d/chat/completions?api-version=2024-10-21");
        assert!(partir("api.openai.com/v1").is_err());
        assert!(partir("http://servidor:99999").is_err());
        assert!(partir("https:///v1").is_err());
    }

    #[test]
    fn lineas_partidas_entre_trozos() {
        let mut l = Lineas::default();
        assert_eq!(l.empujar(b"data: {\"a\""), Vec::<String>::new());
        assert_eq!(l.empujar(b":1}\r\n\r\ndata: [DO"), vec!["data: {\"a\":1}".to_string(), String::new()]);
        assert_eq!(l.empujar(b"NE]\n"), vec!["data: [DONE]".to_string()]);
        assert_eq!(l.resto(), None);
        // Una letra de varios bytes partida entre dos trozos llega entera.
        let texto = "ñandú\n".as_bytes();
        assert!(l.empujar(&texto[..1]).is_empty());
        assert_eq!(l.empujar(&texto[1..]), vec!["ñandú".to_string()]);
        l.empujar(b"sin salto");
        assert_eq!(l.resto().as_deref(), Some("sin salto"));
    }

    #[test]
    fn mensajes_de_error_legibles() {
        assert_eq!(mensaje_de_error(r#"{"error":{"message":"Incorrect API key","type":"x"}}"#), "Incorrect API key");
        assert_eq!(mensaje_de_error(r#"{"error":"model not found"}"#), "model not found");
        assert_eq!(mensaje_de_error(r#"{"detail":"Not Found"}"#), "Not Found");
        assert_eq!(mensaje_de_error("Bad\n  gateway"), "Bad gateway");
        let e = ErrorHttp { codigo: 401, cuerpo: r#"{"error":{"message":"clave"}}"#.into() };
        assert_eq!(e.to_string(), "el servidor respondió 401: clave");
    }
}
