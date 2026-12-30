//! El motor que pasa la voz a texto: `oido.exe` (whisper.cpp, local, sin internet) en un proceso aparte que
//! queda abierto mientras dura la conversación. Protocolo por la entrada y la salida estándar:
//! - al arrancar escribe `LISTO` (o `ERROR\t<motivo>`);
//! - recibe u32 n + n muestras f32 (16 kHz mono) + u32 m + m bytes UTF-8 de pista;
//! - contesta `TEXTO\t<prob. de que no haya voz>\t<ms>\t<confianza>\t<texto>`.

use std::ffi::OsStr;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use plataforma::procesos::Consola;
use crate::oido::FalloOido;


/// Un programa del oído abierto: se le pasa audio y contesta con una línea.
pub(crate) struct Proceso {
    hijo: Child,
    entrada: ChildStdin,
    salida: BufReader<ChildStdout>,
}

pub struct Motor(Proceso);

#[derive(Clone, Debug, PartialEq)]
pub struct Transcripcion {
    pub texto: String,
    /// Probabilidad (0 a 1) de que no hubiera voz.
    pub sin_voz: f32,
    pub ms: u32,
    /// Probabilidad media de las palabras elegidas (0 a 1): baja = no lo oyó claro.
    pub confianza: f32,
}

impl Proceso {
    /// Lo arranca y espera a que cargue el modelo (unas décimas de segundo).
    pub(crate) fn lanzar(exe: &Path, argumentos: &[&OsStr]) -> Result<Proceso, FalloOido> {
        let mut hijo = Command::new(exe)
            .args(argumentos)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .sin_ventana()
            .spawn()
            .map_err(|e| FalloOido::Otro(format!("no pude abrir el oído: {e}")))?;
        let entrada = hijo.stdin.take().ok_or(FalloOido::SinMotor)?;
        let mut salida = BufReader::new(hijo.stdout.take().ok_or(FalloOido::SinMotor)?);
        let mut linea = String::new();
        salida.read_line(&mut linea).map_err(|e| FalloOido::Otro(e.to_string()))?;
        let linea = linea.trim();
        if linea != "LISTO" {
            let _ = hijo.kill();
            let motivo = linea.strip_prefix("ERROR\t").unwrap_or(linea);
            return Err(FalloOido::Otro(format!("el oído no arrancó: {motivo}")));
        }
        Ok(Proceso { hijo, entrada, salida })
    }

    pub(crate) fn pedir(&mut self, muestras: &[f32], pista: &str) -> Result<String, FalloOido> {
        let fallo = |e: std::io::Error| FalloOido::Otro(format!("el oído se cerró: {e}"));
        let mut paquete = Vec::with_capacity(8 + muestras.len() * 4 + pista.len());
        paquete.extend_from_slice(&(muestras.len() as u32).to_le_bytes());
        for m in muestras {
            paquete.extend_from_slice(&m.to_le_bytes());
        }
        paquete.extend_from_slice(&(pista.len() as u32).to_le_bytes());
        paquete.extend_from_slice(pista.as_bytes());
        self.entrada.write_all(&paquete).map_err(fallo)?;
        self.entrada.flush().map_err(fallo)?;
        leer_linea(&mut self.salida).map_err(fallo)?.ok_or_else(|| FalloOido::Otro("el oído se cerró".into()))
    }
}

/// Una línea del oído; `None` si se cerró. Whisper a veces corta una letra japonesa o china por la mitad: se quita esa
/// letra y se conserva la frase, en vez de darlo por cerrado.
fn leer_linea(salida: &mut impl BufRead) -> std::io::Result<Option<String>> {
    let mut linea = Vec::new();
    if salida.read_until(b'\n', &mut linea)? == 0 {
        return Ok(None);
    }
    Ok(Some(String::from_utf8_lossy(&linea).replace('\u{FFFD}', "")))
}

impl Drop for Proceso {
    fn drop(&mut self) {
        // Al cerrarle la entrada termina solo; por si acaso, se le da un empujón.
        let _ = self.hijo.kill();
        let _ = self.hijo.wait();
    }
}

impl Motor {
    pub fn arrancar(exe: &Path, modelo: &Path, idioma: &str, hilos: usize) -> Result<Motor, FalloOido> {
        // El modelo es un archivo (Whisper) o una carpeta (los de sherpa-onnx).
        if !exe.is_file() || !modelo.exists() {
            return Err(FalloOido::SinMotor);
        }
        let hilos = hilos.to_string();
        Proceso::lanzar(exe, &[modelo.as_os_str(), idioma.as_ref(), hilos.as_ref()]).map(Motor)
    }

