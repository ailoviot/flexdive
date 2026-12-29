//! Qué programa de llamadas tiene abierto el micrófono ahora (nada, si ninguno). Lo usan las pruebas para no molestar.
fn main() {
    if let Some(p) = voz::llamadas::en_llamada() {
        println!("{p}");
    }
}
