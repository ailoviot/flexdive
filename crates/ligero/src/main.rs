//! El oído ligero: TinyASR en CPU, en tu PC y sin internet. Carga un grupo de idiomas (30-40 MB) una vez y transcribe cada
//! frase que le pase flexDive. Va aparte, como los otros oídos: si algo sale mal, flexDive sigue.
//!
//! Uso: `ligero <modelo.tzf.gz> <idioma> <hilos>`. Protocolo (binario, little-endian), repetido por cada frase:
//! - entrada: u32 n, n muestras f32 (16 kHz, mono), u32 m, m bytes de pista (aquí no se usan);
//! - salida: `TEXTO\t<prob. de que no sea voz>\t<ms>\t<confianza 0-1>\t<texto>`.
//!
//! Al arrancar escribe `LISTO` o `ERROR\t<motivo>`. Termina cuando se cierra la entrada.

use std::fs::File;
use std::io::{self, BufReader, Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use flate2::read::GzDecoder;
use tinyasr::Recognizer;

/// Lo más largo que se acepta (2 minutos y 64 KB de pista): más que eso es una entrada dañada.
const MAX_MUESTRAS: u32 = 120 * tinyasr::SAMPLE_RATE;
const MAX_PISTA: u32 = 64 * 1024;
/// Los modelos rondan los 50 MB: uno que se expanda a más está dañado.
const MAX_MODELO: u64 = 200 << 20;
/// Menos de una décima de segundo no es una palabra.
const MIN_MUESTRAS: usize = 1_600;
/// Por debajo no es voz: lo dicho no bajó de 0,55 y con ruido se inventó alguna palabra suelta, nunca por encima de 0,35.
const CONFIANZA_MINIMA: f32 = 0.45;

fn main() -> ExitCode {
    let mut salida = io::stdout().lock();
    let r = preparar().and_then(|oido| {
        escribir(&mut salida, "LISTO")?;
        let mut entrada = io::stdin().lock();
        while let Some(audio) = leer_audio(&mut entrada).map_err(|e| e.to_string())? {
            let inicio = Instant::now();
            let (texto, confianza) = if audio.len() < MIN_MUESTRAS { Default::default() } else { oido.recognize(&audio) };
            escribir(&mut salida, &respuesta(&texto, confianza, inicio.elapsed().as_millis()))?;
        }
        Ok(())
    });
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = escribir(&mut salida, &format!("ERROR\t{}", en_una_linea(&e)));
            ExitCode::FAILURE
        }
    }
}

fn preparar() -> Result<Recognizer, String> {
    let argumentos: Vec<_> = std::env::args_os().skip(1).collect();
    let [modelo, idioma, hilos] = argumentos.as_slice() else {
        return Err("uso: ligero <modelo.tzf.gz> <idioma> <hilos>".into());
    };
    let hilos = hilos.to_str().and_then(|h| h.parse().ok()).unwrap_or(1);
    cargar(Path::new(modelo), &idioma.to_string_lossy(), hilos)
}

/// El modelo se guarda comprimido (ocupa un cuarto menos) y se expande en memoria.
fn cargar(modelo: &Path, idioma: &str, hilos: usize) -> Result<Recognizer, String> {
    let archivo = File::open(modelo).map_err(|e| format!("no pude abrir el modelo: {e}"))?;
    let mut tzf = Vec::new();
    GzDecoder::new(BufReader::with_capacity(1 << 20, archivo))
        .take(MAX_MODELO)
        .read_to_end(&mut tzf)
        .map_err(|e| format!("el modelo está dañado: {e}"))?;
    Recognizer::load(&tzf, idioma, hilos)
}

/// El audio de la siguiente frase; `None` cuando flexDive cierra la entrada.
fn leer_audio(entrada: &mut impl Read) -> io::Result<Option<Vec<f32>>> {
    let n = match leer_numero(entrada) {
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        n => n?,
    };
    if n > MAX_MUESTRAS {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "audio demasiado largo"));
    }
    let mut bytes = vec![0; n as usize * 4];
    entrada.read_exact(&mut bytes)?;
    let pista = leer_numero(entrada)?;
    if pista > MAX_PISTA {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "pista demasiado larga"));
    }
    io::copy(&mut entrada.take(pista.into()), &mut io::sink())?;
    Ok(Some(bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).map(|m| if m.is_finite() { m } else { 0.0 }).collect()))
}

fn leer_numero(entrada: &mut impl Read) -> io::Result<u32> {
    let mut b = [0; 4];
    entrada.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn respuesta(texto: &str, confianza: f32, ms: u128) -> String {
    let texto = en_una_linea(texto);
    let sin_voz = if texto.is_empty() || confianza < CONFIANZA_MINIMA { 1 } else { 0 };
    format!("TEXTO\t{sin_voz}.000\t{ms}\t{confianza:.3}\t{texto}")
}

/// El protocolo es una línea por frase, separada por tabuladores.
fn en_una_linea(texto: &str) -> String {
    texto.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn escribir(salida: &mut impl Write, linea: &str) -> Result<(), String> {
    writeln!(salida, "{linea}").and_then(|()| salida.flush()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn paquete(muestras: &[f32], pista: &[u8]) -> Vec<u8> {
        let mut b = (muestras.len() as u32).to_le_bytes().to_vec();
        muestras.iter().for_each(|m| b.extend(m.to_le_bytes()));
        b.extend((pista.len() as u32).to_le_bytes());
        b.extend(pista);
        b
    }

    #[test]
    fn lee_una_frase_tras_otra_y_se_salta_la_pista() {
        let todo = [paquete(&[0.5, f32::NAN], "Órdenes".as_bytes()), paquete(&[-1.0], b"")].concat();
        let mut e = &todo[..];
        assert_eq!(leer_audio(&mut e).unwrap(), Some(vec![0.5, 0.0]));
        assert_eq!(leer_audio(&mut e).unwrap(), Some(vec![-1.0]));
        assert_eq!(leer_audio(&mut e).unwrap(), None);
    }

    #[test]
    fn una_entrada_danada_no_pide_memoria_de_mas() {
        assert!(leer_audio(&mut &u32::MAX.to_le_bytes()[..]).is_err());
        assert!(leer_audio(&mut &paquete(&[0.0; 4], b"")[..9]).is_err());
    }

    #[test]
    fn contesta_en_una_sola_linea() {
        assert_eq!(respuesta(" hola\n\tmundo ", 0.8, 23), "TEXTO\t0.000\t23\t0.800\thola mundo");
        assert_eq!(respuesta("はい", 0.347, 5), "TEXTO\t1.000\t5\t0.347\tはい");
        assert_eq!(respuesta("", 0.0, 1), "TEXTO\t1.000\t1\t0.000\t");
    }

    #[test]
    fn un_modelo_que_no_esta_o_no_lo_es_da_un_motivo() {
        assert!(cargar(Path::new("no-existe.tzf.gz"), "es", 1).is_err());
        assert!(cargar(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")), "es", 1).is_err());
    }
}
