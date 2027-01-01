//! Las versiones nuevas: qué dice el aviso publicado y si le sirve a esta copia. Aquí no se baja nada: eso lo hace la app.

use serde::Deserialize;

/// Dónde se publican.
pub const ORIGEN: &str = "https://github.com/ailoviot/flexdive/releases";
/// La mitad pública de la llave con que se firma cada aviso (`plataforma/examples/firmar.rs`): solo se instala lo firmado.
/// Al compilar para una prueba se puede poner otra; un programa ya compilado no la cambia.
pub const LLAVE: &str = match option_env!("FLEXDIVE_LLAVE_DE_PRUEBA") {
    Some(l) => l,
    None => "77804dc0b28009d387603849e7b564bf75c26f3785bd0ee6fcaf8ea791c397b1",
};
/// El aviso dice, para cada sistema, qué paquete bajar. Va con su firma al lado.
pub const AVISO: &str = "actualizacion.json";
pub const FIRMA: &str = "actualizacion.json.firma";
/// Un paquete más grande que esto no es una actualización.
const TOPE_BYTES: u64 = 3 << 30;

#[derive(Deserialize)]
struct Aviso {
    version: String,
    sistemas: std::collections::BTreeMap<String, Paquete>,
}

#[derive(Deserialize)]
struct Paquete {
    archivo: String,
    sha256: String,
    bytes: u64,
}

/// Una versión más nueva que la instalada, lista para bajar.
#[derive(Clone, Debug, PartialEq)]
pub struct Novedad {
    pub version: String,
    pub archivo: String,
    pub sha256: String,
    pub bytes: u64,
}

impl Novedad {
    pub fn url(&self, origen: &str) -> String {
        format!("{origen}/download/v{}/{}", self.version, self.archivo)
    }

    pub fn megas(&self) -> u64 {
        self.bytes.div_ceil(1_000_000)
    }
}

/// «1.12.3» en números, para comparar.
fn numeros(version: &str) -> Option<[u32; 3]> {
    let mut partes = version.split('.').map(|p| p.parse::<u32>().ok().filter(|n| n.to_string() == p));
    let v = [partes.next()??, partes.next()??, partes.next()??];
    partes.next().is_none().then_some(v)
}

/// Lee el aviso (ya con la firma comprobada). `None`: no hay nada más nuevo para este sistema.
/// Nunca vuelve a una versión anterior, aunque el aviso esté bien firmado.
pub fn novedad(aviso: &[u8], actual: &str, sistema: &str) -> Result<Option<Novedad>, String> {
    let a: Aviso = serde_json::from_slice(aviso).map_err(|e| format!("el aviso de versiones no se entiende: {e}"))?;
    let nueva = numeros(&a.version).ok_or("el aviso trae una versión que no se entiende")?;
    let actual = numeros(actual).ok_or("no sé qué versión es esta")?;
    if nueva <= actual {
        return Ok(None);
    }
    let Some(p) = a.sistemas.into_iter().find(|(s, _)| s == sistema).map(|(_, p)| p) else { return Ok(None) };
    let nombre_bueno = p.archivo.ends_with(".tar.gz") && p.archivo.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) && !p.archivo.starts_with('.');
    let resumen_bueno = p.sha256.len() == 64 && p.sha256.chars().all(|c| c.is_ascii_hexdigit());
    if !nombre_bueno || !resumen_bueno || p.bytes == 0 || p.bytes > TOPE_BYTES {
        return Err("el aviso trae un paquete que no es válido".into());
    }
    Ok(Some(Novedad { version: a.version, archivo: p.archivo, sha256: p.sha256.to_lowercase(), bytes: p.bytes }))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn aviso(version: &str, archivo: &str) -> Vec<u8> {
        let r = "A".repeat(64);
        format!(r#"{{"version":"{version}","sistemas":{{"windows-x86_64":{{"archivo":"{archivo}","sha256":"{r}","bytes":17000001}}}}}}"#).into_bytes()
    }

    #[test]
    fn solo_lo_mas_nuevo_y_para_este_sistema() {
        let a = aviso("0.10.0", "flexDive-Windows-actualizacion.tar.gz");
        let n = novedad(&a, "0.9.9", "windows-x86_64").unwrap().unwrap();
        assert_eq!((n.version.as_str(), n.megas(), n.sha256.as_str()), ("0.10.0", 18, "a".repeat(64).as_str()));
        assert_eq!(n.url(ORIGEN), "https://github.com/ailoviot/flexdive/releases/download/v0.10.0/flexDive-Windows-actualizacion.tar.gz");
        assert_eq!(novedad(&a, "0.10.0", "windows-x86_64"), Ok(None));
        assert_eq!(novedad(&a, "0.11.0", "windows-x86_64"), Ok(None));
        assert_eq!(novedad(&a, "0.9.9", "linux-x86_64"), Ok(None));
        // Se comparan números, no letras: después de la 0.1.9 va la 0.1.10.
        assert!(novedad(&aviso("0.1.10", "x.tar.gz"), "0.1.9", "windows-x86_64").unwrap().is_some());
        assert_eq!(novedad(&aviso("0.1.9", "x.tar.gz"), "0.1.10", "windows-x86_64"), Ok(None));
    }

    #[test]
    fn un_aviso_raro_no_pasa() {
        for archivo in ["../x.tar.gz", "a/b.tar.gz", "x.exe", ".tar.gz", "a b.tar.gz"] {
            assert!(novedad(&aviso("9.0.0", archivo), "0.1.0", "windows-x86_64").is_err(), "{archivo}");
        }
        for version in ["9", "9.0", "9.0.0.0", "9.0.x", "09.0.0", "9.0.0/..", ""] {
            assert!(novedad(&aviso(version, "x.tar.gz"), "0.1.0", "windows-x86_64").is_err(), "{version}");
        }
        assert!(novedad(b"hola", "0.1.0", "windows-x86_64").is_err());
    }
}
