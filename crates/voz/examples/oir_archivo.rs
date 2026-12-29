//! El mismo camino que el micrófono (detector de voz → Whisper → limpieza), pero con archivos WAV de 16 kHz
//! mono: así se prueba sin hablar. Pone ruido suave antes y después de cada frase, como en una habitación.
//! cargo run -p voz --example oir_archivo -- <oido.exe> <modelo.bin> <a.wav> [b.wav…]
use std::path::PathBuf;
use std::time::Instant;

use voz::motor::{self, Motor};
use voz::oido::{hilos_recomendados, pista};
use voz::vad::{Ajustes, Detector, EventoVoz, HZ, TRAMO};

fn leer_wav(ruta: &str) -> Vec<f32> {
    let b = std::fs::read(ruta).expect("wav");
    // Busca el bloque «data» (16 bits, mono, 16 kHz como los de resultados/voz).
    let i = b.windows(4).position(|w| w == b"data").expect("data") + 8;
    b[i..].chunks_exact(2).map(|c| f32::from(i16::from_le_bytes([c[0], c[1]])) / 32_768.0).collect()
}

fn ruido(ms: usize, semilla: &mut u32) -> Vec<f32> {
    (0..ms * HZ / 1000)
        .map(|_| {
            *semilla = semilla.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((*semilla >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 0.004
        })
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 {
        eprintln!("uso: oir_archivo <oido.exe> <modelo.bin> <a.wav> [b.wav…]");
        return;
    }
    let p = pista("es", "Nova");
    let t0 = Instant::now();
    let mut m = Motor::arrancar(&PathBuf::from(&args[1]), &PathBuf::from(&args[2]), "es", std::env::var("OIDO_HILOS").ok().and_then(|h| h.parse().ok()).unwrap_or_else(hilos_recomendados)).expect("motor");
    println!("motor listo en {:.2} s", t0.elapsed().as_secs_f32());
    let mut semilla = 1;
    let mut d = Detector::nuevo(Ajustes::default());
    for ruta in &args[3..] {
        let mut audio = ruido(1_500, &mut semilla);
        audio.extend(leer_wav(ruta));
        audio.extend(ruido(1_500, &mut semilla));
        let mut frases = 0;
        for tramo in audio.chunks_exact(TRAMO) {
            match d.empujar(tramo) {
                Some(EventoVoz::Frase(f)) => {
                    frases += 1;
                    let t = Instant::now();
                    let r = m.transcribir(&f, &p).expect("transcribir");
                    println!(
                        "{ruta}: frase de {:.1} s → {:.2} s · sin voz {:.2} · confianza {:.2} · «{}» → {:?}",
                        f.len() as f32 / HZ as f32,
                        t.elapsed().as_secs_f32(),
                        r.sin_voz,
                        r.confianza,
                        r.texto,
                        motor::limpiar(&r, &p)
                    );
                }
                Some(EventoVoz::Descartada) => println!("{ruta}: descartada"),
                _ => {}
            }
        }
        if frases == 0 {
            println!("{ruta}: el detector no encontró ninguna frase");
        }
    }
}
