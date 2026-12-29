use std::io::{Cursor, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use super::respuesta::{Cuerpo, encabezado};
use super::*;
use crate::red::{Cliente, ErrorHttp, Tiempos, es_corte};

fn leer(texto: &str, metodo: &str) -> io::Result<(u32, String, bool)> {
    let mut r = Cursor::new(texto.as_bytes());
    let mut e = encabezado(&mut r, metodo)?;
    let mut s = Vec::new();
    e.cuerpo.leer(&mut r, &mut |t| {
        s.extend_from_slice(t);
        true
    })?;
    assert!(e.cuerpo.terminado());
    Ok((e.codigo, String::from_utf8(s).unwrap(), e.reutilizable))
}

#[test]
fn cuerpos() {
    let ok = |t, m, c, s: &str, r| assert_eq!(leer(t, m).unwrap(), (c, s.to_string(), r), "{t}");
    ok("HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nhola", "GET", 200, "hola", true);
    ok("HTTP/1.1 200 OK\r\ntransfer-encoding: Chunked\r\n\r\n2;x=1\r\nho\r\n2\r\nla\r\n0\r\nX: 1\r\n\r\n", "POST", 200, "hola", true);
    ok("HTTP/1.1 200 OK\r\n\r\nhola", "GET", 200, "hola", false);
    ok("HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 1\r\n\r\nx", "GET", 200, "x", false);
    ok("HTTP/1.0 200 OK\r\nContent-Length: 1\r\n\r\nx", "GET", 200, "x", false);
    ok("HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 201 Creado\r\nContent-Length: 0\r\n\r\n", "POST", 201, "", true);
    ok("HTTP/1.1 200 OK\r\nContent-Length: 99\r\n\r\n", "HEAD", 200, "", true);
    ok("HTTP/1.1 204\r\n\r\n", "POST", 204, "", true);
    ok("HTTP/1.1 200 OK\r\nContent-Length: 9\r\nTransfer-Encoding: chunked\r\n\r\n1\r\nx\r\n0\r\n\r\n", "GET", 200, "x", false);
}

#[test]
fn respuestas_que_no_cuadran() {
    let largo = format!("HTTP/1.1 200 OK\r\nX: {}\r\n\r\n", "a".repeat(70_000));
    for t in [
        "",
        "SSH-2.0-OpenSSH\r\n\r\n",
        "HTTP/2 200\r\n\r\n",
        "HTTP/1.1 abc\r\n\r\n",
        "HTTP/1.1 200 OK\r\nContent-Le",
        "HTTP/1.1 200 OK\r\nContent-Length: -1\r\n\r\n",
        "HTTP/1.1 200 OK\r\nContent-Length: +4\r\n\r\nhola",
        "HTTP/1.1 200 OK\r\nContent-Length: 4\r\nContent-Length: 5\r\n\r\nholas",
        "HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nhola",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip\r\n\r\n",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n+2\r\nho\r\n0\r\n\r\n",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nhola\r\n0\r\n\r\n",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nho\r\n",
        largo.as_str(),
    ] {
        assert!(leer(t, "GET").is_err(), "{}", &t[..t.len().min(80)]);
    }
}

#[test]
fn se_puede_parar_y_seguir() {
    let mut r = Cursor::new(b"3\r\nuno\r\n3\r\ndos\r\n0\r\n\r\n".as_slice());
    let mut c = Cuerpo::Tamano;
    let mut v = Vec::new();
    c.leer(&mut r, &mut |t| {
        v.push(t.to_vec());
        false
    })
    .unwrap();
    assert_eq!((v.len(), c.terminado()), (1, false));
    c.leer(&mut r, &mut |t| {
        v.push(t.to_vec());
        true
    })
    .unwrap();
    assert_eq!((v.concat(), c.terminado()), (b"unodos".to_vec(), true));
}

fn pedido<'a>(ruta: &'a str, cabeceras: &'a str) -> Pedido<'a> {
    Pedido { metodo: "POST", ruta, cabeceras, cuerpo: b"{}", recibir_ms: None }
}

#[test]
fn el_mensaje_no_se_puede_colar() {
    let d = crate::red::partir("http://[::1]:8080/v1").unwrap();
    let m = String::from_utf8(mensaje(&d, "Yo", &pedido("/a ñ\r\nX: 1", "K: v\r\n"), None).unwrap()).unwrap();
    assert_eq!(m, "POST /a%20%C3%B1%0D%0AX:%201 HTTP/1.1\r\nHost: [::1]:8080\r\nUser-Agent: Yo\r\nK: v\r\nContent-Length: 2\r\n\r\n{}");
    for c in ["K: v", "K: v\r\n\r\nGET / HTTP/1.1\r\n", "K: v\nX: y\r\n", "\r\nK: v\r\n"] {
        assert!(mensaje(&d, "Yo", &pedido("/", c), None).is_err(), "{c:?}");
    }
}

/// Lee un pedido entero (encabezado y cuerpo con su tamaño).
fn recibir(s: &mut TcpStream) -> Option<String> {
    let (mut v, mut b) = (Vec::new(), [0u8; 1024]);
    loop {
        let t = String::from_utf8_lossy(&v).into_owned();
        if let Some(i) = t.find("\r\n\r\n") {
            let n = t.lines().find_map(|l| l.strip_prefix("Content-Length: ")).map_or(0, |n| n.parse().unwrap());
            if v.len() >= i + 4 + n {
                return Some(t);
            }
        }
        match s.read(&mut b) {
            Ok(0) | Err(_) => return None,
            Ok(n) => v.extend_from_slice(&b[..n]),
        }
    }
}

/// Un servidor de mentira: `atender` recibe cada conexión con su número (desde 1).
fn servidor(atender: impl Fn(TcpStream, usize) + Send + Sync + 'static) -> (String, Arc<AtomicUsize>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let cuantas = Arc::new(AtomicUsize::new(0));
    let (n, atender) = (cuantas.clone(), Arc::new(atender));
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let (i, a) = (n.fetch_add(1, Ordering::SeqCst) + 1, atender.clone());
            std::thread::spawn(move || a(s, i));
        }
    });
    (url, cuantas)
}

