//! Cambia flexDive por su versión nueva sin instalador: baja un paquete con los programas (y los modelos que hayan cambiado),
//! comprueba que lo firmó quien hace flexDive, prueba que arranca y solo entonces lo pone. Si algo sale mal, queda la de antes.
//!
//! Todo pasa en `datos/actualizacion`: `nueva` (lo bajado), `anterior` (lo que había) y `puesta.txt` (la versión, ya puesta).
//! La configuración, las recetas y las voces no se tocan.

use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use nucleo::actualizacion::{self, AVISO, FIRMA, LLAVE, Novedad, ORIGEN};
use plataforma::procesos::{self, Consola, ejecutable};

use crate::descargas::{descargar, descomprimir, traer};

/// La versión de esta copia.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Con esto el programa solo dice su versión: así se prueba uno recién bajado antes de ponerlo.
pub const PREGUNTA: &str = "--version";
/// Un antivirus puede tener abierto un momento lo recién bajado.
const INSISTIR: Duration = Duration::from_secs(3);

/// Dónde está instalado flexDive y dónde se prepara lo nuevo.
#[derive(Clone)]
pub struct Lugar {
    /// La carpeta que se cambia: la del programa o, en Mac, `flexDive.app/Contents`.
    pub raiz: PathBuf,
    pub trabajo: PathBuf,
    programa: PathBuf,
}

impl Lugar {
    pub fn de(programas: &Path, datos: &Path) -> Lugar {
        let en_app = programas.ends_with("Contents/MacOS");
        let raiz = if en_app { programas.parent().unwrap_or(programas) } else { programas };
        Lugar { raiz: raiz.into(), trabajo: datos.join("actualizacion"), programa: programas.join(ejecutable("flexdive")) }
    }

    fn nueva(&self) -> PathBuf {
        self.trabajo.join("nueva")
    }

    fn anterior(&self) -> PathBuf {
        self.trabajo.join("anterior")
    }

    fn puesta(&self) -> PathBuf {
        self.trabajo.join("puesta.txt")
    }
}

/// De dónde se baja. FLEXDIVE_VERSIONES es para probar con un servidor propio: igual tiene que venir firmado.
pub fn origen() -> String {
    std::env::var("FLEXDIVE_VERSIONES").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| ORIGEN.into())
}

/// ¿Hay una versión más nueva? Bloquea: en su propio hilo.
pub fn buscar() -> Result<Option<Novedad>, String> {
    let base = format!("{}/latest/download", origen());
    let aviso = traer(&format!("{base}/{AVISO}"))?;
    let firma = traer(&format!("{base}/{FIRMA}"))?;
    if !plataforma::firma::vale(&aviso, &String::from_utf8_lossy(&firma), LLAVE) {
        return Err("el aviso de versiones no trae la firma de flexDive".into());
    }
    actualizacion::novedad(&aviso, VERSION, &nucleo::agentes::plataforma())
}

/// Baja la versión nueva, la comprueba y la deja lista para `poner`. Bloquea.
pub fn preparar(lugar: &Lugar, n: &Novedad, avance: &dyn Fn(f64)) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(&lugar.trabajo);
    let nueva = lugar.nueva();
    std::fs::create_dir_all(&nueva).map_err(|e| format!("no pude crear {}: {e}", nueva.display()))?;
    let paquete = lugar.trabajo.join(&n.archivo);
    let total = n.bytes as f64 / 1_048_576.0;
    descargar(&n.url(&origen()), &paquete, &|megas, _| avance((megas / total).min(1.0)))?;
    let resumen = procesos::sha256(&paquete)?;
    if resumen != n.sha256 {
        return Err(format!("lo descargado no coincide con lo publicado (SHA-256 {resumen})"));
    }
    descomprimir(&paquete, &nueva)?;
    let _ = std::fs::remove_file(&paquete);
    let relativo = lugar.programa.strip_prefix(&lugar.raiz).map_err(|e| e.to_string())?;
    let dice = version_de(&nueva.join(relativo))?;
    if dice != n.version {
        return Err(format!("la versión bajada dice ser «{dice}»"));
    }
    Ok(())
}

/// Lo que contesta un programa al preguntarle su versión: prueba de que arranca en este equipo.
fn version_de(programa: &Path) -> Result<String, String> {
    let mal = |e: std::io::Error| format!("la versión nueva no arranca en este equipo: {e}");
    let mut hijo = Command::new(programa)
        .arg(PREGUNTA)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .sin_ventana()
        .spawn()
        .map_err(mal)?;
    let limite = Instant::now() + Duration::from_secs(30);
    while hijo.try_wait().map_err(mal)?.is_none() {
        if Instant::now() > limite {
            let _ = hijo.kill();
            return Err("la versión nueva no contesta".into());
        }
        thread::sleep(Duration::from_millis(30));
    }
    let salida = hijo.wait_with_output().map_err(mal)?;
    Ok(String::from_utf8_lossy(&salida.stdout).trim().to_string())
}

