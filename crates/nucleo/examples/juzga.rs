//! Qué parte de cada frase es para el asistente, con la escucha abierta. Una por línea: «código<TAB>frase».
//! Cada línea sale dos veces: en frío (nadie le había hablado) y hablando ya con él.
use std::io::{BufRead, stdin};

use nucleo::{Idioma, escucha, paquetes};

fn main() {
    for linea in stdin().lock().lines().map_while(Result::ok) {
        let Some((codigo, frase)) = linea.split_once('\t') else { continue };
        let Some(idioma) = Idioma::desde_codigo(codigo) else { continue };
        paquetes::activar(idioma);
        let frase = nucleo::oido_corregido::corregir(frase, idioma);
        for reciente in [false, true] {
            println!("{}\t{:?}\t{frase}", if reciente { "hablando" } else { "frío" }, escucha::juzgar(&frase, "Aura", idioma, reciente, false));
        }
    }
}
