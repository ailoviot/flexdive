//! Diagnóstico del micrófono: ¿está silenciado?, ¿a qué volumen?, ¿llega sonido? Graba unos segundos del
//! micrófono por defecto y muestra el nivel cada medio segundo.
//! cargo run -p voz --example microfono -- [segundos]
use std::time::{Duration, Instant};

use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    AUDCLNT_SHAREMODE_SHARED, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eConsole,
};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};

pub fn main() -> windows::core::Result<()> {
    let segundos: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(6);
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let enumerador: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let dispositivo = enumerador.GetDefaultAudioEndpoint(eCapture, eConsole)?;
        println!("micrófono por defecto: {}", dispositivo.GetId()?.to_string().unwrap_or_default());
        let volumen: IAudioEndpointVolume = dispositivo.Activate(CLSCTX_ALL, None)?;
        println!("silenciado: {}", volumen.GetMute()?.as_bool());
        println!("volumen: {:.0} %", volumen.GetMasterVolumeLevelScalar()? * 100.0);

        let cliente: IAudioClient = dispositivo.Activate(CLSCTX_ALL, None)?;
        let formato = cliente.GetMixFormat()?;
        let canales = (*formato).nChannels as usize;
        let bits = (*formato).wBitsPerSample;
        let hz = (*formato).nSamplesPerSec;
        println!("formato: {hz} Hz, {canales} canales, {bits} bits");
        cliente.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 10_000_000, 0, formato, None)?;
        let captura: IAudioCaptureClient = cliente.GetService()?;
        cliente.Start()?;
        let inicio = Instant::now();
        let mut pico = 0f32;
        let mut suma = 0f64;
        let mut n = 0u64;
        let mut marca = Duration::ZERO;
        while inicio.elapsed() < Duration::from_secs(segundos) {
            std::thread::sleep(Duration::from_millis(20));
            while captura.GetNextPacketSize()? > 0 {
                let mut datos = std::ptr::null_mut();
                let mut cuadros = 0u32;
                let mut banderas = 0u32;
                captura.GetBuffer(&mut datos, &mut cuadros, &mut banderas, None, None)?;
                let muestras = cuadros as usize * canales;
                for i in 0..muestras {
                    let v = if bits == 32 {
                        *(datos as *const f32).add(i)
                    } else {
                        *(datos as *const i16).add(i) as f32 / 32768.0
                    };
                    pico = pico.max(v.abs());
                    suma += (v as f64) * (v as f64);
                    n += 1;
                }
                captura.ReleaseBuffer(cuadros)?;
            }
            if inicio.elapsed() - marca >= Duration::from_millis(500) {
                marca = inicio.elapsed();
                let rms = if n > 0 { (suma / n as f64).sqrt() } else { 0.0 };
                let db = if rms > 0.0 { 20.0 * rms.log10() } else { -120.0 };
                println!("{:>4.1} s  nivel {:>6.1} dB  pico {:.3}", marca.as_secs_f32(), db, pico);
                pico = 0.0;
                suma = 0.0;
                n = 0;
            }
        }
        cliente.Stop()?;
    }
    Ok(())
}
