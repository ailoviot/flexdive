//! Micrófono con cancelación de eco y de ruido: el procesador de captura de voz de Windows (el de las
//! llamadas, `CWMAudioAEC`). Resta del micrófono lo que suena por los parlantes del PC (la voz de flexDive,
//! la música de YouTube) y baja el ruido constante (ventilador, aire). Por eso:
//! - puedes hablarle encima mientras habla (te oye a ti, no a sí mismo);
//! - lo que suena en el PC no se cuela como frases.
//! Entrega 16 kHz mono, igual que el micrófono normal. Si no arranca, la app usa el micrófono normal.

use std::cell::UnsafeCell;
use std::mem::ManuallyDrop;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{E_INVALIDARG, PROPERTYKEY, VARIANT_BOOL, VARIANT_TRUE};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, IAudioClient, IAudioRenderClient, IMMDeviceEnumerator,
    MMDeviceEnumerator, WAVEFORMATEX, eConsole, eRender,
};
use windows::Win32::Media::DxMediaObjects::{
    DMO_MEDIA_TYPE, DMO_OUTPUT_DATA_BUFFER, DMO_OUTPUT_DATA_BUFFERF_INCOMPLETE, IMediaBuffer, IMediaBuffer_Impl,
    IMediaObject, MoFreeMediaType, MoInitMediaType,
};
use windows::Win32::Media::MediaFoundation::CWMAudioAEC;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CLSCTX_ALL, CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::Variant::{VT_BOOL, VT_I4};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::core::{BOOL, ComObject, GUID, Interface, implement};

use crate::microfono::FalloEco;
use crate::oido::FalloOido;
use crate::vad::{HZ, TRAMO};

// Propiedades del procesador (wmcodecdsp.h): todas comparten este GUID; el número es PID_FIRST_USABLE (2) + n.
const PROPIEDADES: GUID = GUID::from_u128(0x6f52c567_0360_4bd2_9617_ccbf1421c939);
const MODO_SISTEMA: u32 = 0;
const MODO_FUENTE: u32 = 1;
/// MFPKEY_WMAAECMA_DEVICE_INDEXES: (salida << 16) | micrófono, posiciones entre los conectados.
const DISPOSITIVOS: u32 = 2;
const MODO_FUNCIONES: u32 = 3;
const RUIDO: u32 = 6;
const GANANCIA_AUTOMATICA: u32 = 7;
const SUPRESION_DE_ECO: u32 = 8;
/// AEC_SYSTEM_MODE::SINGLE_CHANNEL_AEC: un micrófono, con cancelación de eco.
const UN_CANAL_CON_ECO: i32 = 0;

const AUDIO: GUID = GUID::from_u128(0x73647561_0000_0010_8000_00aa00389b71);
const FLOTANTE: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);
const PCM: GUID = GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);
const FORMATO_WAVE: GUID = GUID::from_u128(0x05589f81_c356_11ce_bf01_00aa0055595a);

/// Sin una sola muestra durante este tiempo, el micrófono se quedó colgado y se vuelve a abrir.
const SIN_SONIDO: Duration = Duration::from_secs(5);

enum Valor {
    Entero(i32),
    SiNo(bool),
}

unsafe fn poner(p: &IPropertyStore, n: u32, valor: Valor) -> windows::core::Result<()> {
    unsafe {
        let mut v = PROPVARIANT::default();
        let interno = &mut *v.Anonymous.Anonymous;
        match valor {
            Valor::Entero(x) => {
                interno.vt = VT_I4;
                interno.Anonymous.lVal = x;
            }
            Valor::SiNo(b) => {
                interno.vt = VT_BOOL;
                interno.Anonymous.boolVal = if b { VARIANT_TRUE } else { VARIANT_BOOL(0) };
            }
        }
        p.SetValue(&PROPERTYKEY { fmtid: PROPIEDADES, pid: 2 + n }, &v)
    }
}

/// El búfer donde el procesador deja el audio limpio.
#[implement(IMediaBuffer)]
struct Bufer {
    datos: UnsafeCell<Vec<u8>>,
    largo: AtomicU32,
}

// SAFETY: solo lo usa el hilo que graba; el procesador escribe en él durante ProcessOutput, en ese mismo hilo.
unsafe impl Send for Bufer {}
unsafe impl Sync for Bufer {}

impl IMediaBuffer_Impl for Bufer_Impl {
    fn SetLength(&self, cblength: u32) -> windows::core::Result<()> {
        let max = unsafe { (*self.datos.get()).len() };
        if cblength as usize > max {
            return Err(E_INVALIDARG.into());
        }
        self.largo.store(cblength, Ordering::SeqCst);
        Ok(())
    }

    fn GetMaxLength(&self) -> windows::core::Result<u32> {
        Ok(unsafe { (*self.datos.get()).len() } as u32)
    }

