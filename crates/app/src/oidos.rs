//! Trae los oídos que faltan (`nucleo::oidos`): cada archivo se baja aparte, se comprueba y solo entonces ocupa su sitio.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use flate2::read::GzDecoder;
use nucleo::oidos::{Oido, Pieza};
use plataforma::procesos;
use plataforma::red::Corte;

use crate::descargas::reanudar;

/// Baja lo que falte de `oido` a `modelos`. `avance` va de 0 a 1. Bloquea: en su propio hilo.
pub fn bajar(origen: &str, modelos: &Path, oido: Oido, corte: &Corte, avance: &dyn Fn(f64)) -> Result<(), String> {
    let (total, mut antes) = (oido.bytes() as f64, 0u64);
    for p in oido.piezas() {
        if !modelos.join(p.ruta).is_file() {
            pieza(origen, modelos, p, corte, &|van| avance((antes + van) as f64 / total))?;
        }
        antes += p.a_bajar();
        avance(antes as f64 / total);
    }
    Ok(())
}

fn pieza(origen: &str, modelos: &Path, p: &Pieza, corte: &Corte, van: &dyn Fn(u64)) -> Result<(), String> {
    let destino = modelos.join(p.ruta);
    let parcial = modelos.join(format!("{}.parte", p.ruta));
    if let Some(d) = destino.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("no pude crear {}: {e}", d.display()))?;
    }
    reanudar(&p.url(origen), &parcial, p.a_bajar(), corte, van)?;
    if p.comprimida.is_some() {
        let entera = modelos.join(format!("{}.entera", p.ruta));
        let r = descomprimir(&parcial, &entera, p.bytes).and_then(|()| std::fs::rename(&entera, &parcial).map_err(|e| e.to_string()));
        if let Err(e) = r {
            let _ = std::fs::remove_file(&entera);
            return Err(format!("no pude descomprimir {}: {e}", p.nombre));
        }
    }
    let resumen = procesos::sha256(&parcial)?;
    if resumen != p.sha256 {
        // Seguir desde algo dañado no lo arregla: la próxima vez, de cero.
        let _ = std::fs::remove_file(&parcial);
        return Err(format!("{} no coincide con lo publicado (SHA-256 {resumen})", p.nombre));
    }
    std::fs::rename(&parcial, &destino).map_err(|e| format!("no pude poner {}: {e}", destino.display()))
}

/// Nunca escribe más de lo que debe ocupar.
fn descomprimir(comprimida: &Path, entera: &Path, bytes: u64) -> Result<(), String> {
    let de = File::open(comprimida).map_err(|e| e.to_string())?;
    let mut a = File::create(entera).map_err(|e| e.to_string())?;
    std::io::copy(&mut GzDecoder::new(std::io::BufReader::with_capacity(1 << 20, de)).take(bytes), &mut a).map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod pruebas {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    use super::*;

    /// Un servidor que a la primera corta a la mitad y después entrega desde donde le piden.
    fn servidor(datos: &'static [u8], corta: usize) -> (String, Arc<Mutex<Vec<String>>>) {
        let puerta = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", puerta.local_addr().unwrap());
        let vistos = Arc::new(Mutex::new(Vec::new()));
        let v = vistos.clone();
        std::thread::spawn(move || {
            for (n, c) in puerta.incoming().enumerate() {
                let mut c = c.unwrap();
                let mut rango = String::new();
                for l in BufReader::new(c.try_clone().unwrap()).lines().map_while(Result::ok).take_while(|l| !l.is_empty()) {
                    if let Some(r) = l.to_lowercase().strip_prefix("range: bytes=") {
                        rango = r.trim_end_matches('-').to_string();
                    }
                }
                let desde: usize = rango.parse().unwrap_or(0);
                v.lock().unwrap().push(rango);
                let resto = &datos[desde..];
                let codigo = if desde > 0 { "206 Parcial" } else { "200 Bien" };
                let _ = write!(c, "HTTP/1.1 {codigo}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", resto.len());
                let _ = c.write_all(if n == 0 { &resto[..corta] } else { resto });
            }
        });
        (url, vistos)
    }

    #[test]
    fn un_corte_no_pierde_lo_bajado_y_lo_danado_no_se_pone() {
        static DATOS: [u8; 5000] = [7; 5000];
        let base = std::env::temp_dir().join(format!("flexdive-oidos-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let (url, vistos) = servidor(&DATOS, 2000);
        let parcial = base.join("x.parte");
        assert!(reanudar(&format!("{url}/x"), &parcial, 5000, &Corte::default(), &|_| {}).is_err());
        let quedo = std::fs::metadata(&parcial).unwrap().len();
        assert!(quedo > 0, "se perdió lo bajado");
        // El segundo intento sigue donde quedó.
        reanudar(&format!("{url}/x"), &parcial, 5000, &Corte::default(), &|_| {}).unwrap();
        assert_eq!(std::fs::read(&parcial).unwrap(), DATOS);
        assert_eq!(vistos.lock().unwrap().last().unwrap(), &quedo.to_string());
        // Llega entero pero no es lo publicado: ni se pone ni se guarda.
        let p = Pieza { ruta: "sub/m.bin", nombre: "m", bytes: 5000, comprimida: None, sha256: "00" };
        assert!(pieza(&url, &base, &p, &Corte::default(), &|_| {}).unwrap_err().contains("no coincide"));
        assert!(!base.join("sub/m.bin").exists() && !base.join("sub/m.bin.parte").exists());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn lo_comprimido_queda_como_el_original_y_sin_sobras() {
        let original: Vec<u8> = (0..200_000u32).map(|n| (n / 7) as u8).collect();
        let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(&original).unwrap();
        let datos: &'static [u8] = Box::leak(z.finish().unwrap().into_boxed_slice());
        let base = std::env::temp_dir().join(format!("flexdive-oidos-gz-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(base.join("original"), &original).unwrap();
        let sha: &'static str = Box::leak(procesos::sha256(&base.join("original")).unwrap().into_boxed_str());
        let (url, _) = servidor(datos, datos.len());
        let p = Pieza { ruta: "sub/m.bin", nombre: "m.gz", bytes: original.len() as u64, comprimida: Some(datos.len() as u64), sha256: sha };
        pieza(&url, &base, &p, &Corte::default(), &|_| {}).unwrap();
        assert_eq!(std::fs::read(base.join("sub/m.bin")).unwrap(), original);
        assert_eq!(std::fs::read_dir(base.join("sub")).unwrap().count(), 1);
        // Más grande de lo declarado: se corta y no pasa la comprobación.
        let corta = Pieza { ruta: "sub/n.bin", bytes: 1000, ..p };
        assert!(pieza(&url, &base, &corta, &Corte::default(), &|_| {}).is_err());
        assert_eq!(std::fs::read_dir(base.join("sub")).unwrap().count(), 1);
        std::fs::remove_dir_all(&base).unwrap();
    }
}