const HOLA: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nhola";

#[test]
fn la_conexion_se_reutiliza() {
    let (url, n) = servidor(|mut s, _| {
        while recibir(&mut s).is_some() {
            s.write_all(HOLA).unwrap();
        }
    });
    let c = Cliente::nuevo(&url).unwrap();
    for _ in 0..5 {
        assert_eq!(c.get("/", "", &Corte::default(), 2_000).unwrap(), b"hola");
    }
    assert_eq!(n.load(Ordering::SeqCst), 1);
}

#[test]
fn si_el_servidor_cerro_abre_otra() {
    // Unas veces se nota antes de enviar; en la tercera, cierra después de recibir el pedido.
    let (url, n) = servidor(|mut s, i| {
        recibir(&mut s);
        s.write_all(HOLA).unwrap();
        if i == 2 {
            recibir(&mut s);
        }
    });
    let c = Cliente::nuevo(&url).unwrap();
    for _ in 0..3 {
        assert_eq!(c.get("/", "", &Corte::default(), 2_000).unwrap(), b"hola");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(n.load(Ordering::SeqCst), 3);
}

#[test]
fn si_tarda_no_se_repite() {
    let (url, n) = servidor(|mut s, _| {
        while recibir(&mut s).is_some_and(|p| p.starts_with("GET /ya")) {
            s.write_all(HOLA).unwrap();
        }
        std::thread::sleep(Duration::from_secs(2));
    });
    let c = Cliente::nuevo(&url).unwrap();
    c.get("/ya", "", &Corte::default(), 2_000).unwrap();
    let e = c.get("/lento", "", &Corte::default(), 200).unwrap_err().to_string();
    assert!(e.contains("tardó demasiado"), "{e}");
    assert_eq!(n.load(Ordering::SeqCst), 1);
}

#[test]
fn el_corte_es_inmediato() {
    // Esperando el encabezado, a mitad del cuerpo y antes de empezar.
    for (ruta, antes) in [("/callado", false), ("/a-medias", false), ("/", true)] {
        let (url, _) = servidor(|mut s, _| {
            if recibir(&mut s).is_some_and(|p| p.contains("/a-medias")) {
                s.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nho\r\n").unwrap();
            }
            std::thread::sleep(Duration::from_secs(5));
        });
        let c = Cliente::nuevo(&url).unwrap();
        let corte = Arc::new(Corte::default());
        if antes {
            corte.cortar();
        }
        let otro = corte.clone();
        let quien = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            let t = Instant::now();
            otro.cortar();
            t
        });
        let r = c.post_trozos(ruta, "", b"{}", &corte, |_| true);
        let fin = Instant::now();
        let demora = fin.saturating_duration_since(quien.join().unwrap());
        assert!(es_corte(&r.unwrap_err()), "{ruta}");
        assert!(demora < Duration::from_millis(100), "{ruta}: {demora:?}");
    }
}