    fn GetBufferAndLength(&self, ppbuffer: *mut *mut u8, pcblength: *mut u32) -> windows::core::Result<()> {
        unsafe {
            if !ppbuffer.is_null() {
                *ppbuffer = (*self.datos.get()).as_mut_ptr();
            }
            if !pcblength.is_null() {
                *pcblength = self.largo.load(Ordering::SeqCst);
            }
        }
        Ok(())
    }
}

/// Formato de salida: 16 kHz mono, en flotante (o en 16 bits si no lo acepta).
unsafe fn formato_de_salida(dmo: &IMediaObject) -> Result<bool, String> {
    unsafe {
        for flotante in [true, false] {
            let mut mt = DMO_MEDIA_TYPE::default();
            MoInitMediaType(&mut mt, std::mem::size_of::<WAVEFORMATEX>() as u32).map_err(|e| e.message())?;
            let bytes: u16 = if flotante { 4 } else { 2 };
            mt.majortype = AUDIO;
            mt.subtype = if flotante { FLOTANTE } else { PCM };
            mt.bFixedSizeSamples = BOOL(1);
            mt.bTemporalCompression = BOOL(0);
            mt.lSampleSize = u32::from(bytes);
            mt.formattype = FORMATO_WAVE;
            *(mt.pbFormat as *mut WAVEFORMATEX) = WAVEFORMATEX {
                wFormatTag: if flotante { 3 } else { 1 },
                nChannels: 1,
                nSamplesPerSec: HZ as u32,
                nAvgBytesPerSec: HZ as u32 * u32::from(bytes),
                nBlockAlign: bytes,
                wBitsPerSample: bytes * 8,
                cbSize: 0,
            };
            let r = dmo.SetOutputType(0, Some(&mt), 0);
            let _ = MoFreeMediaType(&mut mt);
            if r.is_ok() {
                return Ok(flotante);
            }
        }
        Err("no acepta 16 kHz mono".into())
    }
}

/// Para cancelar el eco, el procesador escucha lo que sale por los parlantes; si no sale nada, algunas
/// versiones de Windows no arrancan. Este hilo reproduce silencio mientras se escucha.
fn mantener_parlantes(activo: Arc<AtomicBool>, salida: String) {
    thread::spawn(move || unsafe {
        super::preparar_hilo();
        let d = match super::salidas::buscar(&salida) {
            Some((_, d)) => d,
            None => {
                let Ok(en) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else { return };
                let Ok(d) = en.GetDefaultAudioEndpoint(eRender, eConsole) else { return };
                d
            }
        };
        let Ok(c) = d.Activate::<IAudioClient>(CLSCTX_ALL, None) else { return };
        let Ok(mezcla) = c.GetMixFormat() else { return };
        let r = c.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 1_000_000, 0, mezcla, None);
        CoTaskMemFree(Some(mezcla as *const _));
        if r.is_err() {
            return;
        }
        let Ok(salida) = c.GetService::<IAudioRenderClient>() else { return };
        let Ok(total) = c.GetBufferSize() else { return };
        let _ = c.Start();
        while activo.load(Ordering::SeqCst) {
            if let Ok(ocupado) = c.GetCurrentPadding() {
                let libre = total.saturating_sub(ocupado);
                if libre > 0 && salida.GetBuffer(libre).is_ok() {
                    let _ = salida.ReleaseBuffer(libre, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32);
                }
            }
            thread::sleep(Duration::from_millis(30));
        }
        let _ = c.Stop();
    });
}

/// Graba con cancelación de eco hasta que `activo` sea falso. `con_eco` queda en verdadero mientras funciona.
/// `salida`: por dónde habla flexDive (vacía = la de Windows). El eco se resta de esa salida: si se escuchara
/// otra (la tele por HDMI) mientras la voz sale por los altavoces, se oiría a sí mismo y se interrumpiría.
pub fn grabar(
    activo: &Arc<AtomicBool>,
    con_eco: &AtomicBool,
    salida: &str,
    pendiente: &mut Vec<f32>,
    al_tramo: &mut impl FnMut(&[f32]),
) -> Result<(), FalloEco> {
    let parlantes = Arc::new(AtomicBool::new(true));
    mantener_parlantes(parlantes.clone(), salida.to_string());
    let r = unsafe { sesion(activo, con_eco, salida, pendiente, al_tramo) };
    con_eco.store(false, Ordering::SeqCst);
    parlantes.store(false, Ordering::SeqCst);
    r
}

