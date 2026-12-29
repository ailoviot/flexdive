//! La voz de Fish Audio (s3-pro): la más humana, por internet y de pago (≈ 15 USD por millón de letras).
//! El audio llega por partes (PCM de 16 bits) y suena mientras sigue llegando.
//! La clave no va en la configuración: se guarda en la variable de usuario `FLEXDIVE_FISH_CLAVE` (desde el panel
//! de ajustes o a mano).

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use anyhow::{Result, anyhow, bail};
use plataforma::red::{Cliente, Corte, ErrorHttp, Opciones, Tiempos};
use plataforma::secretos;
use crate::so::altavoz::Altavoz;

/// El nombre de la variable de usuario con la clave.
pub const VARIABLE_CLAVE: &str = "FLEXDIVE_FISH_CLAVE";
const SERVIDOR: &str = "https://api.fish.audio";
const HZ: u32 = 44_100;

#[derive(Clone, Debug, PartialEq)]
pub struct AjustesFish {
    pub clave: String,
    /// El id de una voz de Fish Audio (`reference_id`); vacío = la de Fish por defecto.
    pub voz: String,
    /// "s3-pro" (de pago) o "s3-pro-free" (pruebas, mientras exista).
    pub modelo: String,
    pub velocidad: f32,
}

/// La clave guardada: la de tu usuario (aunque flexDive se haya abierto antes de guardarla) o, si no, la del proceso.
pub fn clave_guardada() -> Option<String> {
    secretos::leer(VARIABLE_CLAVE)
}

/// Guarda la clave en tu usuario del sistema, nunca en la configuración.
pub fn guardar_clave(clave: &str) -> Result<()> {
    let clave = clave.trim();
    if clave.is_empty() {
        bail!("la clave está vacía");
    }
    secretos::guardar(VARIABLE_CLAVE, clave)
}

/// Borra la clave de tu usuario.
pub fn borrar_clave() -> Result<()> {
    secretos::borrar(VARIABLE_CLAVE)
}

/// Por qué no habló Fish Audio, para explicarlo en el panel: 1 = la clave no vale, 2 = sin saldo,
/// 3 = sin conexión, 4 = otra cosa.
pub fn tipo_de_fallo(error: &str) -> u8 {
    if error.contains("respondió 401") || error.contains("respondió 403") {
        1
    } else if error.contains("respondió 402") {
        2
    } else if ["no pude hablar con", "no pude preparar", "WinHTTP", "se cortó"].iter().any(|x| error.contains(x)) {
        3
    } else {
        4
    }
}

/// El cuerpo del pedido.
pub fn cuerpo(a: &AjustesFish, texto: &str, idioma: &str) -> String {
    let mut c = serde_json::json!({
        "text": texto,
        "format": "pcm",
        "sample_rate": HZ,
        "latency": "balanced",
        "normalize": true,
        "language": idioma,
        "prosody": { "speed": a.velocidad },
    });
    if !a.voz.trim().is_empty() {
        c["reference_id"] = serde_json::json!(a.voz.trim());
    }
    c.to_string()
}

