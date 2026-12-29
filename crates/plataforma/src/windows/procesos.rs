use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

pub const NPM: &str = "npm.cmd";
/// Busca un archivo con ese nombre y no lo encuentra.
pub const MUDO: &str = "where";
const SIN_VENTANA: u32 = 0x0800_0000;
const CON_VENTANA_NUEVA: u32 = 0x0000_0010;

pub fn sin_ventana(c: &mut Command) {
    c.creation_flags(SIN_VENTANA);
}

pub fn en_su_ventana(c: &mut Command) {
    c.creation_flags(CON_VENTANA_NUEVA);
}

/// Un «trabajo» de Windows que cierra a los hijos cuando se cierra flexDive.
pub fn atar_a_flexdive(hijo: &Child) {
    use std::os::windows::io::AsRawHandle;
    use std::sync::OnceLock;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    static TRABAJO: OnceLock<Option<usize>> = OnceLock::new();
    let trabajo = TRABAJO.get_or_init(|| unsafe {
        let job = CreateJobObjectW(None, windows::core::PCWSTR::null()).ok()?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK;
        let tam = std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
        SetInformationJobObject(job, JobObjectExtendedLimitInformation, &info as *const _ as *const core::ffi::c_void, tam).ok()?;
        // El identificador queda abierto mientras viva flexDive; al morir, Windows cierra el trabajo.
        Some(job.0 as usize)
    });
    if let Some(j) = trabajo {
        unsafe {
            let _ = AssignProcessToJobObject(HANDLE(*j as *mut core::ffi::c_void), HANDLE(hijo.as_raw_handle()));
        }
    }
}

pub fn del_sistema(nombre: &str) -> PathBuf {
    let raiz = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    Path::new(&raiz).join("System32").join(format!("{nombre}.exe"))
}

pub fn carpetas_de_node() -> Vec<PathBuf> {
    ["ProgramFiles", "ProgramW6432"].iter().filter_map(std::env::var_os).map(|d| Path::new(&d).join("nodejs")).collect()
}

pub fn carpeta_de_npm() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| Path::new(&d).join("npm"))
}

pub fn sha256(archivo: &Path) -> std::io::Result<String> {
    let mut c = Command::new(del_sistema("certutil"));
    sin_ventana(&mut c);
    let salida = c.arg("-hashfile").arg(archivo).arg("SHA256").output()?;
    Ok(String::from_utf8_lossy(&salida.stdout).into_owned())
}
