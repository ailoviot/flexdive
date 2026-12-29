//! Lo recién abierto, para no abrirlo dos veces: «abre Paint» lo abre la app al momento y, segundos después, la IA lo
//! volvía a abrir al empezar su plan (26-12). La app y las manos son dos procesos: lo comparten en un archivo temporal.

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use plataforma::candado::Turno;

/// Las que se recuerdan.
const TOPE: usize = 20;

/// El turno para abrir, compartido por la app y las manos: mirar si ya está abierto y abrirlo es un solo paso. Sin él, dos
/// que lo piden con centésimas de diferencia no se ven y lo abren las dos. `None` si no llega: se abre igual, sin esa
/// garantía.
pub fn turno() -> Option<Turno> {
    Turno::pedir("Abrir", Duration::from_secs(10))
}

fn archivo() -> PathBuf {
    plataforma::carpeta_de_recados().join("flexdive-aperturas.txt")
}

fn ahora_ms() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis())
}

/// Se acaba de abrir `que` (el identificador del programa o la dirección web).
pub fn apuntar(que: &str) {
    let antes = std::fs::read_to_string(archivo()).unwrap_or_default();
    let mut lineas: Vec<String> = antes.lines().map(str::to_string).collect();
    lineas.push(format!("{}\t{}", ahora_ms(), que.replace(['\n', '\r', '\t'], " ")));
    let sobran = lineas.len().saturating_sub(TOPE);
    let _ = std::fs::write(archivo(), lineas[sobran..].join("\n"));
}

/// Olvida las que `cierra` diga: lo que se acaba de cerrar se puede volver a abrir enseguida.
pub fn olvidar(cierra: impl Fn(&str) -> bool) {
    let Ok(antes) = std::fs::read_to_string(archivo()) else { return };
    let quedan = sin_las(&antes, cierra);
    if quedan != antes {
        let _ = std::fs::write(archivo(), quedan);
    }
}

fn sin_las(texto: &str, cierra: impl Fn(&str) -> bool) -> String {
    texto.lines().filter(|l| !l.split_once('\t').is_some_and(|(_, que)| cierra(que))).collect::<Vec<_>>().join("\n")
}

/// ¿Se abrió hace menos de `plazo`?
pub fn reciente(que: &str, plazo: Duration) -> bool {
    std::fs::read_to_string(archivo()).is_ok_and(|t| en_lista(&t, que, ahora_ms(), plazo))
}

fn en_lista(texto: &str, que: &str, ahora: u128, plazo: Duration) -> bool {
    texto.lines().filter_map(|l| l.split_once('\t')).any(|(cuando, cual)| {
        cual.eq_ignore_ascii_case(que) && cuando.parse::<u128>().is_ok_and(|c| c <= ahora && ahora - c < plazo.as_millis())
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lo_cerrado_se_olvida() {
        assert_eq!(sin_las("1\tPaint\n2\thttps://a.com\n3\tWord", |q| q.starts_with("http")), "1\tPaint\n3\tWord");
    }

    #[test]
    fn solo_lo_mismo_y_de_hace_poco() {
        let t = "1000\tMicrosoft.Paint!App\nroto\n5000\thttps://youtube.com";
        let diez = Duration::from_secs(10);
        assert!(en_lista(t, "microsoft.paint!app", 9_000, diez));
        assert!(!en_lista(t, "Microsoft.Paint!App", 12_000, diez), "hace más de 10 s");
        assert!(!en_lista(t, "Chrome", 5_500, diez));
        assert!(!en_lista(t, "https://youtube.com", 4_000, diez), "el reloj cambió");
    }
}
