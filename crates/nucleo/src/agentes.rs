//! Los agentes de cada empresa que piensan con TU suscripción (no con una clave): ChatGPT con Codex, Gemini con
//! Antigravity, Copilot, Grok… Todos hablan ACP, así que el mismo cerebro (`cerebro::acp`) los maneja.
//!
//! - El catálogo de aquí dice qué agente es de qué empresa y con qué planes se entra; cómo se descarga y se
//!   arranca lo dice el registro oficial de ACP (agentclientprotocol.com), así cada instalación trae su última
//!   versión verificada (con su SHA-256 cuando lo publica).
//! - Claude va aparte (`claude-code`): ya estaba, con su propio cerebro.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// El registro oficial de agentes ACP (versión, descarga por sistema, argumentos).
pub const REGISTRO: &str = "https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json";

/// Claude Code, el primero de la lista: su cerebro propio, no ACP.
pub const CLAUDE: &str = "claude-code";

/// OpenCode: va aparte de las suscripciones (modelos gratis y tus cuentas), pero se instala igual.
pub const OPENCODE: &str = "opencode";

/// La página oficial de descargas de Claude Code (la misma de su instalador): no está en el registro de ACP.
pub const DESCARGAS_DE_CLAUDE: &str = "https://downloads.claude.ai/claude-code-releases";

/// Un agente que usa la suscripción de su empresa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Agente {
    /// Su id en el registro de ACP (y en la configuración, como `tipo` del cerebro).
    pub id: &'static str,
    /// Lo que la gente conoce («ChatGPT», «Gemini»).
    pub nombre: &'static str,
    pub empresa: &'static str,
    /// El programa que se instala («Codex», «Antigravity»).
    pub herramienta: &'static str,
    /// Con qué planes se entra (nombres comerciales, no se traducen).
    pub planes: &'static str,
    /// Dónde ver los planes.
    pub pagina: &'static str,
    /// El método de entrada de ACP que corresponde a la suscripción (vacío = el primero que no sea una clave).
    pub metodo: &'static str,
}

const fn agente(
    id: &'static str,
    nombre: &'static str,
    empresa: &'static str,
    herramienta: &'static str,
    planes: &'static str,
    pagina: &'static str,
    metodo: &'static str,
) -> Agente {
    Agente { id, nombre, empresa, herramienta, planes, pagina, metodo }
}

/// Los de suscripción, en el orden del panel (Claude primero).
pub const AGENTES: [Agente; 9] = [
    agente(CLAUDE, "Claude", "Anthropic", "Claude Code", "Pro, Max", "https://claude.com/pricing", ""),
    agente("codex-acp", "ChatGPT", "OpenAI", "Codex", "Plus, Pro, Business", "https://chatgpt.com/pricing", "chatgpt"),
    agente("antigravity-acp", "Gemini", "Google", "Antigravity", "Google AI Pro, Ultra", "https://antigravity.google/docs/plans", ""),
    agente("github-copilot-cli", "Copilot", "GitHub", "Copilot CLI", "Copilot Free, Pro, Pro+", "https://github.com/features/copilot/plans", ""),
    agente("grok-build", "Grok", "xAI", "Grok Build", "SuperGrok, X Premium+", "https://x.ai/grok", ""),
    agente("mistral-vibe", "Mistral", "Mistral AI", "Vibe", "Le Chat Pro, Team", "https://mistral.ai/pricing", ""),
    agente("kimi-code", "Kimi", "Moonshot AI", "Kimi Code", "Kimi", "https://www.kimi.com", ""),
    agente("qwen-code", "Qwen", "Alibaba", "Qwen Code", "Qwen Plus, Pro", "https://chat.qwen.ai", ""),
    agente("cursor", "Cursor", "Cursor", "Cursor Agent", "Pro, Ultra", "https://cursor.com/pricing", ""),
];

/// Un agente de suscripción por su id (Claude incluido).
pub fn buscar(id: &str) -> Option<&'static Agente> {
    AGENTES.iter().find(|a| a.id == id.trim())
}

/// ¿Es uno de los de suscripción que van por ACP (todos menos Claude)?
pub fn es_acp(id: &str) -> bool {
    buscar(id).is_some_and(|a| a.id != CLAUDE)
}

/// Posición en [`AGENTES`] (uno desconocido es Claude).
pub fn indice(id: &str) -> usize {
    AGENTES.iter().position(|a| a.id == id.trim()).unwrap_or(0)
}

