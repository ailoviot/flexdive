use std::thread;
use std::time::Duration;

use anyhow::{Result, bail};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard,
    IsClipboardFormatAvailable, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::core::{PCWSTR, w};

/// CF_UNICODETEXT.
const TEXTO_UNICODE: u32 = 13;
/// CF_DIBV5: imagen con transparencia.
const IMAGEN: u32 = 17;
/// Formatos que no son memoria copiable (mapas de bits de GDI, metarchivos, los que pinta su dueño). Windows rehace el
/// mapa de bits a partir de la imagen, así que no se pierde nada.
const SIN_MEMORIA: &[u32] = &[2, 3, 9, 14, 0x80, 0x82, 0x83, 0x8E];

/// Abierto mientras vive; se cierra solo.
struct Abierto;

impl Abierto {
    /// Sin esperar: para los botones, que no pueden trabar la interfaz.
    fn ya() -> Option<Self> {
        // SAFETY: se cierra en `drop`.
        unsafe { OpenClipboard(None) }.is_ok().then_some(Abierto)
    }

    fn nuevo() -> Result<Self> {
        // Otro programa puede tenerlo un instante.
        for _ in 0..40 {
            if let Some(a) = Self::ya() {
                return Ok(a);
            }
            thread::sleep(Duration::from_millis(15));
        }
        bail!("otro programa tiene ocupado el portapapeles")
    }
}

impl Drop for Abierto {
    fn drop(&mut self) {
        // SAFETY: lo abrió `nuevo` en este mismo hilo.
        let _ = unsafe { CloseClipboard() };
    }
}

pub fn cambios() -> u32 {
    // SAFETY: solo lee un contador.
    unsafe { GetClipboardSequenceNumber() }
}

pub fn texto() -> Option<String> {
    // SAFETY: solo pregunta.
    unsafe { IsClipboardFormatAvailable(TEXTO_UNICODE) }.ok()?;
    let _abierto = Abierto::ya()?;
    copiar(TEXTO_UNICODE).map(|d| hasta_el_cero(&d))
}

pub fn poner(texto: &str) -> bool {
    let datos: Vec<u8> = texto.encode_utf16().chain(std::iter::once(0)).flat_map(u16::to_le_bytes).collect();
    Abierto::ya().is_some_and(|a| escribir(&a, &[(TEXTO_UNICODE, datos)]).is_ok_and(|puestos| puestos == 1))
}

/// Los textos del portapapeles terminan en un cero.
fn hasta_el_cero(datos: &[u8]) -> String {
    let letras: Vec<u16> = datos.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).take_while(|c| *c != 0).collect();
    String::from_utf16_lossy(&letras)
}

/// Lo que la persona tenía copiado. Al soltarlo, vuelve a su sitio (salvo que haya copiado otra cosa entre tanto).
pub struct Prestado {
    suyo: Vec<(u32, Vec<u8>)>,
    /// El número del portapapeles tras lo último que pusimos.
    nuestro: u32,
}

impl Prestado {
    pub fn tomar() -> Result<Self> {
        let _abierto = Abierto::nuevo()?;
        let mut suyo = Vec::new();
        let mut formato = 0;
        loop {
            // SAFETY: el portapapeles está abierto.
            formato = unsafe { EnumClipboardFormats(formato) };
            if formato == 0 {
                break;
            }
            if !SIN_MEMORIA.contains(&formato) {
                suyo.extend(copiar(formato).map(|datos| (formato, datos)));
            }
        }
        Ok(Prestado { suyo, nuestro: cambios() })
    }

    /// Pone una imagen RGBA (filas de arriba abajo), fuera del historial de Windows (Win + V) y de la nube.
    pub fn poner_imagen(&mut self, ancho: usize, alto: usize, px: &[[u8; 4]], png: Vec<u8>) -> Result<()> {
        let no: Vec<u8> = 0u32.to_le_bytes().to_vec();
        // SAFETY: nombres fijos terminados en cero.
        let marca = |n: PCWSTR| unsafe { RegisterClipboardFormatW(n) };
        let datos = [
            // Paint pega por la primera, pero la transparencia solo la respeta si también está en PNG.
            (IMAGEN, dibv5(ancho, alto, px)),
            (marca(w!("PNG")), png),
            (marca(w!("ExcludeClipboardContentFromMonitorProcessing")), no.clone()),
            (marca(w!("CanIncludeInClipboardHistory")), no.clone()),
            (marca(w!("CanUploadToCloudClipboard")), no),
        ];
        self.nuestro = reemplazar(&datos)?;
        Ok(())
    }
}

