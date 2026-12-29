use anyhow::{Result, bail};
use windows::Win32::Media::Audio::{
    CALLBACK_NULL, HWAVEOUT, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR, WHDR_DONE, waveOutClose, waveOutOpen,
    waveOutPause, waveOutPrepareHeader, waveOutReset, waveOutRestart, waveOutUnprepareHeader, waveOutWrite,
};
use windows::core::PSTR;

/// El altavoz: trozos de PCM que Windows suena en orden.
pub struct Altavoz {
    wo: HWAVEOUT,
    trozos: Vec<Box<(WAVEHDR, Vec<i16>)>>,
    en_pausa: bool,
}

impl Altavoz {
    /// Por la salida elegida (si está conectada) o por la de Windows.
    pub fn abrir(salida: &str, hz: u32) -> Result<Altavoz> {
        let f = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 1,
            nSamplesPerSec: hz,
            nAvgBytesPerSec: hz * 2,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let mut wo = HWAVEOUT::default();
        let elegida = super::salidas::numero_waveout(salida)
            .map(|n| unsafe { waveOutOpen(Some(&mut wo), n, &f, None, None, CALLBACK_NULL) });
        let r = match elegida {
            Some(0) => 0,
            _ => unsafe { waveOutOpen(Some(&mut wo), WAVE_MAPPER, &f, None, None, CALLBACK_NULL) },
        };
        if r != 0 {
            bail!("no pude abrir el altavoz ({r})");
        }
        Ok(Altavoz { wo, trozos: Vec::new(), en_pausa: false })
    }

    /// En pausa mientras alguien habla (se retoma desde donde iba).
    pub fn pausar(&mut self, si: bool) {
        if self.en_pausa == si {
            return;
        }
        self.en_pausa = si;
        unsafe {
            if si {
                waveOutPause(self.wo);
            } else {
                waveOutRestart(self.wo);
            }
        }
    }

    pub fn tocar(&mut self, muestras: Vec<i16>) {
        let mut t = Box::new((WAVEHDR::default(), muestras));
        t.0.lpData = PSTR(t.1.as_mut_ptr().cast());
        t.0.dwBufferLength = (t.1.len() * 2) as u32;
        let tam = std::mem::size_of::<WAVEHDR>() as u32;
        unsafe {
            waveOutPrepareHeader(self.wo, &mut t.0, tam);
            waveOutWrite(self.wo, &mut t.0, tam);
        }
        self.trozos.push(t);
    }

    pub fn sonando(&self) -> bool {
        self.trozos.iter().any(|t| unsafe { std::ptr::addr_of!(t.0.dwFlags).read_unaligned() } & WHDR_DONE == 0)
    }
}

impl Drop for Altavoz {
    fn drop(&mut self) {
        let tam = std::mem::size_of::<WAVEHDR>() as u32;
        unsafe {
            waveOutReset(self.wo);
            for t in self.trozos.iter_mut() {
                waveOutUnprepareHeader(self.wo, &mut t.0, tam);
            }
            waveOutClose(self.wo);
        }
    }
}
