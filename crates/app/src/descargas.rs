//! Traer cosas de internet y dejarlas listas: lo usan los agentes de suscripción y las versiones nuevas de flexDive.
//! En Windows, con el `curl` y el `tar` del sistema; en los demás, por la conexión propia.

use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use plataforma::procesos::{Consola, del_sistema};

/// Lo más que se espera a una descarga o a una instalación (un paquete grande y una conexión lenta).
const LIMITE: Duration = Duration::from_secs(15 * 60);

/// Baja `url` sin `curl`, que Linux no siempre trae: por la conexión de flexDive (sigue redirecciones y usa el proxy).
fn bajar(url: &str, tope: Duration, al_llegar: &mut dyn FnMut(&[u8])) -> Result<(), String> {
    use plataforma::red::{Cliente, Corte};
    let mal = |e: anyhow::Error| format!("no pude traer {url}: {e}");
    let c = Cliente::nuevo(url).map_err(mal)?;
    let d = c.direccion();
    let ruta = if d.consulta.is_empty() { d.ruta.clone() } else { format!("{}?{}", d.ruta, d.consulta) };
    let (inicio, mut tarde) = (Instant::now(), false);
    c.get_trozos(&ruta, "", &Corte::default(), None, |t| {
        al_llegar(t);
        tarde = inicio.elapsed() > tope;
        !tarde
    })
    .map_err(mal)?;
    if tarde { Err("la descarga tardó demasiado".into()) } else { Ok(()) }
}

/// Una página o un archivo pequeño, con el `curl` del sistema (sigue redirecciones; tope de 30 s).
pub fn traer(url: &str) -> Result<Vec<u8>, String> {
    if !cfg!(windows) {
        let mut datos = Vec::new();
        bajar(url, Duration::from_secs(30), &mut |t| datos.extend_from_slice(t))?;
        return Ok(datos);
    }
    let salida = Command::new(del_sistema("curl"))
        .args(["-sSL", "--fail", "--max-time", "30", url])
        .sin_ventana()
        .output()
        .map_err(|e| format!("no pude usar curl: {e}"))?;
    if !salida.status.success() {
        return Err(format!("no pude traer {url}: {}", String::from_utf8_lossy(&salida.stderr).trim()));
    }
    Ok(salida.stdout)
}

/// El tamaño de una descarga en megas, si el servidor lo dice (sin bajarla).
fn tamano(url: &str) -> Option<f64> {
    let salida = Command::new(del_sistema("curl"))
        .args(["-sIL", "--max-time", "15", url])
        .sin_ventana()
        .output()
        .ok()?;
    let texto = String::from_utf8_lossy(&salida.stdout);
    // Con redirecciones vienen varias cabeceras: vale la última.
    texto
        .lines()
        .filter_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim().eq_ignore_ascii_case("content-length").then(|| v.trim().parse::<f64>().ok()).flatten()
        })
        .last()
        .filter(|b| *b > 0.0)
        .map(|b| b / 1_048_576.0)
}

/// Baja `url` a `destino` contando los megas mientras llegan.
pub fn descargar(url: &str, destino: &Path, avance: &dyn Fn(f64, Option<f64>)) -> Result<(), String> {
    if !cfg!(windows) {
        let mut f = std::fs::File::create(destino).map_err(|e| e.to_string())?;
        let (mut bien, mut bytes, mut dicho) = (Ok(()), 0usize, Instant::now());
        bajar(url, LIMITE, &mut |t| {
            if bien.is_ok() {
                bien = std::io::Write::write_all(&mut f, t);
            }
            bytes += t.len();
            if dicho.elapsed() > Duration::from_millis(400) {
                dicho = Instant::now();
                avance(bytes as f64 / 1_048_576.0, None);
            }
        })?;
        return bien.map_err(|e| e.to_string());
    }
    let total = tamano(url);
    let mut hijo = Command::new(del_sistema("curl"))
        .args(["-sSL", "--fail", "--retry", "2", "-o"])
        .arg(destino)
        .arg(url)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .sin_ventana()
        .spawn()
        .map_err(|e| format!("no pude usar curl: {e}"))?;
    let inicio = Instant::now();
    loop {
        if let Some(estado) = hijo.try_wait().map_err(|e| e.to_string())? {
            if !estado.success() {
                let mut error = String::new();
                if let Some(mut e) = hijo.stderr.take() {
                    let _ = std::io::Read::read_to_string(&mut e, &mut error);
                }
                return Err(format!("la descarga falló: {}", error.trim()));
            }
            return Ok(());
        }
        if inicio.elapsed() > LIMITE {
            let _ = hijo.kill();
            return Err("la descarga tardó demasiado".into());
        }
        let megas = std::fs::metadata(destino).map(|m| m.len() as f64 / 1_048_576.0).unwrap_or(0.0);
        avance(megas, total);
        thread::sleep(Duration::from_millis(400));
    }
}

