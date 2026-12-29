//! Variables del usuario de Windows (`HKCU\\Environment`).

use std::thread;

use anyhow::{Result, bail};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, LPARAM, WPARAM};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW};
use windows::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE};
use windows::core::HSTRING;

const LLAVE_ENTORNO: &str = "Environment";

pub fn guardar(nombre: &str, valor: &str) -> Result<()> {
    let valor: Vec<u16> = valor.encode_utf16().chain(std::iter::once(0)).collect();
    let r = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(LLAVE_ENTORNO),
            &HSTRING::from(nombre),
            REG_SZ.0,
            Some(valor.as_ptr().cast()),
            (valor.len() * 2) as u32,
        )
    };
    if r != ERROR_SUCCESS {
        bail!("no pude guardar la clave ({})", r.0);
    }
    avisar_cambio_de_entorno();
    Ok(())
}

pub fn borrar(nombre: &str) -> Result<()> {
    let r = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(LLAVE_ENTORNO), &HSTRING::from(nombre)) };
    if r != ERROR_SUCCESS && r != ERROR_FILE_NOT_FOUND {
        bail!("no pude borrar la clave ({})", r.0);
    }
    avisar_cambio_de_entorno();
    Ok(())
}

pub fn leer(nombre: &str) -> Option<String> {
    let (llave, valor) = (HSTRING::from(LLAVE_ENTORNO), HSTRING::from(nombre));
    let mut bytes = 0u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, &llave, &valor, RRF_RT_REG_SZ, None, None, Some(&mut bytes)) };
    if r != ERROR_SUCCESS || bytes < 2 {
        return None;
    }
    let mut datos = vec![0u16; bytes as usize / 2 + 1];
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &llave, &valor, RRF_RT_REG_SZ, None, Some(datos.as_mut_ptr().cast()), Some(&mut bytes))
    };
    if r != ERROR_SUCCESS {
        return None;
    }
    let fin = datos.iter().position(|c| *c == 0).unwrap_or(datos.len());
    Some(String::from_utf16_lossy(&datos[..fin]))
}

/// Los programas que se abran después (una consola, por ejemplo) ven la variable nueva. En su hilo: una ventana
/// colgada no debe frenar a nadie.
fn avisar_cambio_de_entorno() {
    thread::spawn(|| unsafe {
        let mut _r = 0usize;
        let _ = SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(windows::core::w!("Environment").as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            2_000,
            Some(&mut _r),
        );
    });
}
