//! La voz natural: `boca.exe` (Supertonic 3 con sherpa-onnx), en el PC, gratis y sin internet.
//! Dice frase a frase: la primera suena en ≈ 0,4 s mientras prepara la siguiente, y se calla al instante.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use anyhow::{Context, Result, bail};
use plataforma::procesos::Consola;

pub type AlTerminar = Box<dyn FnOnce() + Send>;


/// Las voces del modelo, en su orden: F1–F5 de mujer y M1–M5 de hombre (medido por el tono: 165–200 Hz y 90–143 Hz).
pub const VOCES: [&str; 10] = ["F1", "F2", "F3", "F4", "F5", "M1", "M2", "M3", "M4", "M5"];

/// «F1» → 0, «m3» → 7; si no la conoce, la primera.
pub fn numero_de_voz(nombre: &str) -> u32 {
    VOCES.iter().position(|v| v.eq_ignore_ascii_case(nombre.trim())).unwrap_or(0) as u32
}

/// Los idiomas de flexDive que sabe decir: todos menos el chino y el maltés (Supertonic 3 no los trae; los dice
/// Fish Audio, si puede, o una voz de Windows).
pub fn sabe(idioma: &str) -> bool {
    nucleo::Idioma::desde_codigo(idioma).is_some_and(|i| !matches!(i, nucleo::Idioma::Zh | nucleo::Idioma::Mt))
}

/// Quita lo que rompería el protocolo (tabuladores y saltos de línea).
pub fn una_linea(texto: &str) -> String {
    texto.chars().map(|c| if matches!(c, '\t' | '\r' | '\n') { ' ' } else { c }).collect::<String>().trim().to_string()
}

#[derive(Clone, Debug, PartialEq)]
pub struct AjustesNatural {
    /// `boca.exe`.
    pub exe: PathBuf,
    /// La carpeta del modelo (`voice.bin`, `tts.json` y los `.onnx`).
    pub modelo: PathBuf,
    /// «F1»…«M5».
    pub voz: String,
    /// 1 = normal.
    pub velocidad: f32,
    pub hilos: usize,
}

impl AjustesNatural {
    pub fn instalada(&self) -> bool {
        self.exe.is_file() && self.modelo.join("voice.bin").is_file()
    }

    /// Mismo programa, modelo e hilos: cambiar de voz o de velocidad no obliga a recargar el modelo (≈ 3 s).
    pub fn mismo_motor(&self, otro: &AjustesNatural) -> bool {
        self.exe == otro.exe && self.modelo == otro.modelo && self.hilos == otro.hilos
    }
}

pub struct Natural {
    hijo: Child,
    entrada: ChildStdin,
    pendientes: Arc<Mutex<HashMap<u64, AlTerminar>>>,
    vivo: Arc<AtomicBool>,
    siguiente: u64,
    ajustes: AjustesNatural,
    /// La salida por la que suena ahora (vacía = la de Windows).
    salida: String,
}

