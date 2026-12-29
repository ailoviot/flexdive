//! Herramienta de desarrollo: mide cuánto suena cada programa por los parlantes (el pico de su sesión de audio),
//! sin oírlo. Sirve para comprobar que una voz suena de verdad.
//! Uso: cargo run --release -p voz --example medidor -- <segundos>
//! Anota cada 100 ms los programas que suenan (pico > 0,01) y al final cuánto tiempo sonó cada uno.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume,
    MMDeviceEnumerator, eConsole, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::core::Interface;

/// El programa de una sesión de audio, por su identificador («…\\boca.exe%b{…}»), sin más permisos de Windows.
fn nombre_de(s2: &IAudioSessionControl2) -> String {
    let id = unsafe { s2.GetSessionIdentifier().ok().and_then(|p| p.to_string().ok()) }.unwrap_or_default();
    let exe = id.split('|').nth(1).unwrap_or(&id).split('%').next().unwrap_or("");
    let nombre = exe.rsplit('\\').next().unwrap_or(exe);
    if nombre.is_empty() { format!("pid {}", unsafe { s2.GetProcessId() }.unwrap_or(0)) } else { nombre.to_string() }
}

pub fn main() -> Result<()> {
    let segundos: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(10);
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().context("COM")? };
    let mut gestores: Vec<(String, IAudioSessionManager2)> = Vec::new();
    // Primero, cómo está cada sesión en el mezclador de volumen de Windows (silenciada, volumen, estado), en cada
    // salida activa (la predeterminada va marcada).
    unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let pred = en.GetDefaultAudioEndpoint(eRender, eConsole)?.GetId()?.to_string()?;
        let salidas = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        gestores.clear();
        for k in 0..salidas.GetCount()? {
            let d = salidas.Item(k)?;
            let id = d.GetId()?.to_string()?;
            // PKEY_Device_FriendlyName, escrito a mano para no pedir otra parte de la API.
            let clave = windows::Win32::Foundation::PROPERTYKEY {
                fmtid: windows::core::GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
                pid: 14,
            };
            let nombre = d
                .OpenPropertyStore(windows::Win32::System::Com::STGM_READ)
                .and_then(|p| p.GetValue(&clave))
                .map(|v| v.to_string())
                .unwrap_or_default();
            println!("salida {k} «{nombre}»{}", if id == pred { " (predeterminada)" } else { "" });
            let g = d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)?;
            gestores.push((format!("salida {k}"), g.clone()));
            let lista = g.GetSessionEnumerator()?;
            for i in 0..lista.GetCount()? {
                let Ok(s) = lista.GetSession(i) else { continue };
                let Ok(s2) = s.cast::<IAudioSessionControl2>() else { continue };
                let Ok(v) = s.cast::<ISimpleAudioVolume>() else { continue };
                println!(
                    "  sesión {} (pid {}): volumen {:.2}, silenciada {}, estado {}",
                    nombre_de(&s2),
                    s2.GetProcessId().unwrap_or(0),
                    v.GetMasterVolume().unwrap_or(-1.0),
                    v.GetMute().map(|m| m.as_bool()).unwrap_or(false),
                    s.GetState().map(|e| e.0).unwrap_or(-1)
                );
            }
        }
    }
    let inicio = Instant::now();
    let mut sonando: BTreeMap<String, u32> = BTreeMap::new();
    while inicio.elapsed() < Duration::from_secs(segundos) {
        let mut ahora = Vec::new();
        for (salida, gestor) in &gestores { unsafe {
            let lista = gestor.GetSessionEnumerator()?;
            for i in 0..lista.GetCount()? {
                let Ok(s) = lista.GetSession(i) else { continue };
                let Ok(s2) = s.cast::<IAudioSessionControl2>() else { continue };
                let Ok(m) = s.cast::<IAudioMeterInformation>() else { continue };
                let pico = m.GetPeakValue().unwrap_or(0.0);
                if pico > 0.01 {
                    let nombre = format!("{} en {salida}", nombre_de(&s2));
                    ahora.push(format!("{nombre} {pico:.2}"));
                    *sonando.entry(nombre).or_default() += 1;
                }
            }
        } }
        if !ahora.is_empty() {
            println!("{:>5.1} s  {}", inicio.elapsed().as_secs_f32(), ahora.join(" · "));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    println!("— sonó —");
    for (nombre, n) in sonando {
        println!("{nombre}: {:.1} s", n as f32 / 10.0);
    }
    Ok(())
}