#[test]
fn el_corte_tambien_para_la_conexion() {
    // Una dirección reservada para documentación: nadie contesta.
    let c = Cliente::nuevo("http://192.0.2.1").unwrap();
    let corte = Arc::new(Corte::default());
    let otro = corte.clone();
    let quien = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        let t = Instant::now();
        otro.cortar();
        t
    });
    assert!(es_corte(&c.get("/", "", &corte, 1_000).unwrap_err()));
    let demora = Instant::now().saturating_duration_since(quien.join().unwrap());
    assert!(demora < Duration::from_millis(300), "{demora:?}");
}

#[test]
fn errores_claros() {
    let (url, _) = servidor(|mut s, _| {
        recibir(&mut s);
        s.write_all(b"HTTP/1.1 401 No\r\nContent-Length: 29\r\n\r\n{\"error\":{\"message\":\"clave\"}}").unwrap();
    });
    let e = Cliente::nuevo(&url).unwrap().get("/", "", &Corte::default(), 2_000).unwrap_err();
    assert_eq!(e.downcast_ref::<ErrorHttp>().unwrap().codigo, 401);
    let libre = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let e = Cliente::nuevo(&format!("http://{libre}")).unwrap().get("/", "", &Corte::default(), 2_000).unwrap_err();
    assert!(e.to_string().contains("nadie escuchando"), "{e}");
    let t = Tiempos { resolver: 200, conectar: 200, enviar: 200, recibir: 200 };
    let c = Cliente::con("http://192.0.2.1", Opciones { tiempos: t, ..Opciones::default() }).unwrap();
    assert!(c.get("/", "", &Corte::default(), 200).is_err());
}

#[test]
fn sin_cifrado_al_otro_lado_no_hay_conexion() {
    let (url, _) = servidor(|mut s, _| {
        let _ = s.read(&mut [0u8; 64]);
        let _ = s.write_all(HOLA);
    });
    let e = Cliente::nuevo(&url.replace("http:", "https:")).unwrap().get("/", "", &Corte::default(), 2_000).unwrap_err();
    assert!(e.to_string().contains("conexión segura"), "{e}");
}

#[test]
fn el_corte_tambien_para_el_saludo_del_cifrado() {
    let (url, _) = servidor(|_s, _| std::thread::sleep(Duration::from_secs(5)));
    let c = Cliente::nuevo(&url.replace("http:", "https:")).unwrap();
    let corte = Arc::new(Corte::default());
    let otro = corte.clone();
    let quien = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        let t = Instant::now();
        otro.cortar();
        t
    });
    assert!(es_corte(&c.get("/", "", &corte, 3_000).unwrap_err()));
    let demora = Instant::now().saturating_duration_since(quien.join().unwrap());
    assert!(demora < Duration::from_millis(300), "{demora:?}");
}

#[test]
fn las_redirecciones_no_llevan_la_clave_a_otro() {
    // «localhost» y «127.0.0.1» son el mismo equipo, pero otro nombre: otro dueño.
    let (otro, _) = servidor(|mut s, _| {
        while let Some(p) = recibir(&mut s) {
            let t = if p.contains("Clave") { "CON CLAVE" } else { "sin clave" };
            let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\n{t}");
        }
    });
    let fuera = otro.replace("127.0.0.1", "localhost");
    let (url, n) = servidor(move |mut s, _| {
        while let Some(p) = recibir(&mut s) {
            let (ruta, clave) = (p.split(' ').nth(1).unwrap(), p.contains("Clave: 1"));
            let ir = |c: u32, a: &str| format!("HTTP/1.1 {c} Ve\r\nLocation: {a}\r\nContent-Length: 3\r\n\r\nxyz");
            let r = match ruta {
                "/a" => ir(302, "b?1"),
                "/b?1" => ir(307, "/fin"),
                "/fin" if clave => "HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nhola".into(),
                "/vuelta" => ir(301, "/vuelta"),
                "/fuera" => ir(307, &format!("{fuera}/x")),
                _ => "HTTP/1.1 500 No\r\nContent-Length: 0\r\n\r\n".into(),
            };
            s.write_all(r.as_bytes()).unwrap();
        }
    });
    let c = Cliente::nuevo(&url).unwrap();
    let get = |r: &str| c.get(r, "Clave: 1\r\n", &Corte::default(), 2_000);
    let codigo = |e: anyhow::Error| e.downcast_ref::<ErrorHttp>().map(|e| e.codigo);
    assert_eq!(get("/a").unwrap(), b"hola");
    assert_eq!(n.load(Ordering::SeqCst), 1, "en la misma conexión");
    assert_eq!(get("/fuera").unwrap(), b"sin clave");
    assert_eq!(codigo(get("/vuelta").unwrap_err()), Some(301));
    // Un POST: se repite igual en el mismo servidor; a otro, nunca.
    let post = |r: &str| c.post_trozos(r, "Clave: 1\r\n", b"{}", &Corte::default(), |_| true);
    assert!(post("/b?1").is_ok());
    assert_eq!(codigo(post("/a").unwrap_err()), Some(302));
    assert_eq!(codigo(post("/fuera").unwrap_err()), Some(307));
}

