//! Las voces instaladas en el Mac, con su propio programa `say`: un proceso por frase, así callar es cerrarlo.

use std::cell::RefCell;
use std::io::Write as _;
use std::process::{Child, Command, Stdio};

use anyhow::{Context as _, Result};
use nucleo::Idioma;

use crate::elegir::{self, VozDisponible};

const DECIR: &str = "/usr/bin/say";

/// Voces de broma: nunca se usan.
const DE_BROMA: &[&str] = &[
    "Albert", "Bad News", "Bahh", "Bells", "Boing", "Bubbles", "Cellos", "Fred", "Good News", "Jester", "Junior", "Kathy", "Organ", "Ralph",
    "Superstar", "Trinoids", "Whisper", "Wobble", "Zarvox",
];
/// Voces de sintetizador antiguo: solo si no hay otra del idioma.
const METALICAS: &[&str] = &["Eddy", "Flo", "Grandma", "Grandpa", "Reed", "Rocko", "Sandy", "Shelley"];

pub enum Estado {
    #[allow(dead_code, reason = "la misma cara que en Windows")]
    Preparando,
    Sonando,
    Quieta,
}

/// Cada línea: «Mónica              es_ES    # ¡Hola! Me llamo Mónica.». El nombre puede llevar espacios y paréntesis.
fn leer_lista(texto: &str) -> Vec<VozDisponible> {
    let mut v: Vec<VozDisponible> = texto
        .lines()
        .filter_map(|l| {
            let (nombre, idioma) = l.split('#').next()?.trim_end().rsplit_once(char::is_whitespace)?;
            Some(VozDisponible { nombre: nombre.trim().to_string(), idioma: idioma.replace('_', "-") })
        })
        .filter(|v| !v.nombre.is_empty() && !DE_BROMA.contains(&v.nombre.as_str()))
        .collect();
    v.sort_by_key(|v| METALICAS.contains(&v.nombre.split(' ').next().unwrap_or_default()));
    v
}

/// «[[…]]» son órdenes para el sintetizador, no texto.
fn sin_ordenes(texto: &str) -> String {
    let mut antes = ' ';
    texto.chars().filter(|c| !(std::mem::replace(&mut antes, *c) == '[' && *c == '[')).collect()
}

pub fn voces() -> Result<Vec<VozDisponible>> {
    let s = Command::new(DECIR).args(["-v", "?"]).stdin(Stdio::null()).output().context("preguntando las voces del Mac")?;
    Ok(leer_lista(&String::from_utf8_lossy(&s.stdout)))
}

pub struct VozDelSistema {
    voces: Vec<VozDisponible>,
    diciendo: RefCell<Option<Child>>,
}

impl VozDelSistema {
    pub fn nueva() -> Result<Self> {
        Ok(VozDelSistema { voces: voces()?, diciendo: RefCell::new(None) })
    }

    fn cortar(&self) {
        if let Some(mut p) = self.diciendo.borrow_mut().take() {
            let _ = p.kill();
            let _ = p.wait();
        }
    }

    pub fn decir(&mut self, texto: &str, idioma: Idioma, preferida: &str) -> Result<()> {
        self.cortar();
        let mut elegida = elegir::voz(&self.voces, idioma, preferida);
        if elegida.is_none() {
            // Quizá la acaban de instalar.
            self.voces = voces()?;
            elegida = elegir::voz(&self.voces, idioma, preferida);
        }
        let Some(i) = elegida else { anyhow::bail!("el Mac no tiene una voz en «{}»", idioma.codigo()) };
        let mut p = Command::new(DECIR)
            .args(["-v", &self.voces[i].nombre])
            .env("LC_ALL", "en_US.UTF-8")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("abriendo la voz del Mac")?;
        // Por la entrada y no como argumento: así ningún texto se confunde con una opción ni se ve en la lista de procesos.
        let escrito = p.stdin.take().map(|mut e| e.write_all(sin_ordenes(texto).as_bytes()));
        self.diciendo = RefCell::new(Some(p));
        if !matches!(escrito, Some(Ok(()))) {
            self.cortar();
            anyhow::bail!("la voz del Mac no recibió el texto");
        }
        Ok(())
    }

    pub fn pausar(&self, si: bool) {
        if let Some(p) = self.diciendo.borrow().as_ref() {
            // SAFETY: es un proceso nuestro y aún sin recoger, así que su número no es de otro.
            unsafe { libc::kill(p.id() as libc::pid_t, if si { libc::SIGSTOP } else { libc::SIGCONT }) };
        }
    }

    pub fn estado(&self) -> Estado {
        let mut d = self.diciendo.borrow_mut();
        match d.as_mut().map(Child::try_wait) {
            Some(Ok(None)) => Estado::Sonando,
            _ => {
                *d = None;
                Estado::Quieta
            }
        }
    }
}

impl Drop for VozDelSistema {
    fn drop(&mut self) {
        self.cortar();
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn entiende_la_lista_del_mac() {
        let v = leer_lista(
            "Albert              en_US    # Hello! My name is Albert.\n\
             Eddy (Español (España)) es_ES    # ¡Hola! Me llamo Eddy.\n\
             Mónica              es_ES    # ¡Hola! Me llamo Mónica. #1\n\
             Tingting            zh_CN    # 你好！我叫婷婷。\n\nMajed (Mejorada)    ar_001   # مرحبًا\n",
        );
        let ver: Vec<_> = v.iter().map(|v| (v.nombre.as_str(), v.idioma.as_str())).collect();
        assert_eq!(ver, [("Mónica", "es-ES"), ("Tingting", "zh-CN"), ("Majed (Mejorada)", "ar-001"), ("Eddy (Español (España))", "es-ES")]);
        assert_eq!(elegir::voz(&v, Idioma::Es, ""), Some(0));
    }

    #[test]
    fn el_texto_no_da_ordenes_a_la_voz() {
        assert!(!sin_ordenes("hola [[slnc 90000]] [[[rate 1]]]").contains("[["));
    }

    #[test]
    fn el_mac_tiene_voces() {
        let v = voces().unwrap();
        println!("{} voces", v.len());
        assert!(elegir::voz(&v, Idioma::En, "").is_some());
    }

    /// Suena: solo en el Mac de prueba.
    #[test]
    fn habla_se_pausa_y_se_calla() {
        use std::time::{Duration, Instant};
        if std::env::var_os("FLEXDIVE_ESCRITORIO_DE_PRUEBA").is_none() {
            return;
        }
        let mut v = VozDelSistema::nueva().unwrap();
        let t = Instant::now();
        v.decir("-v one two three", Idioma::En, "").unwrap();
        while matches!(v.estado(), Estado::Sonando) && t.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(10));
        }
        println!("dice una frase corta en {} ms", t.elapsed().as_millis());
        assert!(matches!(v.estado(), Estado::Quieta), "no termina");
        v.decir(&"This is a very long sentence. ".repeat(20), Idioma::En, "").unwrap();
        v.pausar(true);
        std::thread::sleep(Duration::from_millis(300));
        assert!(matches!(v.estado(), Estado::Sonando));
        v.pausar(false);
        let t = Instant::now();
        v.cortar();
        println!("se calla en {} ms", t.elapsed().as_millis());
        assert!(matches!(v.estado(), Estado::Quieta) && t.elapsed() < Duration::from_millis(500));
    }
}