/// El nombre en su botón: la marca y, si su herramienta se conoce por otro nombre, también ese («ChatGPT · Codex»,
/// «Gemini · Antigravity»: el 21-12 buscabas Codex y Antigravity en la pestaña y no los veías).
pub fn etiqueta(a: &Agente) -> String {
    if matches!(a.herramienta, "Codex" | "Antigravity") { format!("{} · {}", a.nombre, a.herramienta) } else { a.nombre.to_string() }
}

/// Cómo se consigue un agente, según el registro.
#[derive(Clone, Debug, PartialEq)]
pub enum Distribucion {
    /// Un archivo para descargar (zip, tar.gz o el .exe mismo) y el programa que trae dentro.
    Binario { url: String, programa: String, argumentos: Vec<String>, entorno: Vec<(String, String)>, sha256: Option<String> },
    /// Un paquete de npm (se instala con npm en la carpeta del agente y corre con Node.js).
    Npm { paquete: String, argumentos: Vec<String>, entorno: Vec<(String, String)> },
}

/// El sistema de este PC con el nombre del registro («windows-x86_64», «linux-aarch64», «darwin-aarch64»…).
pub fn plataforma() -> String {
    let so = if cfg!(target_os = "macos") { "darwin" } else { std::env::consts::OS };
    format!("{so}-{}", std::env::consts::ARCH)
}

fn textos(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array).into_iter().flatten().filter_map(|a| a.as_str().map(str::to_string)).collect()
}

fn entorno(v: Option<&Value>) -> Vec<(String, String)> {
    v.and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
        .collect()
}

/// La versión y cómo se consigue un agente en esta plataforma: la descarga directa si la hay (no necesita Node.js),
/// si no, su paquete de npm.
pub fn distribucion(registro: &Value, id: &str, plataforma: &str) -> Option<(String, Distribucion)> {
    let a = registro.get("agents")?.as_array()?.iter().find(|a| a.get("id").and_then(Value::as_str) == Some(id))?;
    let version = a.get("version").and_then(Value::as_str).unwrap_or("").to_string();
    let d = a.get("distribution")?;
    if let Some(b) = d.pointer(&format!("/binary/{plataforma}")) {
        let url = b.get("archive").and_then(Value::as_str)?.to_string();
        let programa = b.get("cmd").and_then(Value::as_str)?.to_string();
        return Some((
            version,
            Distribucion::Binario {
                url,
                programa,
                argumentos: textos(b.get("args")),
                entorno: entorno(b.get("env")),
                sha256: b.get("sha256").and_then(Value::as_str).map(str::to_lowercase),
            },
        ));
    }
    let n = d.get("npx")?;
    Some((
        version,
        Distribucion::Npm {
            paquete: n.get("package").and_then(Value::as_str)?.to_string(),
            argumentos: textos(n.get("args")),
            entorno: entorno(n.get("env")),
        },
    ))
}

/// Claude Code según el manifiesto oficial de su versión: un solo programa, con su SHA-256. `so` y `arch`, los de Rust.
pub fn distribucion_de_claude(manifiesto: &Value, so: &str, arch: &str) -> Option<(String, Distribucion)> {
    let so = match so {
        "windows" => "win32",
        "macos" => "darwin",
        otro => otro,
    };
    let sistema = format!("{so}-{}", if arch == "aarch64" { "arm64" } else { "x64" });
    let version = manifiesto.get("version")?.as_str().filter(|v| v.starts_with(|c: char| c.is_ascii_digit()) && !v.contains(['/', '\\']))?;
    let p = manifiesto.get("platforms")?.get(&sistema)?;
    let programa = p.get("binary")?.as_str().filter(|b| matches!(*b, "claude" | "claude.exe"))?;
    Some((
        version.to_string(),
        Distribucion::Binario {
            url: format!("{DESCARGAS_DE_CLAUDE}/{version}/{sistema}/{programa}"),
            programa: programa.to_string(),
            argumentos: Vec::new(),
            entorno: Vec::new(),
            // Sin su suma no se instala.
            sha256: Some(p.get("checksum")?.as_str()?.to_lowercase()),
        },
    ))
}

/// El nombre de un paquete sin su versión («@github/copilot@1.0.129» → «@github/copilot»).
pub fn nombre_de_paquete(paquete: &str) -> &str {
    match paquete.rfind('@') {
        Some(i) if i > 0 => &paquete[..i],
        _ => paquete,
    }
}