    pub fn transcribir(&mut self, muestras: &[f32], pista: &str) -> Result<Transcripcion, FalloOido> {
        let linea = self.0.pedir(muestras, pista)?;
        leer_respuesta(&linea).ok_or_else(|| FalloOido::Otro(format!("respuesta rara del oído: {}", linea.trim())))
    }
}

fn leer_respuesta(linea: &str) -> Option<Transcripcion> {
    let mut partes = linea.trim_end_matches(['\r', '\n']).splitn(5, '\t');
    if partes.next()? != "TEXTO" {
        return None;
    }
    let sin_voz = partes.next()?.parse().ok()?;
    let ms = partes.next()?.parse().ok()?;
    let confianza = partes.next()?.parse().ok()?;
    Some(Transcripcion { texto: partes.next().unwrap_or("").trim().to_string(), sin_voz, ms, confianza })
}

/// Frases que Whisper se inventa con ruido o silencio (aprendidas de los subtítulos de internet).
const INVENTADAS: &[&str] = &[
    "subtitulos realizados por la comunidad de amara",
    "subtitulos por la comunidad de amara",
    "amara org",
    "subtitulado por",
    "subtitulos en espanol",
    "gracias por ver el video",
    "gracias por ver",
    "suscribete",
    "no olvides suscribirte",
    "thanks for watching",
    "thank you for watching",
    "please subscribe",
    "obrigado por assistir",
    "merci d avoir regarde",
    "sous titrage",
    // Italiano, alemán, hindi, japonés, chino y coreano (las que Whisper suelta con silencio o música).
    "grazie per la visione",
    "sottotitoli a cura di",
    "untertitel im auftrag des zdf",
    "untertitelung im auftrag des zdf",
    "vielen dank furs zuschauen",
    "देखने के लिए धन्यवाद",
    "ご視聴ありがとうございました",
    "チャンネル登録",
    "谢谢观看",
    "谢谢大家观看",
    "请不吝点赞",
    "시청해 주셔서 감사합니다",
    "구독과 좋아요",
];

/// Deja solo lo que de verdad se dijo; `None` si no hay nada que valga como frase.
pub fn limpiar(t: &Transcripcion, pista: &str) -> Option<String> {
    // Muy poca confianza: ruido, otra voz lejana o palabras sueltas mal oídas. (Las frases cortas claras
    // rondan 0,45-0,6; las largas, más de 0,9.)
    if t.sin_voz > 0.6 || t.confianza < 0.3 {
        return None;
    }
    // Fuera las acotaciones: [Música], (risas), *aplausos*, ♪.
    let mut texto = String::with_capacity(t.texto.len());
    let mut acotacion = String::new();
    let mut dentro = 0i32;
    for c in t.texto.chars() {
        match c {
            '[' | '(' => dentro += 1,
            ']' | ')' => dentro = (dentro - 1).max(0),
            // Notas musicales: está sonando música, lo demás no es de fiar.
            '♪' | '♫' => return None,
            '*' => {}
            _ if dentro == 0 => texto.push(c),
            _ => acotacion.push(c),
        }
    }
    // [Música], (music), [Música de fondo]: lo que se oyó era una canción, no una orden.
    let a = nucleo::locales::normalizar(&acotacion);
    if a.contains("music") || a.contains("musica") || a.contains("musique") || a.contains("cancion") {
        return None;
    }
    let texto = texto.split_whitespace().collect::<Vec<_>>().join(" ");
    let texto = texto.trim_matches(|c: char| c == '-' || c == '"' || c == '«' || c == '»' || c.is_whitespace());
    let n = nucleo::locales::normalizar(texto);
    if n.chars().filter(|c| c.is_alphanumeric()).count() < 2 {
        return None;
    }
    if INVENTADAS.iter().any(|f| n.contains(f)) {
        return None;
    }
    // Si repite la pista, no oyó nada claro.
    let p = nucleo::locales::normalizar(pista);
    if n.len() > 12 && p.contains(&n) {
        return None;
    }
    Some(sin_repeticiones(texto))
}