unsafe fn sesion(
    activo: &Arc<AtomicBool>,
    con_eco: &AtomicBool,
    salida: &str,
    pendiente: &mut Vec<f32>,
    al_tramo: &mut impl FnMut(&[f32]),
) -> Result<(), FalloEco> {
    unsafe {
        let no_arranca = |paso: &str, e: windows::core::Error| FalloEco::NoArranca(format!("{paso}: {}", e.message()));
        let dmo: IMediaObject =
            CoCreateInstance(&CWMAudioAEC, None, CLSCTX_INPROC_SERVER).map_err(|e| no_arranca("crear", e))?;
        let props: IPropertyStore = dmo.cast().map_err(|e| no_arranca("propiedades", e))?;
        poner(&props, MODO_FUENTE, Valor::SiNo(true)).map_err(|e| no_arranca("modo fuente", e))?;
        poner(&props, MODO_SISTEMA, Valor::Entero(UN_CANAL_CON_ECO)).map_err(|e| no_arranca("modo", e))?;
        // Una salida elegida: el eco se resta de esa (con el micrófono de Windows). Sin elegir, las de Windows.
        if let (Some((parlante, _)), Some(micro)) = (super::salidas::buscar(salida), super::salidas::indice_microfono()) {
            let valor = ((parlante as i32) << 16) | (micro as i32 & 0xffff);
            poner(&props, DISPOSITIVOS, Valor::Entero(valor)).map_err(|e| no_arranca("dispositivos", e))?;
        }
        // Funciones a medida: con supresión de ruido y de eco, sin ganancia automática (sube y baja tu voz).
        if poner(&props, MODO_FUNCIONES, Valor::SiNo(true)).is_ok() {
            let _ = poner(&props, RUIDO, Valor::Entero(1));
            let _ = poner(&props, GANANCIA_AUTOMATICA, Valor::SiNo(false));
            let _ = poner(&props, SUPRESION_DE_ECO, Valor::Entero(2));
        }
        let flotante = formato_de_salida(&dmo).map_err(FalloEco::NoArranca)?;
        dmo.AllocateStreamingResources().map_err(|e| no_arranca("preparar", e))?;

        let bufer = ComObject::new(Bufer { datos: UnsafeCell::new(vec![0u8; HZ * 4]), largo: AtomicU32::new(0) });
        let interfaz: IMediaBuffer = bufer.to_interface();
        let mut primero = true;
        let mut ultimo_sonido = Instant::now();
        let resultado = (|| {
            while activo.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(10));
                loop {
                    bufer.largo.store(0, Ordering::SeqCst);
                    let mut salida = [DMO_OUTPUT_DATA_BUFFER {
                        pBuffer: ManuallyDrop::new(Some(interfaz.clone())),
                        dwStatus: 0,
                        rtTimestamp: 0,
                        rtTimelength: 0,
                    }];
                    let mut estado = 0u32;
                    let r = dmo.ProcessOutput(0, &mut salida, &mut estado);
                    let incompleto = salida[0].dwStatus & DMO_OUTPUT_DATA_BUFFERF_INCOMPLETE.0 as u32 != 0;
                    ManuallyDrop::drop(&mut salida[0].pBuffer);
                    if let Err(e) = r {
                        // La primera vez: no arrancó (se usa el micrófono normal). Después: se cortó.
                        return Err(if primero { no_arranca("leer", e) } else { FalloEco::Marcha(traducir(&e)) });
                    }
                    let n = bufer.largo.load(Ordering::SeqCst) as usize;
                    if n > 0 {
                        ultimo_sonido = Instant::now();
                        if primero {
                            primero = false;
                            con_eco.store(true, Ordering::SeqCst);
                        }
                        let todo: &Vec<u8> = &*bufer.datos.get();
                        let datos = &todo[..n.min(todo.len())];
                        if flotante {
                            pendiente.extend(datos.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])));
                        } else {
                            pendiente.extend(datos.chunks_exact(2).map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0));
                        }
                        while pendiente.len() >= TRAMO {
                            al_tramo(&pendiente[..TRAMO]);
                            pendiente.drain(..TRAMO);
                        }
                    }
                    if !incompleto {
                        break;
                    }
                }
                // Aun en silencio llegan muestras: si no, el micrófono se quedó colgado (suspender el equipo, cambiar de
                // micrófono) sin dar ningún error, y seguiría sordo para siempre.
                if ultimo_sonido.elapsed() > SIN_SONIDO {
                    return Err(FalloEco::Marcha(FalloOido::Otro("dejó de llegar sonido del micrófono".into())));
                }
            }
            Ok(())
        })();
        let _ = dmo.FreeStreamingResources();
        resultado
    }
}

fn traducir(e: &windows::core::Error) -> FalloOido {
    const ACCESO_DENEGADO: i32 = 0x8007_0005_u32 as i32;
    if e.code().0 == ACCESO_DENEGADO {
        FalloOido::Microfono
    } else {
        FalloOido::Otro(format!("micrófono con cancelación de eco: {}", e.message()))
    }
}