/// Baja `url` a `parcial` desde donde se quedó la vez anterior, hasta tener `bytes`. `al_llegar`: los bytes que hay ya.
/// Un corte (de internet, de la persona o del equipo) no pierde lo bajado.
pub fn reanudar(url: &str, parcial: &Path, bytes: u64, corte: &plataforma::red::Corte, al_llegar: &dyn Fn(u64)) -> Result<(), String> {
    use plataforma::red::Cliente;
    /// Sin que llegue nada en este tiempo, la conexión está muerta.
    const SIN_LLEGAR_MS: i32 = 30_000;
    let mal = |e: anyhow::Error| format!("no pude traer {url}: {e}");
    let mut hay = std::fs::metadata(parcial).map_or(0, |m| m.len());
    if hay > bytes {
        std::fs::remove_file(parcial).map_err(|e| e.to_string())?;
        hay = 0;
    }
    if hay < bytes {
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(parcial).map_err(|e| e.to_string())?;
        let c = Cliente::nuevo(url).map_err(mal)?;
        let desde = if hay > 0 { format!("Range: bytes={hay}-\r\n") } else { String::new() };
        let (mut bien, ruta) = (Ok(()), c.direccion().ruta.clone());
        c.get_trozos(&ruta, &desde, corte, Some(SIN_LLEGAR_MS), |t| {
            bien = std::io::Write::write_all(&mut f, t);
            hay += t.len() as u64;
            al_llegar(hay);
            bien.is_ok() && hay <= bytes
        })
        .map_err(mal)?;
        bien.map_err(|e| format!("no pude guardar {}: {e}", parcial.display()))?;
    }
    if hay == bytes { Ok(()) } else { Err(format!("llegaron {hay} bytes de {bytes}")) }
}

/// Descomprime `archivo` en `carpeta` con el `tar` del sistema.
pub fn descomprimir(archivo: &Path, carpeta: &Path) -> Result<(), String> {
    let mut c = Command::new(del_sistema("tar"));
    c.arg("-xf").arg(archivo).arg("-C").arg(carpeta);
    esperar(c, "tar", &|_| {})
}

/// Corre un programa sin ventana hasta que termina, avisando los segundos que lleva.
pub fn esperar(mut c: Command, que: &str, avance: &dyn Fn(u64)) -> Result<(), String> {
    let mut hijo = c
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .sin_ventana()
        .spawn()
        .map_err(|e| format!("no pude usar {que}: {e}"))?;
    // El error se lee mientras corre (si no, un error largo llenaría la tubería y lo trabaría).
    let errores = hijo.stderr.take();
    let lector = thread::spawn(move || {
        let mut t = String::new();
        if let Some(mut e) = errores {
            let _ = std::io::Read::read_to_string(&mut e, &mut t);
        }
        t
    });
    let inicio = Instant::now();
    loop {
        if let Some(estado) = hijo.try_wait().map_err(|e| e.to_string())? {
            let error = lector.join().unwrap_or_default();
            if estado.success() {
                return Ok(());
            }
            let ultima = error.lines().rev().map(str::trim).find(|l| !l.is_empty()).unwrap_or("sin detalle").to_string();
            return Err(format!("{que} falló: {ultima}"));
        }
        if inicio.elapsed() > LIMITE {
            let _ = hijo.kill();
            return Err(format!("{que} tardó demasiado"));
        }
        avance(inicio.elapsed().as_secs());
        thread::sleep(Duration::from_millis(500));
    }
}
