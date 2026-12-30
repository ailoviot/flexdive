//! flexDive: one utterance the host has already cut out, without this library's VAD.

use alloc::string::String;
use alloc::vec::Vec;

use crate::model::Model;
use crate::text::{show_quotes, units, words};

/// Silence the full-context pass likes around the speech (0.2 s before, 0.4 s after), and its frame.
const BEFORE: usize = 3_200;
const AFTER: usize = 6_400;
const FRAME: usize = 640;

/// A recognizer of finished utterances in one language; no VAD, no session.
pub struct Recognizer {
    asr: Model,
    lang: usize,
    beam: usize,
    #[cfg(feature = "std")]
    exec: Option<alloc::sync::Arc<crate::par::Exec>>,
}

impl Recognizer {
    /// `path`: a .tzf (uncompressed). `lang`: one of its languages, as for [`crate::Session::new`].
    #[cfg(feature = "std")]
    pub fn load_file(path: impl AsRef<std::path::Path>, lang: &str, threads: usize) -> Result<Recognizer, String> {
        let asr = Model::from_file(path.as_ref())?;
        let codes: Vec<&str> = asr.langs.iter().map(|l| l.code.as_str()).collect();
        let lang = crate::one_lang(&codes, lang)?;
        let exec = (threads > 1).then(|| alloc::sync::Arc::new(crate::par::Exec::Pool(crate::par::Pool::new(threads))));
        Ok(Recognizer { asr, lang, beam: crate::DEFAULT_BEAM, exec })
    }

    /// The text of `audio` (16 kHz mono) and the mean probability of its tokens; empty and 0 if nothing was recognized.
    #[cfg(feature = "std")]
    pub fn recognize(&self, audio: &[f32]) -> (String, f32) {
        let mut x = alloc::vec![0.0; (BEFORE + audio.len() + AFTER).next_multiple_of(FRAME)];
        x[BEFORE..BEFORE + audio.len()].copy_from_slice(audio);
        let tokens = crate::par::enter(self.exec.as_ref(), || self.asr.full(&x, self.lang, self.beam, false, None));
        crate::pool::clear();
        let info = &self.asr.langs[self.lang];
        let mut text = String::new();
        for w in units(words(&self.asr.pieces, &tokens, 0.0), info.units) {
            if !text.is_empty() && !w.join {
                text.push(' ');
            }
            text.push_str(&show_quotes(w.w, info));
        }
        let p = if tokens.is_empty() { 0.0 } else { tokens.iter().map(|t| t.logp.exp()).sum::<f32>() / tokens.len() as f32 };
        (text, p)
    }
}