/// Whisper a veces se queda en bucle y repite la misma frase («Cierra la ventana. Cierra la ventana. Cierra la
/// ventana»): se deja una sola vez. Si no hay frases repetidas seguidas, el texto queda tal cual.
pub fn sin_repeticiones(texto: &str) -> String {
    let es_fin = |c: char| matches!(c, '.' | '!' | '?' | '。' | '！' | '？');
    let frases: Vec<&str> = texto.split_inclusive(es_fin).map(str::trim).filter(|f| !f.is_empty()).collect();
    let mut quedan: Vec<&str> = Vec::with_capacity(frases.len());
    let mut repetidas = false;
    for f in frases {
        let igual = quedan.last().is_some_and(|u| {
            nucleo::locales::normalizar(u.trim_end_matches(es_fin))
                == nucleo::locales::normalizar(f.trim_end_matches(es_fin))
        });
        if igual {
            repetidas = true;
        } else {
            quedan.push(f);
        }
    }
    if !repetidas {
        return texto.to_string();
    }
    quedan.join(" ")
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn una_letra_partida_no_cierra_el_oido() {
        let bytes = [&"TEXTO\t0.010\t900\t0.800\t音量を下".as_bytes()[..], &[0xE3, 0x81], b"\nTEXTO\t0.010\t5\t0.900\tsigue\r\n"].concat();
        let mut salida = std::io::BufReader::new(&bytes[..]);
        let primera = leer_respuesta(&leer_linea(&mut salida).unwrap().unwrap()).unwrap();
        assert_eq!(primera.texto, "音量を下");
        let segunda = leer_respuesta(&leer_linea(&mut salida).unwrap().unwrap()).unwrap();
        assert_eq!(segunda.texto, "sigue");
        assert_eq!(leer_linea(&mut salida).unwrap(), None);
    }

    fn t(texto: &str, sin_voz: f32) -> Transcripcion {
        Transcripcion { texto: texto.into(), sin_voz, ms: 500, confianza: 0.9 }
    }

    const PISTA: &str = "Órdenes para Nova, un asistente de escritorio: abre Paint, YouTube, Chrome, Word; dibuja; escribe.";

    #[test]
    fn una_frase_repetida_en_bucle_queda_una_vez() {
        let bucle = "Cierra la ventana de configuración. Cierra la ventana de configuración. Cierra la ventana de configuración. Cierra la ventana de configuración";
        assert_eq!(sin_repeticiones(bucle), "Cierra la ventana de configuración.");
        assert_eq!(limpiar(&t(bucle, 0.0), PISTA).as_deref(), Some("Cierra la ventana de configuración."));
        let normal = "Abre Paint. Dibuja un sol. ¿Me oyes?";
        assert_eq!(sin_repeticiones(normal), normal);
        assert_eq!(sin_repeticiones("Sí. Sí."), "Sí.");
    }

    #[test]
    fn las_inventadas_ya_estan_normalizadas() {
        for f in INVENTADAS {
            assert_eq!(nucleo::locales::normalizar(f), *f, "«{f}» no está normalizada");
        }
        let japones = Transcripcion { texto: "ご視聴ありがとうございました。".into(), sin_voz: 0.1, ms: 500, confianza: 0.9 };
        assert_eq!(limpiar(&japones, PISTA), None);
    }

    #[test]
    fn lee_la_respuesta_del_motor() {
        let r = leer_respuesta("TEXTO\t0.012\t1150\t0.871\t Abre Paint.\r\n");
        assert_eq!(r, Some(Transcripcion { texto: "Abre Paint.".into(), sin_voz: 0.012, ms: 1150, confianza: 0.871 }));
        assert_eq!(leer_respuesta("ERROR\tnada"), None);
    }

    #[test]
    fn deja_lo_que_se_dijo() {
        assert_eq!(limpiar(&t(" Dibuja un círculo rojo en el centro.", 0.0), PISTA).as_deref(), Some("Dibuja un círculo rojo en el centro."));
        assert_eq!(limpiar(&t("Para.", 0.01), PISTA).as_deref(), Some("Para."));
        assert_eq!(limpiar(&t("(risas) Abre YouTube", 0.1), PISTA).as_deref(), Some("Abre YouTube"));
    }

    #[test]
    fn descarta_lo_inventado() {
        assert_eq!(limpiar(&t("Subtítulos realizados por la comunidad de Amara.org", 0.2), PISTA), None);
        assert_eq!(limpiar(&t("¡Gracias por ver el video!", 0.3), PISTA), None);
        assert_eq!(limpiar(&t("[Música]", 0.1), PISTA), None);
        assert_eq!(limpiar(&t("[Música] Un video.", 0.1), PISTA), None);
        assert_eq!(limpiar(&t("♪ de la noche ♪", 0.1), PISTA), None);
        assert_eq!(limpiar(&t("...", 0.1), PISTA), None);
        assert_eq!(limpiar(&t("Abre Paint", 0.9), PISTA), None);
        assert_eq!(limpiar(&t("un asistente de escritorio", 0.1), PISTA), None);
        let dudosa = Transcripcion { texto: "en Alice del Fútbol Profesional".into(), sin_voz: 0.1, ms: 600, confianza: 0.2 };
        assert_eq!(limpiar(&dudosa, PISTA), None);
    }
}
