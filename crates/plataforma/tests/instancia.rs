//! Abrir una segunda copia despierta a la primera; y si la primera se está cerrando, la segunda ocupa su lugar.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use plataforma::instancia::{Instancia, asegurar_unica};

const COPIA: &str = "FLEXDIVE_COPIA_DE_PRUEBA";

#[test]
fn la_segunda_despierta_a_la_primera_y_la_releva() {
    if std::env::var_os(COPIA).is_some() {
        let quien = asegurar_unica(|| {
            println!("\nDESPIERTA");
            let _ = std::io::stdout().flush();
        });
        println!("\n{}", if matches!(quien, Instancia::Primera) { "PRIMERA" } else { "SEGUNDA" });
        let _ = std::io::stdout().flush();
        std::thread::sleep(Duration::from_secs(30));
        return;
    }
    let sufijo = format!("prueba-{}", std::process::id());
    // SAFETY: es la única prueba de este programa y aún no hay hilos que lean el entorno.
    unsafe { std::env::set_var("FLEXDIVE_INSTANCIA", &sufijo) };
    let mut primera = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "la_segunda_despierta_a_la_primera_y_la_releva", "--nocapture"])
        .env(COPIA, "1")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lineas = BufReader::new(primera.stdout.take().unwrap()).lines().map_while(Result::ok);
    assert!(lineas.any(|l| l == "PRIMERA"), "la primera no se dio por tal");

    let t = Instant::now();
    let segunda = std::thread::spawn(|| matches!(asegurar_unica(|| {}), Instancia::Primera));
    assert!(lineas.any(|l| l == "DESPIERTA"), "no la despertó");
    println!("despierta en {} ms", t.elapsed().as_millis());
    assert!(!segunda.is_finished(), "la segunda no puede darse por primera con la otra abierta");

    let t = Instant::now();
    primera.kill().unwrap();
    primera.wait().unwrap();
    assert!(segunda.join().unwrap(), "no ocupó su lugar");
    println!("la releva en {} ms", t.elapsed().as_millis());
    assert!(t.elapsed() < Duration::from_secs(3));
}
