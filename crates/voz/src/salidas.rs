//! Por dónde suena la voz: las salidas de sonido del sistema (altavoces, auriculares, la tele por HDMI…).
//! Windows a veces cambia solo a la tele o al monitor al conectarlos; si están apagados, la voz «no suena».
//! Por eso se puede elegir una salida fija, y si se desconecta, se vuelve a la de Windows.

/// Una salida de sonido conectada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Salida {
    /// Como la llama el sistema: «Altavoces (Realtek(R) Audio)».
    pub nombre: String,
    /// La que usa el sistema ahora mismo.
    pub predeterminada: bool,
}

/// Las salidas conectadas ahora, la del sistema primero.
pub fn lista() -> Vec<Salida> {
    let mut v = crate::so::salidas::lista();
    v.sort_by_key(|s| !s.predeterminada);
    v
}

/// Para mostrarla en un botón: «Altavoces (2- Realtek(R) Audio)» → «Altavoces»; «LG TV (HD Audio…)» → «LG TV».
pub fn corto(nombre: &str) -> String {
    let n = nombre.trim();
    let base = n.split(" (").next().unwrap_or(n).trim();
    if base.is_empty() { n.to_string() } else { base.to_string() }
}

/// Los nombres cortos de una lista, sin repetirse: si dos se llaman igual («Altavoces»), se les añade el detalle.
pub fn cortos(lista: &[Salida]) -> Vec<String> {
    let base: Vec<String> = lista.iter().map(|s| corto(&s.nombre)).collect();
    base.iter()
        .zip(lista)
        .map(|(b, s)| if base.iter().filter(|x| *x == b).count() > 1 { s.nombre.trim().to_string() } else { b.clone() })
        .collect()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn nombres_cortos_sin_repetirse() {
        assert_eq!(corto("Altavoces (2- Realtek(R) Audio)"), "Altavoces");
        assert_eq!(corto("LG TV (HD Audio Driver for Display Audio)"), "LG TV");
        assert_eq!(corto("Auriculares"), "Auriculares");
        let l = |n: &str| Salida { nombre: n.into(), predeterminada: false };
        assert_eq!(
            cortos(&[l("Altavoces (Realtek(R) Audio)"), l("Altavoces (USB Audio)"), l("LG TV (HD Audio)")]),
            vec!["Altavoces (Realtek(R) Audio)", "Altavoces (USB Audio)", "LG TV"]
        );
    }
}
