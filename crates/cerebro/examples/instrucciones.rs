//! Las instrucciones que recibe el cerebro con la configuración por defecto (para probarlas aparte).
fn main() {
    let c = nucleo::Config { asistente: "Luna".into(), ..Default::default() };
    print!("{}", cerebro::instrucciones::para(&c));
}
