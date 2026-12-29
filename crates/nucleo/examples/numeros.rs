//! Cómo se dicen los números de cada línea («código<TAB>texto»): sale lo que recibe la voz.
use std::io::{BufRead, stdin};

fn main() {
    for linea in stdin().lock().lines().map_while(Result::ok) {
        let Some((codigo, texto)) = linea.split_once('\t') else { continue };
        let Some(idioma) = nucleo::Idioma::desde_codigo(codigo) else { continue };
        println!("{}", nucleo::numeros::en_palabras(texto, idioma));
    }
}
