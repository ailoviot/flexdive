// Compila la interfaz (con sus traducciones incrustadas) y pone el icono y los datos del programa en el .exe.
use slint_build::{CompilerConfiguration, DefaultTranslationContext};

use std::path::{Path, PathBuf};

/// «Como Windows» se compila como «Como Linux» o «Como macOS» donde toca.
fn traducciones(sistema: &str) -> PathBuf {
    let origen = Path::new("lang");
    let nombre = match sistema {
        "windows" => return origen.into(),
        "macos" => "macOS",
        _ => "Linux",
    };
    let destino = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR")).join("lang");
    for idioma in origen.read_dir().expect("lang").flatten().filter(|d| d.path().is_dir()) {
        let hoja = Path::new(&idioma.file_name()).join("LC_MESSAGES").join("flexdive.po");
        let mut texto: String = std::fs::read_to_string(origen.join(&hoja))
            .expect("traducción")
            .lines()
            .map(|l| if l.starts_with("msgstr") { l.replace("Windows", nombre) } else { l.to_string() } + "\n")
            .collect();
        if idioma.file_name() == "es" {
            for t in ["Como Windows", "Como Windows ({})"] {
                texto += &format!("\nmsgid \"{t}\"\nmsgstr \"{}\"\n", t.replace("Windows", nombre));
            }
        }
        std::fs::create_dir_all(destino.join(&hoja).parent().expect("carpeta")).expect("carpeta");
        std::fs::write(destino.join(&hoja), texto).expect("traducción");
    }
    destino
}

fn main() {
    let sistema = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let config = CompilerConfiguration::new()
        .with_bundled_translations(traducciones(&sistema))
        .with_default_translation_context(DefaultTranslationContext::None);
    slint_build::compile_with_config("ui/principal.slint", config).expect("no se pudo compilar ui/principal.slint");

    if sistema == "windows" {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("assets/flexdive.ico")
            .set("ProductName", "flexDive")
            .set("FileDescription", "flexDive · asistente de escritorio")
            .set("CompanyName", "flexDive");
        r.compile().expect("no se pudo incrustar el icono");
    }
    println!("cargo:rerun-if-changed=assets/flexdive.ico");
    println!("cargo:rerun-if-changed=lang");
}
