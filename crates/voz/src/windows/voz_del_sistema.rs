//! Las voces instaladas en Windows.

use anyhow::Result;
use nucleo::Idioma;
use windows::Media::Core::MediaSource;
use windows::Media::Playback::{MediaPlaybackState, MediaPlayer};
use windows::Media::SpeechSynthesis::{SpeechSynthesizer, VoiceInformation};
use windows::core::HSTRING;

use crate::elegir::{self, VozDisponible};

pub enum Estado {
    Preparando,
    Sonando,
    /// Aún no empezó, está en pausa o terminó.
    Quieta,
}

fn describir(v: &VoiceInformation) -> VozDisponible {
    VozDisponible {
        nombre: v.DisplayName().map(|h| h.to_string_lossy()).unwrap_or_default(),
        idioma: v.Language().map(|h| h.to_string_lossy()).unwrap_or_default(),
    }
}

pub fn voces() -> Result<Vec<VozDisponible>> {
    super::preparar_hilo();
    Ok(SpeechSynthesizer::AllVoices()?.into_iter().map(|v| describir(&v)).collect())
}

pub struct VozDelSistema {
    sintetizador: SpeechSynthesizer,
    reproductor: MediaPlayer,
}

impl VozDelSistema {
    pub fn nueva() -> Result<Self> {
        let (sintetizador, reproductor) = (SpeechSynthesizer::new()?, MediaPlayer::new()?);
        // La voz no es «música»: fuera de los controles multimedia de Windows (si no, «pausa» o «continúa»
        // podrían caer sobre flexDive en vez de sobre lo que estás escuchando).
        if let Ok(mandos) = reproductor.CommandManager() {
            let _ = mandos.SetIsEnabled(false);
        }
        Ok(VozDelSistema { sintetizador, reproductor })
    }

    pub fn decir(&mut self, texto: &str, idioma: Idioma, preferida: &str) -> Result<()> {
        let todas: Vec<_> = SpeechSynthesizer::AllVoices()?.into_iter().collect();
        let descritas: Vec<VozDisponible> = todas.iter().map(describir).collect();
        // Sin una voz de Windows en ese idioma, mejor callar (el texto se ve) que leerlo con otra voz.
        let Some(i) = elegir::voz(&descritas, idioma, preferida) else {
            anyhow::bail!("Windows no tiene una voz en «{}»", idioma.codigo())
        };
        self.sintetizador.SetVoice(&todas[i])?;
        let flujo = self.sintetizador.SynthesizeTextToStreamAsync(&HSTRING::from(texto))?.join()?;
        let fuente = MediaSource::CreateFromStream(&flujo, &flujo.ContentType()?)?;
        self.reproductor.SetSource(&fuente)?;
        self.reproductor.Play()?;
        Ok(())
    }

    pub fn pausar(&self, si: bool) {
        let _ = if si { self.reproductor.Pause() } else { self.reproductor.Play() };
    }

    pub fn estado(&self) -> Estado {
        match self.reproductor.PlaybackSession().and_then(|s| s.PlaybackState()) {
            Ok(MediaPlaybackState::Playing) => Estado::Sonando,
            Ok(MediaPlaybackState::Opening | MediaPlaybackState::Buffering) => Estado::Preparando,
            _ => Estado::Quieta,
        }
    }
}
