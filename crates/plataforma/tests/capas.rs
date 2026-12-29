//! flexDive tiene que funcionar en Windows, macOS y Linux. Esta prueba falla si alguien llama a Windows fuera de las
//! carpetas `windows/`, o si le pone a Windows algo que los demás sistemas no tienen en `otros/`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const DE_WINDOWS: &[&str] = &["windows::", "windows_core::", "uiautomation::", "creation_flags", "CommandExt"];

fn crates() -> Vec<PathBuf> {
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("carpeta crates");
    let v: Vec<_> = raiz.read_dir().expect("crates").flatten().map(|d| d.path()).filter(|d| d.join("src").is_dir()).collect();
    assert!(v.len() >= 6, "no encuentro los crates");
    v
}

fn fuentes(carpeta: &Path, salida: &mut Vec<PathBuf>) {
    for p in carpeta.read_dir().expect("carpeta").flatten().map(|d| d.path()) {
        if p.is_dir() {
            fuentes(&p, salida);
        } else if p.extension().is_some_and(|e| e == "rs") {
            salida.push(p);
        }
    }
}

#[test]
fn windows_solo_en_su_carpeta() {
    let mut mal = Vec::new();
    for c in crates() {
        let mut archivos = Vec::new();
        fuentes(&c.join("src"), &mut archivos);
        for a in archivos.iter().filter(|a| !a.components().any(|p| p.as_os_str() == "windows")) {
            let texto = std::fs::read_to_string(a).expect("fuente");
            for (n, l) in texto.lines().enumerate().filter(|(_, l)| !l.trim_start().starts_with("//")) {
                let programa = l.contains("Command::new(\"") && l.contains(".exe\"");
                if programa || !l.contains("os::unix::") && DE_WINDOWS.iter().any(|x| l.contains(x)) {
                    mal.push(format!("{}:{}: {}", a.display(), n + 1, l.trim()));
                }
            }
        }
    }
    assert!(mal.is_empty(), "esto va en una carpeta `windows/` (y su pareja en `otros/`):\n{}", mal.join("\n"));
}

/// Los nombres públicos de un archivo: «fn abrir», «struct Turno»…
fn cara(archivo: &Path) -> BTreeSet<String> {
    let texto = std::fs::read_to_string(archivo).unwrap_or_default();
    texto
        .lines()
        .filter_map(|l| l.trim_start().strip_prefix("pub "))
        .filter_map(|l| {
            let (tipo, resto) = l.split_once(' ')?;
            let nombre: String = resto.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            // Un tipo es un tipo, se escriba como se escriba en cada sistema.
            let tipo = if ["struct", "enum", "type"].contains(&tipo) { "tipo" } else { tipo };
            ["fn", "tipo", "const", "mod"].contains(&tipo).then(|| format!("{tipo} {nombre}"))
        })
        .collect()
}

#[test]
fn todos_los_sistemas_tienen_la_misma_cara() {
    let mut mal = Vec::new();
    for c in crates() {
        let (de_windows, otros) = (c.join("src/windows"), c.join("src/otros"));
        assert_eq!(de_windows.is_dir(), otros.is_dir(), "{}: las dos carpetas van juntas", c.display());
        if !otros.is_dir() {
            continue;
        }
        // Donde Linux o Mac tienen su propia carpeta, vale la misma regla; ahí puede haber además archivos solo suyos.
        let propias = [c.join("src/linux"), c.join("src/mac")];
        let mut archivos = Vec::new();
        fuentes(&otros, &mut archivos);
        let mut suyos = Vec::new();
        for p in propias.iter().filter(|p| p.is_dir()) {
            let mut v = Vec::new();
            fuentes(p, &mut v);
            suyos.extend(v.into_iter().map(|a| (a.clone(), de_windows.join(a.strip_prefix(p).expect("dentro")))));
        }
        let parejas = archivos.iter().map(|a| (a.clone(), de_windows.join(a.strip_prefix(&otros).expect("dentro"))));
        for (a, pareja) in parejas.chain(suyos.into_iter().filter(|(a, p)| p.is_file() && !a.ends_with("mod.rs"))) {
            let (aqui, alla) = (cara(&a), cara(&pareja));
            // Lo que usa solo la propia carpeta de Windows no hace falta en los demás.
            let internas = ["fn buscar", "fn nombres", "fn indice_microfono", "fn numero_waveout"];
            // Pueden tener de más (lo de Wayland): si el código común lo usara, Windows no compilaría. De menos, nunca.
            let de_mas = |n: &&String| propias.iter().any(|p| a.starts_with(p)) && aqui.contains(*n);
            let distinto: Vec<_> = aqui.symmetric_difference(&alla).filter(|n| !de_mas(n)).filter(|n| !internas.contains(&n.as_str())).cloned().collect();
            if !distinto.is_empty() {
                mal.push(format!("{}: {}", a.display(), distinto.join(", ")));
            }
        }
    }
    assert!(mal.is_empty(), "no coinciden:\n{}", mal.join("\n"));
}
