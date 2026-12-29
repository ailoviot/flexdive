//! Lo que hay en el menú Inicio y cómo abrirlo.

use std::ffi::c_void;

use anyhow::Result;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, KF_FLAG_DEFAULT, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC,
    SHELLEXECUTEINFOW, SHGetKnownFolderItem, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, w};

use crate::dominio::Programa;

/// Abre uno del menú Inicio por su identificador: vale igual para las apps de la Tienda, Office o un programa clásico.
pub fn abrir_del_inicio(id: &str) -> bool {
    abrir(&format!("shell:AppsFolder\\{id}"), None)
}

/// Abre un programa, un archivo o una dirección con lo que Windows tenga para ello. `false` si no pudo (sin cuadros de error).
pub fn abrir(archivo: &str, argumentos: Option<&str>) -> bool {
    let h_archivo = HSTRING::from(archivo);
    let h_args = argumentos.map(HSTRING::from);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
        lpVerb: w!("open"),
        lpFile: PCWSTR(h_archivo.as_ptr()),
        lpParameters: h_args.as_ref().map_or(PCWSTR::null(), |a| PCWSTR(a.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.is_ok()
}

/// Los programas del menú Inicio. En un hilo propio: el shell quiere COM de apartamento único.
pub fn leer() -> Result<Vec<Programa>> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let carpeta: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let elementos: IEnumShellItems = carpeta.BindToHandler(None, &BHID_EnumItems)?;
        let mut lista = Vec::new();
        loop {
            let mut uno = [None];
            let mut n = 0u32;
            if elementos.Next(&mut uno, Some(&mut n)).is_err() || n == 0 {
                break;
            }
            let Some(item) = uno[0].take() else { break };
            let texto = |sigdn| -> Option<String> {
                let p = item.GetDisplayName(sigdn).ok()?;
                let s = p.to_string().ok();
                CoTaskMemFree(Some(p.0 as *const c_void));
                s
            };
            if let (Some(nombre), Some(id)) = (texto(SIGDN_NORMALDISPLAY), texto(SIGDN_PARENTRELATIVEPARSING)) {
                lista.push(Programa { nombre, id });
            }
        }
        Ok(lista)
    }
}
