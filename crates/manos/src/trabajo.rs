//! La ventana sobre la que se dio la orden. La IA puede tardar en pensar; si entre tanto la persona mira otra ventana, los
//! clics caían en la que no era (26-12: «rellénalo de verde» acabó en el navegador). Se recuerda qué había delante en la
//! última captura y se vuelve allí antes de actuar. En cuanto la IA hace algo, deja de valer: desde ahí, lo que cambie
//! puede ser obra suya.
//!
//! La captura la hace la app y la acción, las manos: son dos procesos y lo comparten en un archivo temporal.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use crate::sistema;

/// Más vieja que esto, la captura ya no manda.
const VALE: Duration = Duration::from_secs(180);

fn archivo() -> PathBuf {
    plataforma::carpeta_de_recados().join("flexdive-ventana.txt")
}

/// Se acaba de capturar la pantalla: esta es la ventana de la orden (con las demás que había).
pub fn apuntar() {
    let lista = sistema::ventanas();
    match lista.iter().find(|v| v.activa) {
        Some(mia) => {
            let ids: Vec<String> = std::iter::once(mia.id).chain(lista.iter().map(|v| v.id)).map(|i| i.to_string()).collect();
            let _ = std::fs::write(archivo(), ids.join(" "));
        }
        None => olvidar(),
    }
}

/// La IA ya actuó (o va a otra ventana a propósito).
pub fn olvidar() {
    let _ = std::fs::remove_file(archivo());
}

/// Antes de leer o actuar: si la persona se fue a otra ventana que ya estaba abierta, vuelve a la de la orden.
pub fn volver() {
    let fresca = std::fs::metadata(archivo()).and_then(|m| m.modified()).is_ok_and(|t| SystemTime::now().duration_since(t).is_ok_and(|d| d < VALE));
    if !fresca {
        return;
    }
    let Ok(texto) = std::fs::read_to_string(archivo()) else { return };
    let Some(delante) = sistema::ventana_activa() else { return };
    let abiertas: Vec<isize> = sistema::ventanas().iter().map(|v| v.id).collect();
    if let Some(id) = a_donde(&texto, delante.id, &abiertas) {
        sistema::anotar("VUELVO", "la persona miraba otra ventana: vuelvo a la de la orden");
        let _ = sistema::enfocar(id);
    }
}

/// La ventana de la orden, si no es la de delante, sigue abierta y la de delante ya existía (una nueva es un diálogo o
/// algo que se acaba de abrir: no se le quita el sitio).
fn a_donde(apuntado: &str, delante: isize, abiertas: &[isize]) -> Option<isize> {
    let ids: Vec<isize> = apuntado.split(' ').filter_map(|i| i.parse().ok()).collect();
    let mia = *ids.first()?;
    (mia != delante && ids.contains(&delante) && abiertas.contains(&mia)).then_some(mia)
}

#[cfg(test)]
mod pruebas {
    use super::a_donde;

    #[test]
    fn vuelve_solo_si_la_persona_cambio() {
        let a = "10 10 20 30";
        assert_eq!(a_donde(a, 20, &[10, 20, 30]), Some(10), "pasó a otra que ya estaba");
        assert_eq!(a_donde(a, 10, &[10, 20]), None, "sigue en la suya");
        assert_eq!(a_donde(a, 99, &[10, 20, 99]), None, "se abrió algo nuevo");
        assert_eq!(a_donde(a, 20, &[20, 30]), None, "la suya ya se cerró");
        assert_eq!(a_donde("", 20, &[20]), None);
    }
}