/// Dice el texto con Fish Audio; vuelve cuando terminó de sonar o cuando `cancelar` se activa. Mientras `pausa`
/// esté activa, el audio espera donde iba (sigue llegando).
/// Si falla antes de sonar nada, devuelve el error (y otra voz lo dice).
pub fn decir(a: &AjustesFish, texto: &str, idioma: &str, cancelar: &AtomicBool, salida: &str, pausa: &AtomicBool) -> Result<()> {
    let cliente = Cliente::con(
        SERVIDOR,
        Opciones {
            tiempos: Tiempos { resolver: 3_000, conectar: 3_000, enviar: 5_000, recibir: 15_000 },
            muchos: false,
            ..Opciones::default()
        },
    )?;
    let modelo = if a.modelo.trim().is_empty() { "s3-pro" } else { a.modelo.trim() };
    let cabeceras = format!("Authorization: Bearer {}\r\nContent-Type: application/json\r\nmodel: {modelo}\r\n", a.clave.trim());
    let mut chorro = Chorro { salida, pausa, altavoz: None, guardado: Vec::new() };
    let mut sin_altavoz = None;
    cliente
        .post_trozos("/v1/tts", &cabeceras, cuerpo(a, texto, idioma).as_bytes(), &Corte::default(), |trozo| {
            if cancelar.load(Ordering::SeqCst) {
                return false;
            }
            sin_altavoz = chorro.llega(trozo).err();
            sin_altavoz.is_none()
        })
        .map_err(|e| match e.downcast::<ErrorHttp>() {
            Ok(e) => anyhow!("Fish Audio respondió {}: {}", e.codigo, e.cuerpo.chars().take(160).collect::<String>()),
            Err(e) => e,
        })?;
    if let Some(e) = sin_altavoz {
        return Err(e);
    }
    if cancelar.load(Ordering::SeqCst) {
        return Ok(());
    }
    chorro.tocar_lo_guardado()?;
    let Some(mut s) = chorro.altavoz else { bail!("Fish Audio no mandó audio") };
    while s.sonando() && !cancelar.load(Ordering::SeqCst) {
        s.pausar(pausa.load(Ordering::SeqCst));
        thread::sleep(Duration::from_millis(15));
    }
    Ok(())
}

/// El audio que va llegando y lo que ya suena.
struct Chorro<'a> {
    salida: &'a str,
    pausa: &'a AtomicBool,
    altavoz: Option<Altavoz>,
    guardado: Vec<u8>,
}

impl Chorro<'_> {
    /// Se empieza a sonar con 150 ms ya recibidos (y luego de 60 en 60): sin cortes si la red titubea.
    fn llega(&mut self, trozo: &[u8]) -> Result<()> {
        self.guardado.extend_from_slice(trozo);
        let ms = if self.altavoz.is_some() { 60 } else { 150 };
        if self.guardado.len() >= HZ as usize * 2 * ms / 1000 { self.tocar_lo_guardado() } else { Ok(()) }
    }

    fn tocar_lo_guardado(&mut self) -> Result<()> {
        // Una muestra puede llegar partida entre dos trozos.
        let par = self.guardado.len() & !1;
        if par == 0 {
            return Ok(());
        }
        let muestras = self.guardado[..par].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        self.guardado.drain(..par);
        let altavoz = match &mut self.altavoz {
            Some(s) => s,
            sin => sin.insert(Altavoz::abrir(self.salida, HZ)?),
        };
        altavoz.pausar(self.pausa.load(Ordering::SeqCst));
        altavoz.tocar(muestras);
        Ok(())
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_pedido_lleva_texto_voz_y_pcm() {
        let a = AjustesFish { clave: "x".into(), voz: "abc123".into(), modelo: "s3-pro".into(), velocidad: 1.1 };
        let c: serde_json::Value = serde_json::from_str(&cuerpo(&a, "Listo.", "es")).unwrap();
        assert_eq!(c["text"], "Listo.");
        assert_eq!(c["format"], "pcm");
        assert_eq!(c["reference_id"], "abc123");
        assert_eq!(c["sample_rate"], 44_100);
        let sin_voz = AjustesFish { voz: String::new(), ..a };
        let c: serde_json::Value = serde_json::from_str(&cuerpo(&sin_voz, "Hola", "es")).unwrap();
        assert!(c.get("reference_id").is_none());
    }

    #[test]
    fn cada_fallo_se_explica() {
        assert_eq!(tipo_de_fallo(r#"Fish Audio respondió 401: {"status":401,"message":"Invalid Token"}"#), 1);
        assert_eq!(tipo_de_fallo("Fish Audio respondió 402: sin saldo"), 2);
        assert_eq!(tipo_de_fallo("no pude hablar con api.fish.audio: se agotó el tiempo"), 3);
        assert_eq!(tipo_de_fallo("Fish Audio respondió 500: error"), 4);
    }
}
