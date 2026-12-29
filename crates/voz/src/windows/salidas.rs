use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, WAVEOUTCAPSW, eCapture, eConsole, eRender,
    waveOutGetDevCapsW, waveOutGetNumDevs,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, STGM_READ};

use crate::salidas::Salida;

/// PKEY_Device_FriendlyName (escrita aquí para no pedir otra parte de la API de Windows).
const NOMBRE: PROPERTYKEY = PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };

pub fn lista() -> Vec<Salida> {
    super::preparar_hilo();
    // SAFETY: este hilo ya tiene COM.
    unsafe { leer() }.unwrap_or_default()
}

unsafe fn leer() -> windows::core::Result<Vec<Salida>> {
    unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let pred = en.GetDefaultAudioEndpoint(eRender, eConsole).and_then(|d| d.GetId()).ok().and_then(|p| p.to_string().ok());
        let todas = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let mut v = Vec::new();
        for i in 0..todas.GetCount()? {
            let Ok(d) = todas.Item(i) else { continue };
            let id = d.GetId().ok().and_then(|p| p.to_string().ok());
            let nombre = d.OpenPropertyStore(STGM_READ).and_then(|p| p.GetValue(&NOMBRE)).map(|n| n.to_string()).unwrap_or_default();
            if !nombre.trim().is_empty() {
                v.push(Salida { nombre, predeterminada: id.is_some() && id == pred });
            }
        }
        Ok(v)
    }
}

/// La salida que se llama así, con su posición entre las salidas conectadas (la que usa el cancelador de eco).
/// `None` si no se eligió ninguna o ya no está conectada.
pub fn buscar(nombre: &str) -> Option<(u32, IMMDevice)> {
    let nombre = nombre.trim();
    if nombre.is_empty() {
        return None;
    }
    unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let todas = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).ok()?;
        for i in 0..todas.GetCount().ok()? {
            let Ok(d) = todas.Item(i) else { continue };
            let n = d.OpenPropertyStore(STGM_READ).and_then(|p| p.GetValue(&NOMBRE)).map(|n| n.to_string()).unwrap_or_default();
            if n.trim() == nombre {
                return Some((i, d));
            }
        }
        None
    }
}

/// La posición del micrófono predeterminado entre los micrófonos conectados.
pub fn indice_microfono() -> Option<u32> {
    unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let pred = en.GetDefaultAudioEndpoint(eCapture, eConsole).ok()?.GetId().ok()?.to_string().ok()?;
        let todos = en.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE).ok()?;
        (0..todos.GetCount().ok()?).find(|&i| {
            todos.Item(i).ok().and_then(|d| d.GetId().ok()).and_then(|p| p.to_string().ok()).as_deref() == Some(pred.as_str())
        })
    }
}

/// El número de `waveOut` de esa salida (Windows corta su nombre a 31 letras: basta con que empiece igual).
/// `None`: la de Windows (no se eligió ninguna o ya no está conectada).
pub fn numero_waveout(nombre: &str) -> Option<u32> {
    let nombre: Vec<u16> = nombre.trim().encode_utf16().collect();
    if nombre.is_empty() {
        return None;
    }
    let n = unsafe { waveOutGetNumDevs() };
    (0..n).find(|&i| {
        let mut caps = WAVEOUTCAPSW::default();
        let ok = unsafe { waveOutGetDevCapsW(i as usize, &mut caps, std::mem::size_of::<WAVEOUTCAPSW>() as u32) } == 0;
        // La estructura va empaquetada: se copia el nombre antes de mirarlo.
        let corto = caps.szPname;
        let largo = corto.iter().position(|&c| c == 0).unwrap_or(corto.len());
        ok && largo > 0 && nombre.starts_with(&corto[..largo])
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn sin_eleccion_es_la_de_windows() {
        assert_eq!(numero_waveout(""), None);
        assert_eq!(numero_waveout("   "), None);
        assert_eq!(numero_waveout("Una salida que no existe en ningún PC"), None);
    }
}