/// El programa que declara un paquete de npm en su `package.json` (`bin`): el único, o el que se llama como el
/// paquete; ruta relativa a la carpeta del paquete.
pub fn programa_de_paquete(package_json: &Value, paquete: &str) -> Option<String> {
    let bin = package_json.get("bin")?;
    if let Some(s) = bin.as_str() {
        return Some(s.to_string());
    }
    let mapa = bin.as_object()?;
    let corto = nombre_de_paquete(paquete).rsplit('/').next().unwrap_or("");
    mapa.get(corto)
        .or_else(|| (mapa.len() == 1).then(|| mapa.values().next()).flatten())
        .or_else(|| mapa.iter().find(|(k, _)| corto.starts_with(k.as_str()) || k.starts_with(corto)).map(|(_, v)| v))
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// El nombre con que se guarda lo descargado: el último tramo de la dirección, sin consulta.
pub fn archivo_de_url(url: &str) -> String {
    let sin = url.split(['?', '#']).next().unwrap_or(url);
    let nombre = sin.rsplit('/').next().unwrap_or("descarga");
    let limpio: String = nombre.chars().map(|c| if r#"<>:"/\|?*"#.contains(c) || c.is_control() { '_' } else { c }).collect();
    if limpio.is_empty() { "descarga".into() } else { limpio }
}

/// ¿Hay que descomprimirlo? (zip, tar.gz…; un .exe se usa tal cual).
pub fn es_comprimido(archivo: &str) -> bool {
    let a = archivo.to_lowercase();
    [".zip", ".tar.gz", ".tgz", ".tar.xz", ".tar.bz2", ".tar"].iter().any(|e| a.ends_with(e))
}

/// Lo que quedó instalado (se guarda en `instalado.json`, en la carpeta del agente).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Instalado {
    pub version: String,
    /// El programa (o el script, si corre con Node.js): en el archivo, relativo a la carpeta del agente; al leerlo,
    /// la ruta completa.
    pub programa: String,
    pub argumentos: Vec<String>,
    pub entorno: BTreeMap<String, String>,
    /// Corre con Node.js (`node <programa> <argumentos>`).
    pub con_node: bool,
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use serde_json::json;

    #[test]
    fn claude_code_de_su_manifiesto() {
        let m = json!({ "version": "2.1.358", "platforms": {
            "win32-x64": { "binary": "claude.exe", "checksum": "AB12" }, "darwin-arm64": { "binary": "claude", "checksum": "cd34" },
            "linux-x64": { "binary": "../otro", "checksum": "ef56" } } });
        let (v, d) = distribucion_de_claude(&m, "windows", "x86_64").unwrap();
        assert_eq!(v, "2.1.358");
        let Distribucion::Binario { url, programa, sha256, .. } = d else { panic!("no es un programa") };
        assert_eq!(url, "https://downloads.claude.ai/claude-code-releases/2.1.358/win32-x64/claude.exe");
        assert_eq!((programa.as_str(), sha256.as_deref()), ("claude.exe", Some("ab12")));
        assert!(distribucion_de_claude(&m, "macos", "aarch64").is_some());
        // Un nombre raro o un sistema que no está: no se instala.
        assert!(distribucion_de_claude(&m, "linux", "x86_64").is_none());
        assert!(distribucion_de_claude(&m, "windows", "aarch64").is_none());
    }

    #[test]
    fn etiquetas_con_su_herramienta() {
        assert_eq!(etiqueta(buscar("codex-acp").unwrap()), "ChatGPT · Codex");
        assert_eq!(etiqueta(buscar("antigravity-acp").unwrap()), "Gemini · Antigravity");
        assert_eq!(etiqueta(buscar(CLAUDE).unwrap()), "Claude");
        assert_eq!(etiqueta(buscar("grok-build").unwrap()), "Grok");
    }

    fn registro() -> Value {
        json!({ "agents": [
            { "id": "antigravity-acp", "version": "1.5.32", "distribution": { "binary": {
                "windows-x86_64": { "archive": "https://storage.googleapis.com/x/windows-x64/cli_windows_x64.exe",
                    "cmd": "./cli_windows_x64.exe", "sha256": "BF14", "args": ["acp", "--process-per-session"] } } } },
            { "id": "codex-acp", "version": "2.16.1", "distribution": { "npx": { "package": "@agentclientprotocol/codex-acp@2.16.1" } } },
            { "id": "kilo", "version": "7.8.32", "distribution": {
                "binary": { "windows-x86_64": { "archive": "https://g/kilo-windows-x64.zip", "cmd": "./kilo.exe", "args": ["acp"] } },
                "npx": { "package": "@kilocode/cli@7.8.32", "args": ["acp"] } } },
            { "id": "auggie", "version": "1.3.1", "distribution": { "npx": { "package": "@augmentcode/auggie@1.3.1",
                "args": ["--acp"], "env": { "AUGMENT_DISABLE_AUTO_UPDATE": "1" } } } }
        ] })
    }

    #[test]
    fn el_registro_dice_como_conseguir_cada_uno() {
        let r = registro();
        let (v, d) = distribucion(&r, "antigravity-acp", "windows-x86_64").unwrap();
        assert_eq!(v, "1.5.32");
        assert_eq!(
            d,
            Distribucion::Binario {
                url: "https://storage.googleapis.com/x/windows-x64/cli_windows_x64.exe".into(),
                programa: "./cli_windows_x64.exe".into(),
                argumentos: vec!["acp".into(), "--process-per-session".into()],
                entorno: vec![],
                sha256: Some("bf14".into()),
            }
        );
        // Sin descarga directa para este sistema: npm.
        assert!(matches!(distribucion(&r, "antigravity-acp", "windows-aarch64"), None));
        let (_, d) = distribucion(&r, "codex-acp", "windows-x86_64").unwrap();
        assert_eq!(d, Distribucion::Npm { paquete: "@agentclientprotocol/codex-acp@2.16.1".into(), argumentos: vec![], entorno: vec![] });
        // Con las dos, la directa (no necesita Node.js).
        assert!(matches!(distribucion(&r, "kilo", "windows-x86_64"), Some((_, Distribucion::Binario { .. }))));
        let (_, d) = distribucion(&r, "auggie", "windows-x86_64").unwrap();
        assert!(matches!(d, Distribucion::Npm { entorno, .. } if entorno == vec![("AUGMENT_DISABLE_AUTO_UPDATE".to_string(), "1".to_string())]));
        assert_eq!(distribucion(&r, "no-existe", "windows-x86_64"), None);
    }

    #[test]
    fn paquetes_de_npm() {
        assert_eq!(nombre_de_paquete("@github/copilot@1.0.129"), "@github/copilot");
        assert_eq!(nombre_de_paquete("cline@3.0.77"), "cline");
        assert_eq!(nombre_de_paquete("@github/copilot"), "@github/copilot");
        let p = json!({ "bin": { "copilot": "npm-loader.js" } });
        assert_eq!(programa_de_paquete(&p, "@github/copilot@1.0.129").as_deref(), Some("npm-loader.js"));
        let p = json!({ "bin": "bin/codex-acp.js" });
        assert_eq!(programa_de_paquete(&p, "@agentclientprotocol/codex-acp@2.16.1").as_deref(), Some("bin/codex-acp.js"));
        let p = json!({ "bin": { "qwen": "cli.js", "qwen-code": "cli2.js" } });
        assert_eq!(programa_de_paquete(&p, "@qwen-code/qwen-code@0.30.9").as_deref(), Some("cli2.js"));
        let p = json!({ "bin": { "kimi": "dist/kimi.js", "kimi-acp": "dist/acp.js" } });
        assert_eq!(programa_de_paquete(&p, "@moonshot-ai/kimi-code@2.10.2").as_deref(), Some("dist/kimi.js"));
    }

    #[test]
    fn descargas() {
        assert_eq!(archivo_de_url("https://x/a/cli_windows_x64.exe"), "cli_windows_x64.exe");
        assert_eq!(archivo_de_url("https://x/download/?channel=muse&file=muse.exe"), "descarga");
        assert_eq!(archivo_de_url("https://g/kilo-windows-x64.zip?x=1"), "kilo-windows-x64.zip");
        assert!(es_comprimido("vibe-acp-windows-x86_64-3.2.4.zip"));
        assert!(es_comprimido("coco.tar.gz"));
        assert!(!es_comprimido("cli_windows_x64.exe"));
    }

    #[test]
    fn el_catalogo() {
        assert_eq!(AGENTES[0].id, CLAUDE);
        assert!(!es_acp(CLAUDE));
        assert!(es_acp("antigravity-acp"));
        assert_eq!(buscar("codex-acp").map(|a| a.nombre), Some("ChatGPT"));
        assert_eq!(indice("antigravity-acp"), 2);
        assert_eq!(indice("otro"), 0);
        let mut ids: Vec<&str> = AGENTES.iter().map(|a| a.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), AGENTES.len());
    }
}
