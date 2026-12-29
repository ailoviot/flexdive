//! Qué haría flexDive con cada frase, sin hacerlo. Por la entrada estándar, una por línea: «código<TAB>frase».
//! Lo usa `herramientas/probar_idiomas.py` con lo que transcribió el oído.
use std::io::{BufRead, stdin};

use nucleo::conversacion::{Dicho, clasificar};
use nucleo::{Idioma, ajustes, locales, paquetes};

fn main() {
    for linea in stdin().lock().lines().map_while(Result::ok) {
        let Some((codigo, frase)) = linea.split_once('\t') else { continue };
        let Some(idioma) = Idioma::desde_codigo(codigo) else { continue };
        paquetes::activar(idioma);
        let frase = &nucleo::oido_corregido::corregir(frase, idioma);
        let que = match clasificar(frase, "Aura", false) {
            Dicho::Orden(_) if ajustes::pide_ajustes(frase, "Aura") => "Ajustes".to_string(),
            Dicho::Orden(_) => match locales::intencion(frase, "Aura") {
                Some(i) => format!("{i:?}"),
                None => "IA".to_string(),
            },
            otro => format!("{otro:?}"),
        };
        println!("{codigo}\t{que}\t{frase}");
    }
}
