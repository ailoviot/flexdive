//! Las claves en el llavero del escritorio, con el de mentira de `linux/guiones/llavero.py` (nunca con el de una persona):
//! `linux/guiones/llavero.sh`. Cada prueba es un proceso: así se ve lo que queda guardado y no lo recordado.
#![cfg(target_os = "linux")]

use std::time::{Duration, Instant};

use plataforma::secretos;

const CUAL: &str = "FLEXDIVE_CLAVE_PRUEBA";
const VALOR: &str = "clave-ñ-123";

fn aqui() {
    assert!(std::env::var_os("FLEXDIVE_LLAVERO_DE_PRUEBA").is_some(), "solo con el llavero de mentira (llavero.sh)");
}

#[test]
#[ignore]
fn guardar() {
    aqui();
    secretos::guardar(CUAL, VALOR).unwrap();
    assert_eq!(secretos::leer(CUAL).as_deref(), Some(VALOR));
    // Con el llavero cerrado o sin crear, se termina de guardar cuando la persona contesta.
    std::thread::sleep(Duration::from_millis(1_500));
}

#[test]
#[ignore]
fn leer() {
    aqui();
    let t = Instant::now();
    assert_eq!(secretos::leer(CUAL).as_deref(), Some(VALOR));
    println!("leer: {} ms", t.elapsed().as_millis());
    let t = Instant::now();
    secretos::leer(CUAL);
    println!("otra vez: {} µs", t.elapsed().as_micros());
}

#[test]
#[ignore]
fn cerrado_no_frena_y_avisa() {
    aqui();
    let t = Instant::now();
    assert_eq!(secretos::leer(CUAL), None);
    assert!(t.elapsed() < Duration::from_millis(400), "esperó a la persona: {:?}", t.elapsed());
    assert!(!secretos::cambiaron());
    while !secretos::cambiaron() {
        assert!(t.elapsed() < Duration::from_secs(4), "no avisó");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(secretos::leer(CUAL).as_deref(), Some(VALOR));
}

#[test]
#[ignore]
fn no_esta() {
    aqui();
    assert_eq!(secretos::leer(CUAL), None);
}

#[test]
#[ignore]
fn borrar() {
    aqui();
    secretos::borrar(CUAL).unwrap();
    assert_eq!(secretos::leer(CUAL), None);
}