#[test]
fn el_proxy_abre_paso_o_dice_por_que_no() {
    let paso = |respuesta: &'static str| {
        let (url, _) = servidor(move |mut s, _| {
            let p = recibir(&mut s).unwrap();
            assert!(p.starts_with("CONNECT api.com:443 HTTP/1.1\r\nHost: api.com:443\r\n"), "{p}");
            s.write_all(respuesta.as_bytes()).unwrap();
            // Lo cifrado empieza después: aquí no hay nadie que sepa contestarlo.
            let _ = s.read(&mut [0u8; 64]);
            let _ = s.write_all(HOLA);
        });
        let lugar = crate::red::partir(&url).unwrap();
        let proxy = Proxy::leer(&format!("http://{}:{}", lugar.servidor, lugar.puerto)).unwrap();
        let tcp = TcpStream::connect((lugar.servidor.as_str(), lugar.puerto)).unwrap();
        explicar(&enchufe::envolver(&tcp, &crate::red::partir("https://api.com").unwrap(), Some(&proxy)).err().unwrap())
    };
    assert!(paso("HTTP/1.1 200 Va\r\n\r\n").contains("conexión segura"));
    assert!(paso("HTTP/1.1 407 Quien\r\nContent-Length: 0\r\n\r\n").contains("usuario y contraseña"));
    assert!(paso("HTTP/1.1 403 No\r\n\r\n").contains("no dejó pasar (403)"));
}

#[test]
fn sin_cifrar_el_proxy_recibe_la_direccion_entera() {
    let p = Proxy::leer("http://ana:c%40@p:1").unwrap();
    let d = crate::red::partir("http://a.com:81/v1").unwrap();
    let m = String::from_utf8(mensaje(&d, "Yo", &pedido("/v1/x", ""), Some(&p)).unwrap()).unwrap();
    assert!(m.starts_with("POST http://a.com:81/v1/x HTTP/1.1\r\nHost: a.com:81\r\nUser-Agent: Yo\r\nProxy-Authorization: Basic YW5hOmNA\r\n"), "{m}");
}

/// `cargo test -p plataforma servidores_de_verdad -- --ignored --nocapture`
#[test]
#[ignore = "usa internet"]
fn servidores_de_verdad() {
    for (url, dice) in [
        ("https://expired.badssl.com", "caducado"),
        ("https://wrong.host.badssl.com", "otro servidor"),
        ("https://self-signed.badssl.com", "no lo avala nadie"),
        ("https://untrusted-root.badssl.com", "no lo avala nadie"),
        ("https://tls-v1-1.badssl.com:1011", "conexión segura"),
    ] {
        let e = Cliente::nuevo(url).unwrap().get("/", "", &Corte::default(), 8_000).unwrap_err().to_string();
        println!("{url}: {e}");
        assert!(e.contains(dice), "{url}: {e}");
    }
    // Sin clave: basta con que conteste.
    for url in ["https://api.openai.com/v1", "https://api.anthropic.com/v1", "https://api.deepseek.com/v1", "https://openrouter.ai/api/v1"] {
        let c = Cliente::nuevo(url).unwrap();
        for vez in ["primera", "misma conexión"] {
            let t = Instant::now();
            let r = c.get(&c.direccion().recurso("models"), "", &Corte::default(), 8_000);
            let que = match &r {
                Ok(b) => format!("{} bytes", b.len()),
                Err(e) => format!("{}", e.downcast_ref::<ErrorHttp>().unwrap_or_else(|| panic!("{url}: {e}")).codigo),
            };
            println!("{url} ({vez}): {que} en {} ms", t.elapsed().as_millis());
        }
    }
}