impl Drop for Prestado {
    fn drop(&mut self) {
        if cambios() == self.nuestro {
            let _ = reemplazar(&self.suyo);
        }
    }
}

/// Los datos de un formato. El portapapeles debe estar abierto.
fn copiar(formato: u32) -> Option<Vec<u8>> {
    // SAFETY: abierto por quien llama; el bloque es de Windows y solo se lee lo que mide, entre `GlobalLock` y `GlobalUnlock`.
    unsafe {
        let h = HGLOBAL(GetClipboardData(formato).ok()?.0);
        let largo = GlobalSize(h);
        let p = GlobalLock(h) as *const u8;
        if p.is_null() {
            return None;
        }
        let datos = std::slice::from_raw_parts(p, largo).to_vec();
        let _ = GlobalUnlock(h);
        Some(datos)
    }
}

/// Cambia el contenido y devuelve su número.
fn reemplazar(datos: &[(u32, Vec<u8>)]) -> Result<u32> {
    escribir(&Abierto::nuevo()?, datos)?;
    // Con el portapapeles ya cerrado: Windows suma ahí los formatos que deduce.
    Ok(cambios())
}

/// Deja solo estos datos y dice cuántos aceptó Windows.
fn escribir(_abierto: &Abierto, datos: &[(u32, Vec<u8>)]) -> Result<usize> {
    let mut puestos = 0;
    // SAFETY: está abierto; cada bloque pasa a ser de Windows si lo acepta, y si no se libera aquí.
    unsafe {
        EmptyClipboard()?;
        for (formato, d) in datos.iter().filter(|(_, d)| !d.is_empty()) {
            let h = GlobalAlloc(GMEM_MOVEABLE, d.len())?;
            let p = GlobalLock(h) as *mut u8;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(d.as_ptr(), p, d.len());
                let _ = GlobalUnlock(h);
            }
            if p.is_null() || SetClipboardData(*formato, Some(HANDLE(h.0))).is_err() {
                let _ = GlobalFree(Some(h));
            } else {
                puestos += 1;
            }
        }
    }
    Ok(puestos)
}

/// La imagen como mapa de bits con transparencia: cabecera BITMAPV5 y filas de abajo arriba.
fn dibv5(ancho: usize, alto: usize, px: &[[u8; 4]]) -> Vec<u8> {
    let mut d = Vec::with_capacity(124 + px.len() * 4);
    let mut u = |v: u32| d.extend_from_slice(&v.to_le_bytes());
    u(124);
    u(ancho as u32);
    u(alto as u32);
    u(1 | 32 << 16); // un plano, 32 bits
    u(3); // BI_BITFIELDS
    u((px.len() * 4) as u32);
    (0..4).for_each(|_| u(0));
    [0x00FF_0000, 0xFF00, 0xFF, 0xFF00_0000, 0x7352_4742].into_iter().for_each(&mut u); // máscaras y sRGB
    (0..12).for_each(|_| u(0));
    u(4); // fotografías
    (0..3).for_each(|_| u(0));
    for fila in px.chunks(ancho.max(1)).rev() {
        d.extend(fila.iter().flat_map(|[r, g, b, a]| [*b, *g, *r, *a]));
    }
    d
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn imagen_con_su_cabecera_y_al_reves() {
        let d = dibv5(1, 2, &[[1, 2, 3, 4], [5, 6, 7, 8]]);
        assert_eq!(d.len(), 124 + 8);
        assert_eq!((&d[..4], &d[14..16], &d[124..]), (&124u32.to_le_bytes()[..], &[32u8, 0][..], &[7u8, 6, 5, 8, 3, 2, 1, 4][..]));
        assert_eq!(&d[56..60], b"BGRs", "sRGB en su sitio");
    }

    #[test]
    fn el_texto_termina_en_su_cero() {
        let d: Vec<u8> = "ñ🎵\0basura".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(hasta_el_cero(&d), "ñ🎵");
    }
}
