//! Las instrucciones completas del cerebro y las manos, para las pruebas con una IA real. Uso: instrucciones [si: sin preguntar]
fn main() {
    let sin_preguntar = std::env::args().nth(1).as_deref() == Some("si");
    let c = nucleo::Config { asistente: "Luna".into(), sin_preguntar, ..Default::default() };
    println!("{}", cerebro::instrucciones::para(&c));
}
