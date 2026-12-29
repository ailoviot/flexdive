//! El transporte sobre WinHTTP (el de Windows: respeta el proxy del sistema y no hace falta ninguna biblioteca).

use anyhow::{Result, bail};
use windows::Win32::Networking::WinHttp::*;
use windows::core::{HSTRING, PCWSTR};

use crate::red::{Cortado, Corte, Direccion, Opciones, Pedido, Tiempos};

pub fn cerrar(h: usize) {
    // SAFETY: `Corte` lo entrega una sola vez.
    unsafe {
        let _ = WinHttpCloseHandle(h as *mut core::ffi::c_void);
    }
}

/// El pedido terminó bien. En WinHTTP también hay que cerrarlo; la conexión se la guarda la sesión.
pub fn soltar(h: usize) {
    cerrar(h);
}

/// Cierra el manejador de WinHTTP al soltarlo.
struct Manejador(*mut core::ffi::c_void);

// Los manejadores de sesión y de conexión de WinHTTP se pueden usar desde varios hilos.
unsafe impl Send for Manejador {}
unsafe impl Sync for Manejador {}

impl Drop for Manejador {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

pub struct Conexion {
    segura: bool,
    servidor: String,
    opciones: Opciones,
    // Antes que la sesión: se cierran en este orden.
    conexion: Manejador,
    _sesion: Manejador,
}

impl Conexion {
    pub fn abrir(direccion: &Direccion, opciones: Opciones) -> Result<Self> {
        // SAFETY: los textos viven durante cada llamada y los manejadores se cierran al soltarlos.
        unsafe {
            let sesion = Manejador(WinHttpOpen(
                &HSTRING::from(opciones.agente),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            ));
            if sesion.0.is_null() {
                bail!("WinHTTP no abrió");
            }
            let Tiempos { resolver, conectar, enviar, recibir } = opciones.tiempos;
            WinHttpSetTimeouts(sesion.0, resolver, conectar, enviar, recibir)?;
            let conexion = Manejador(WinHttpConnect(sesion.0, &HSTRING::from(direccion.servidor.as_str()), direccion.puerto, 0));
            if conexion.0.is_null() {
                bail!("no pude preparar la conexión con {}", direccion.servidor);
            }
            Ok(Conexion { segura: direccion.segura, servidor: direccion.servidor.clone(), opciones, conexion, _sesion: sesion })
        }
    }

    /// Envía el pedido y espera el encabezado de la respuesta. El corte queda como dueño del pedido.
    pub fn enviar(&self, pedido: &Pedido, corte: &Corte) -> Result<(Respuesta, u32)> {
        let mut ultimo = None;
        for _ in 0..if self.opciones.muchos { 2 } else { 1 } {
            let h = unsafe {
                WinHttpOpenRequest(
                    self.conexion.0,
                    &HSTRING::from(pedido.metodo),
                    &HSTRING::from(pedido.ruta),
                    PCWSTR::null(),
                    PCWSTR::null(),
                    std::ptr::null(),
                    if self.segura { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) },
                )
            };
            if h.is_null() {
                bail!("no pude preparar el pedido a {}", self.servidor);
            }
            if !corte.tomar(h as usize) {
                unsafe {
                    let _ = WinHttpCloseHandle(h);
                }
                return Err(Cortado.into());
            }
            let respuesta = Respuesta { h: h as usize, tiempos: self.opciones.tiempos };
            if let Some(ms) = pedido.recibir_ms {
                respuesta.esperar_menos(ms);
            }
            let cuerpo = pedido.cuerpo;
            let cab: Vec<u16> = pedido.cabeceras.encode_utf16().collect();
            let enviado = unsafe {
                WinHttpSendRequest(
                    h,
                    (!cab.is_empty()).then_some(cab.as_slice()),
                    (!cuerpo.is_empty()).then_some(cuerpo.as_ptr().cast()),
                    cuerpo.len() as u32,
                    cuerpo.len() as u32,
                    0,
                )
                .and_then(|_| WinHttpReceiveResponse(h, std::ptr::null_mut()))
            };
            match enviado {
                Ok(()) => {
                    let mut codigo = 0u32;
                    let mut tam = 4u32;
                    let leido = unsafe {
                        WinHttpQueryHeaders(
                            h,
                            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                            PCWSTR::null(),
                            Some((&mut codigo as *mut u32).cast()),
                            &mut tam,
                            std::ptr::null_mut(),
                        )
                    };
                    if let Err(e) = leido {
                        corte.terminar();
                        bail!("respuesta sin código: {e}");
                    }
                    return Ok((respuesta, codigo));
                }
                Err(e) => {
                    corte.terminar();
                    if corte.cortado() {
                        return Err(Cortado.into());
                    }
                    ultimo = Some(e);
                }
            }
        }
        let e = ultimo.map(|e| e.message()).unwrap_or_default();
        bail!("no pude hablar con {}: {}", self.servidor, e.trim())
    }
}

/// La respuesta en curso. La cierra el corte.
pub struct Respuesta {
    h: usize,
    tiempos: Tiempos,
}

impl Respuesta {
    pub fn esperar_menos(&self, recibir_ms: i32) {
        let Tiempos { resolver, conectar, enviar, .. } = self.tiempos;
        // SAFETY: si el corte ya lo cerró, WinHTTP lo rechaza.
        unsafe {
            let _ = WinHttpSetTimeouts(self.h as *mut core::ffi::c_void, resolver, conectar, enviar, recibir_ms);
        }
    }

    /// Lee el cuerpo trozo a trozo hasta el final, hasta que `f` devuelva `false` o hasta que corten.
    pub fn leer(&self, corte: &Corte, f: &mut dyn FnMut(&[u8]) -> bool) -> Result<()> {
        let mut trozo = vec![0u8; 16 * 1024];
        loop {
            if corte.cortado() {
                return Err(Cortado.into());
            }
            let mut hay = 0u32;
            if let Err(e) = unsafe { WinHttpQueryDataAvailable(self.h as *mut core::ffi::c_void, &mut hay) } {
                if corte.cortado() {
                    return Err(Cortado.into());
                }
                bail!("se cortó la respuesta: {}", e.message().trim());
            }
            if hay == 0 {
                return Ok(());
            }
            let quiero = (hay as usize).min(trozo.len()) as u32;
            let mut leidos = 0u32;
            if let Err(e) = unsafe { WinHttpReadData(self.h as *mut core::ffi::c_void, trozo.as_mut_ptr().cast(), quiero, &mut leidos) } {
                if corte.cortado() {
                    return Err(Cortado.into());
                }
                bail!("se cortó la respuesta: {}", e.message().trim());
            }
            if leidos == 0 {
                return Ok(());
            }
            if !f(&trozo[..leidos as usize]) {
                return Ok(());
            }
        }
    }
}