impl Natural {
    /// Abre `boca.exe` y espera a que cargue el modelo (≈ 1 s): mejor en un hilo que no sea el de la interfaz.
    pub fn arrancar(a: &AjustesNatural) -> Result<Natural> {
        if !a.instalada() {
            bail!("la voz natural no está instalada");
        }
        let mut c = Command::new(&a.exe);
        c.arg(&a.modelo)
            .arg(a.hilos.max(1).to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .sin_ventana();
        if let Some(carpeta) = a.exe.parent() {
            c.current_dir(carpeta);
        }
        let mut hijo = c.spawn().context("no pude abrir la voz natural")?;
        let entrada = hijo.stdin.take().context("sin entrada")?;
        let salida = hijo.stdout.take().context("sin salida")?;
        let mut lector = BufReader::new(salida);
        let mut primera = String::new();
        lector.read_line(&mut primera).context("la voz natural no respondió")?;
        if !primera.starts_with("LISTO") {
            let _ = hijo.kill();
            bail!("la voz natural no arrancó: {}", primera.trim());
        }
        let pendientes: Arc<Mutex<HashMap<u64, AlTerminar>>> = Arc::new(Mutex::new(HashMap::new()));
        let vivo = Arc::new(AtomicBool::new(true));
        let (p2, v2) = (pendientes.clone(), vivo.clone());
        thread::spawn(move || {
            for linea in lector.lines() {
                let Ok(linea) = linea else { break };
                let mut campos = linea.split('\t');
                let (Some(que), Some(id)) = (campos.next(), campos.next().and_then(|i| i.parse::<u64>().ok())) else { continue };
                if matches!(que, "TERMINO" | "CORTADO") {
                    let f = p2.lock().ok().and_then(|mut p| p.remove(&id));
                    if let Some(f) = f {
                        f();
                    }
                }
            }
            // Se cerró: lo que estaba diciendo ya no va a terminar solo.
            v2.store(false, Ordering::SeqCst);
            let todos: Vec<AlTerminar> = p2.lock().map(|mut p| p.drain().map(|(_, f)| f).collect()).unwrap_or_default();
            for f in todos {
                f();
            }
        });
        Ok(Natural { hijo, entrada, pendientes, vivo, siguiente: 0, ajustes: a.clone(), salida: String::new() })
    }

    pub fn viva(&self) -> bool {
        self.vivo.load(Ordering::SeqCst)
    }

    pub fn ajustes(&self) -> &AjustesNatural {
        &self.ajustes
    }

    /// Otra voz u otra velocidad, al instante: van en cada frase, no en el modelo.
    pub fn cambiar(&mut self, voz: &str, velocidad: f32) {
        self.ajustes.voz = voz.to_string();
        self.ajustes.velocidad = velocidad;
    }

    /// Dice el texto (callando lo anterior); `al_terminar` llega al acabar o al callarse.
    /// Si no se pudo, devuelve `al_terminar` para que lo diga otra voz.
    pub fn decir(&mut self, texto: &str, idioma: &str, al_terminar: AlTerminar) -> std::result::Result<(), AlTerminar> {
        self.siguiente += 1;
        let id = self.siguiente;
        if let Ok(mut p) = self.pendientes.lock() {
            p.insert(id, al_terminar);
        }
        let linea = format!(
            "CALLAR\nDECIR\t{id}\t{idioma}\t{}\t{:.2}\t5\t{}\n",
            numero_de_voz(&self.ajustes.voz),
            self.ajustes.velocidad,
            una_linea(texto)
        );
        if self.entrada.write_all(linea.as_bytes()).and_then(|_| self.entrada.flush()).is_err() {
            let f = self.pendientes.lock().ok().and_then(|mut p| p.remove(&id));
            return Err(f.unwrap_or_else(|| Box::new(|| {})));
        }
        Ok(())
    }

    /// Por dónde suena (vacío = la salida de Windows). Solo se le dice a `boca.exe` si cambió.
    pub fn poner_salida(&mut self, nombre: &str) {
        if self.salida == nombre.trim() {
            return;
        }
        self.salida = nombre.trim().to_string();
        let linea = format!("SALIDA\t{}\n", una_linea(&self.salida));
        let _ = self.entrada.write_all(linea.as_bytes()).and_then(|_| self.entrada.flush());
    }

    pub fn callar(&mut self) {
        let _ = self.entrada.write_all(b"CALLAR\n").and_then(|_| self.entrada.flush());
    }

    /// En pausa donde va (alguien empezó a hablar) o retomada desde ahí.
    pub fn pausar(&mut self, si: bool) {
        let orden: &[u8] = if si { b"PAUSA\n" } else { b"SIGUE\n" };
        let _ = self.entrada.write_all(orden).and_then(|_| self.entrada.flush());
    }
}

impl Drop for Natural {
    fn drop(&mut self) {
        let _ = self.hijo.kill();
        let _ = self.hijo.wait();
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn nombres_de_voz() {
        assert_eq!(numero_de_voz("F1"), 0);
        assert_eq!(numero_de_voz(" m3 "), 7);
        assert_eq!(numero_de_voz("otra"), 0);
    }

    #[test]
    fn sabe_todos_menos_el_chino_y_el_maltes() {
        for i in nucleo::Idioma::TODOS {
            assert_eq!(sabe(i.codigo()), !matches!(i, nucleo::Idioma::Zh | nucleo::Idioma::Mt), "{i:?}");
        }
    }

    #[test]
    fn el_texto_va_en_una_linea() {
        assert_eq!(una_linea("Listo.\nYa\tsuena.\r\n"), "Listo. Ya suena.");
    }
}
