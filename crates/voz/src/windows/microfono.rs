//! El micrófono tal cual: WASAPI en modo compartido.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
    WAVEFORMATEX, eCapture, eConsole,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};

use crate::microfono::Conversor;
use crate::oido::FalloOido;
use crate::vad::{HZ, TRAMO};

const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;
const ACCESO_DENEGADO: i32 = 0x8007_0005_u32 as i32;
const NO_ENCONTRADO: i32 = 0x8007_0490_u32 as i32;

fn traducir(e: &windows::core::Error) -> FalloOido {
    match e.code().0 {
        ACCESO_DENEGADO | NO_ENCONTRADO => FalloOido::Microfono,
        _ => FalloOido::Otro(format!("micrófono: {}", e.message())),
    }
}

struct Formato {
    canales: usize,
    hz: u32,
    flotante: bool,
    bits: u16,
}

pub fn sesion(activo: &Arc<AtomicBool>, pendiente: &mut Vec<f32>, al_tramo: &mut impl FnMut(&[f32])) -> Result<(), FalloOido> {
    // SAFETY: todo se abre y se usa en este hilo, que ya tiene COM; el formato de la mezcla se libera tras usarlo.
    unsafe {
        let enumerador: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|e| traducir(&e))?;
        let dispositivo = enumerador.GetDefaultAudioEndpoint(eCapture, eConsole).map_err(|e| traducir(&e))?;
        let cliente: IAudioClient = dispositivo.Activate(CLSCTX_ALL, None).map_err(|e| traducir(&e))?;

        // Lo ideal: que Windows convierta a 16 kHz mono (con su conversor de calidad).
        let deseado = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
            nChannels: 1,
            nSamplesPerSec: HZ as u32,
            nAvgBytesPerSec: HZ as u32 * 4,
            nBlockAlign: 4,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        let banderas = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        let formato = match cliente.Initialize(AUDCLNT_SHAREMODE_SHARED, banderas, 2_000_000, 0, &deseado, None) {
            Ok(()) => Formato { canales: 1, hz: HZ as u32, flotante: true, bits: 32 },
            Err(e) if e.code().0 == ACCESO_DENEGADO => return Err(FalloOido::Microfono),
            Err(_) => {
                // Si no, el formato del dispositivo y la conversión aquí.
                let cliente2: IAudioClient = dispositivo.Activate(CLSCTX_ALL, None).map_err(|e| traducir(&e))?;
                let mezcla = cliente2.GetMixFormat().map_err(|e| traducir(&e))?;
                let m = *mezcla;
                let etiqueta = m.wFormatTag;
                let bits = m.wBitsPerSample;
                let f = Formato {
                    canales: m.nChannels as usize,
                    hz: m.nSamplesPerSec,
                    flotante: etiqueta == WAVE_FORMAT_IEEE_FLOAT || (etiqueta == WAVE_FORMAT_EXTENSIBLE && bits == 32),
                    bits,
                };
                let r = cliente2.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 2_000_000, 0, mezcla, None);
                CoTaskMemFree(Some(mezcla as *const _));
                r.map_err(|e| traducir(&e))?;
                return leer(&cliente2, f, activo, pendiente, al_tramo);
            }
        };
        leer(&cliente, formato, activo, pendiente, al_tramo)
    }
}

unsafe fn leer(
    cliente: &IAudioClient,
    f: Formato,
    activo: &Arc<AtomicBool>,
    pendiente: &mut Vec<f32>,
    al_tramo: &mut impl FnMut(&[f32]),
) -> Result<(), FalloOido> {
    unsafe {
        let captura: IAudioCaptureClient = cliente.GetService().map_err(|e| traducir(&e))?;
        cliente.Start().map_err(|e| traducir(&e))?;
        let mut conversor = Conversor::nuevo(f.hz);
        let mut mono: Vec<f32> = Vec::with_capacity(4_096);
        let resultado = (|| {
            while activo.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(10));
                while captura.GetNextPacketSize()? > 0 {
                    let mut datos = std::ptr::null_mut();
                    let mut cuadros = 0u32;
                    let mut banderas = 0u32;
                    captura.GetBuffer(&mut datos, &mut cuadros, &mut banderas, None, None)?;
                    mono.clear();
                    let silencio = banderas & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                    for i in 0..cuadros as usize {
                        let mut suma = 0f32;
                        if !silencio {
                            for c in 0..f.canales {
                                let k = i * f.canales + c;
                                suma += if f.flotante {
                                    *(datos as *const f32).add(k)
                                } else if f.bits == 16 {
                                    f32::from(*(datos as *const i16).add(k)) / 32_768.0
                                } else {
                                    *(datos as *const i32).add(k) as f32 / 2_147_483_648.0
                                };
                            }
                        }
                        mono.push(suma / f.canales.max(1) as f32);
                    }
                    captura.ReleaseBuffer(cuadros)?;
                    conversor.convertir(&mono, pendiente);
                    while pendiente.len() >= TRAMO {
                        al_tramo(&pendiente[..TRAMO]);
                        pendiente.drain(..TRAMO);
                    }
                }
            }
            Ok::<(), windows::core::Error>(())
        })();
        let _ = cliente.Stop();
        resultado.map_err(|e| traducir(&e))
    }
}
