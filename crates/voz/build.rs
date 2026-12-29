//! Fuera de Windows, el sonido va por `sonido/` (miniaudio), que se compila aquí y queda dentro del programa.

fn main() {
    println!("cargo::rerun-if-changed=../../sonido");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        cc::Build::new().cpp(true).std("c++17").file("../../sonido/sonido.cpp").warnings(false).opt_level(2).compile("sonido");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        cc::Build::new().cpp(true).std("c++17").flag("-fobjc-arc").file("../../sonido/mac.mm").opt_level(2).compile("sonido_mac");
        println!("cargo::rustc-link-lib=framework=CoreAudio");
        println!("cargo::rustc-link-lib=framework=Foundation");
    }
}