/// Los archivos de una carpeta, con su ruta desde ella.
fn archivos(base: &Path, dentro: &Path, salida: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for e in std::fs::read_dir(base.join(dentro))? {
        let e = e?;
        let ruta = dentro.join(e.file_name());
        if e.file_type()?.is_dir() { archivos(base, &ruta, salida)? } else { salida.push(ruta) }
    }
    Ok(())
}

/// De `datos` solo se cambian los modelos: lo demás es de la persona.
fn permitido(ruta: &Path) -> bool {
    let partes: Vec<String> = ruta
        .components()
        .map(|c| if let Component::Normal(p) = c { p.to_string_lossy().to_lowercase() } else { "..".into() })
        .collect();
    !partes.iter().any(|p| p == "..") && (partes.first().is_none_or(|p| p != "datos") || partes.get(1).is_some_and(|p| p == "voz") && partes.len() > 2)
}

/// Mueve un archivo (también uno en uso: Windows deja cambiarlo de sitio, no borrarlo).
fn mover(de: &Path, a: &Path) -> std::io::Result<()> {
    if let Some(d) = a.parent() {
        std::fs::create_dir_all(d)?;
    }
    let limite = Instant::now() + INSISTIR;
    loop {
        match std::fs::rename(de, a) {
            Ok(()) => return Ok(()),
            // Otro disco: se copia.
            Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => {
                std::fs::copy(de, a)?;
                return std::fs::remove_file(de);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound || Instant::now() > limite => return Err(e),
            Err(_) => thread::sleep(Duration::from_millis(100)),
        }
    }
}

/// Pone lo preparado. El programa principal va de último: si se va la luz a la mitad, el de antes arranca y deshace.
pub fn poner(lugar: &Lugar, version: &str) -> Result<(), String> {
    let (nueva, anterior) = (lugar.nueva(), lugar.anterior());
    let mut lista = Vec::new();
    archivos(&nueva, Path::new(""), &mut lista).map_err(|e| format!("no pude leer lo descargado: {e}"))?;
    if let Some(mala) = lista.iter().find(|r| !permitido(r)) {
        return Err(format!("la versión nueva quiere cambiar algo tuyo: {}", mala.display()));
    }
    lista.sort_by_key(|r| lugar.raiz.join(r) == lugar.programa);
    for r in &lista {
        let destino = lugar.raiz.join(r);
        let hecho = if destino.symlink_metadata().is_ok() { mover(&destino, &anterior.join(r)) } else { Ok(()) };
        if let Err(e) = hecho.and_then(|()| mover(&nueva.join(r), &destino)) {
            deshacer(lugar);
            return Err(format!("no pude cambiar {}: {e}", destino.display()));
        }
    }
    if let Err(e) = std::fs::write(lugar.puesta(), version) {
        deshacer(lugar);
        return Err(format!("no pude terminar: {e}"));
    }
    procesos::anotar_version(&lugar.raiz, version);
    Ok(())
}

/// Vuelve a poner lo que había.
fn deshacer(lugar: &Lugar) {
    let mut lista = Vec::new();
    let _ = archivos(&lugar.anterior(), Path::new(""), &mut lista);
    for r in lista {
        let destino = lugar.raiz.join(&r);
        // Lo nuevo que alcanzó a llegar vuelve a su carpeta (borrarlo fallaría si está en uso).
        let _ = std::fs::rename(&destino, lugar.nueva().join(&r));
        let _ = mover(&lugar.anterior().join(&r), &destino);
    }
}

/// Al arrancar: la versión que se acaba de poner, si es el caso. Deshace lo que quedó a medias y recoge lo que sobra.
pub fn terminar(lugar: &Lugar) -> Option<String> {
    if !lugar.trabajo.is_dir() {
        return None;
    }
    let puesta = std::fs::read_to_string(lugar.puesta()).ok();
    if puesta.is_none() {
        deshacer(lugar);
    }
    let trabajo = lugar.trabajo.clone();
    thread::spawn(move || {
        // Los programas de antes pueden tardar en cerrarse.
        for _ in 0..20 {
            if std::fs::remove_dir_all(&trabajo).is_ok() {
                break;
            }
            thread::sleep(Duration::from_secs(1));
        }
    });
    puesta.filter(|v| v == VERSION)
}

/// Abre la versión nueva; esta tiene que cerrarse enseguida.
pub fn reabrir(lugar: &Lugar) -> Result<(), String> {
    procesos::reabrir(&lugar.programa).map_err(|e| format!("no pude volver a abrir: {e}"))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    struct Carpeta(PathBuf);

    impl Drop for Carpeta {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn escribir(ruta: PathBuf, texto: &str) {
        std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
        std::fs::write(ruta, texto).unwrap();
    }

    fn leer(ruta: PathBuf) -> String {
        std::fs::read_to_string(ruta).unwrap_or_default()
    }

    /// Una instalación con su configuración y una versión nueva ya preparada.
    fn escena(nombre: &str) -> (Carpeta, Lugar, String) {
        let base = std::env::temp_dir().join(format!("flexdive-version-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let l = Lugar::de(&base, &base.join("datos"));
        let exe = ejecutable("flexdive");
        for (r, t) in [(exe.as_str(), "vieja"), ("lib.bin", "vieja"), ("datos/flexdive.toml", "la mía"), ("datos/voz/a.onnx", "vieja")] {
            escribir(base.join(r), t);
        }
        for r in [exe.as_str(), "lib.bin", "mas/otra.bin", "datos/voz/a.onnx"] {
            escribir(l.nueva().join(r), "nueva");
        }
        (Carpeta(base), l, exe)
    }

    #[test]
    fn cambia_los_programas_y_deja_lo_tuyo() {
        let (c, l, exe) = escena("bien");
        poner(&l, VERSION).unwrap();
        for r in [exe.as_str(), "lib.bin", "mas/otra.bin", "datos/voz/a.onnx"] {
            assert_eq!(leer(c.0.join(r)), "nueva", "{r}");
        }
        assert_eq!(leer(c.0.join("datos/flexdive.toml")), "la mía");
        assert_eq!(terminar(&l).as_deref(), Some(VERSION));
        for _ in 0..50 {
            if !l.trabajo.exists() {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert!(!l.trabajo.exists());
        assert_eq!(terminar(&l), None);
    }

    #[test]
    fn nunca_toca_lo_de_la_persona() {
        let (c, l, exe) = escena("mala");
        escribir(l.nueva().join("datos/flexdive.toml"), "otra");
        assert!(poner(&l, VERSION).unwrap_err().contains("algo tuyo"));
        assert_eq!((leer(c.0.join("datos/flexdive.toml")), leer(c.0.join(exe))), ("la mía".into(), "vieja".into()));
        for (r, bien) in [("oido", true), ("licencias/a.txt", true), ("datos/voz/b/c.onnx", true), ("datos", false), ("datos/voz", false), ("DATOS/recetas.json", false), ("../x", false), ("/etc/x", false)] {
            assert_eq!(permitido(Path::new(r)), bien, "{r}");
        }
    }

    #[test]
    fn si_se_corta_a_la_mitad_vuelve_la_de_antes() {
        let (c, l, exe) = escena("corte");
        // Alcanzó a cambiar un archivo y se fue la luz.
        mover(&c.0.join("lib.bin"), &l.anterior().join("lib.bin")).unwrap();
        mover(&l.nueva().join("lib.bin"), &c.0.join("lib.bin")).unwrap();
        assert_eq!(terminar(&l), None);
        assert_eq!((leer(c.0.join("lib.bin")), leer(c.0.join(exe))), ("vieja".into(), "vieja".into()));
    }

    #[test]
    fn si_no_puede_cambiar_uno_deshace_todos() {
        let (c, l, exe) = escena("fallo");
        // Donde va un archivo nuevo hay otro con el nombre de su carpeta.
        escribir(c.0.join("mas"), "estorbo");
        assert!(poner(&l, VERSION).is_err());
        assert_eq!((leer(c.0.join("lib.bin")), leer(c.0.join(exe)), leer(c.0.join("datos/voz/a.onnx"))), ("vieja".into(), "vieja".into(), "vieja".into()));
    }

    #[test]
    fn en_mac_cambia_la_aplicacion_y_los_datos_van_aparte() {
        let l = Lugar::de(Path::new("/Applications/flexDive.app/Contents/MacOS"), Path::new("/Users/ana/Library/flexDive"));
        assert_eq!(l.raiz, Path::new("/Applications/flexDive.app/Contents"));
        assert_eq!(l.trabajo, Path::new("/Users/ana/Library/flexDive/actualizacion"));
    }
}
