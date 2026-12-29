//! Las sesiones de audio de Windows dicen qué programa graba.

use windows::Win32::Media::Audio::{
    AudioSessionStateActive, DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::core::Interface;

pub fn usando_microfono() -> Vec<String> {
    super::preparar_hilo();
    // SAFETY: este hilo ya tiene COM.
    unsafe { sesiones() }.unwrap_or_default()
}

unsafe fn sesiones() -> windows::core::Result<Vec<String>> {
    let mut programas = Vec::new();
    unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let entradas = en.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        for k in 0..entradas.GetCount()? {
            let Ok(gestor) = entradas.Item(k)?.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
            let lista = gestor.GetSessionEnumerator()?;
            for i in 0..lista.GetCount()? {
                let Ok(s) = lista.GetSession(i) else { continue };
                if s.GetState() != Ok(AudioSessionStateActive) {
                    continue;
                }
                let Ok(s2) = s.cast::<IAudioSessionControl2>() else { continue };
                // «{…}|\Device\…\chrome.exe%b{…}»
                let id = s2.GetSessionIdentifier().ok().and_then(|p| p.to_string().ok()).unwrap_or_default();
                let exe = id.split('|').nth(1).unwrap_or(&id).split('%').next().unwrap_or("");
                programas.push(exe.rsplit('\\').next().unwrap_or(exe).to_string());
            }
        }
    }
    Ok(programas)
}
