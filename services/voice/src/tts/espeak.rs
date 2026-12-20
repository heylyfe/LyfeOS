use super::{TtsCapabilities, TtsProvider};
use crate::audio::{AudioData, CancellationToken};
use crate::contract::{Language, TtsRequest};
use crate::error::{VoiceError, VoiceResult};
use crate::process::TempDirectory;
use espeak_ng::EspeakNg;

pub struct EspeakNgProvider {
    data: TempDirectory,
}

impl EspeakNgProvider {
    pub fn new() -> VoiceResult<Self> {
        let data = TempDirectory::new()?;
        espeak_ng::install_bundled_languages(data.path(), &["en", "fr"])
            .map_err(|error| VoiceError::Tts(format!("cannot install bundled data: {error}")))?;
        for language in ["en", "fr"] {
            EspeakNg::with_data_dir(language, data.path())
                .map_err(|error| VoiceError::Tts(format!("cannot load {language}: {error}")))?;
        }
        Ok(Self { data })
    }
}

impl TtsProvider for EspeakNgProvider {
    fn name(&self) -> &str {
        "espeak-ng/0.3.0-pure-rust"
    }

    fn capabilities(&self) -> TtsCapabilities {
        TtsCapabilities {
            offline: true,
            streaming: false,
        }
    }

    fn supported_languages(&self) -> Vec<Language> {
        vec![Language::English, Language::French]
    }

    fn synthesize(
        &self,
        request: &TtsRequest,
        cancel: &CancellationToken,
    ) -> VoiceResult<AudioData> {
        request.validate().map_err(VoiceError::InvalidConfig)?;
        let language = match request.language {
            Language::English | Language::French => request.language,
            Language::Auto => {
                return Err(VoiceError::Language(
                    "eSpeak NG requires an explicit English or French language".to_string(),
                ));
            }
        };
        let voice = request.voice.as_deref().unwrap_or(language.as_str());
        if !voice
            .trim()
            .to_ascii_lowercase()
            .starts_with(language.as_str())
        {
            return Err(VoiceError::Tts(format!(
                "voice {voice:?} does not match requested language {}",
                language.as_str()
            )));
        }
        cancel.check()?;
        let engine = EspeakNg::with_data_dir(voice, self.data.path())
            .map_err(|error| VoiceError::Tts(format!("cannot load voice {voice}: {error}")))?;
        let mut samples = Vec::new();
        let sample_rate = engine
            .synth_streaming(&request.text, |chunk, _| {
                if cancel.is_cancelled() {
                    return true;
                }
                samples.extend(
                    chunk
                        .iter()
                        .map(|sample| f32::from(*sample) / 32_768.0),
                );
                false
            })
            .map_err(|error| VoiceError::Tts(format!("synthesis failed: {error}")))?;
        cancel.check()?;
        if samples.is_empty() {
            return Err(VoiceError::Tts(
                "eSpeak NG produced no audio samples".to_string(),
            ));
        }
        AudioData::new(samples, sample_rate, 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthesizes_non_silent_english_and_french_speech() {
        let provider = EspeakNgProvider::new().unwrap();
        let mut outputs = Vec::new();
        for (language, text) in [
            (Language::English, "Hello. This is real speech synthesis."),
            (Language::French, "Bonjour. Ceci est une vraie synthèse vocale."),
        ] {
            let request = TtsRequest::new(1, text.to_string(), language);
            let audio = provider
                .synthesize(&request, &CancellationToken::new())
                .unwrap();
            assert_eq!(audio.sample_rate, 22_050);
            assert_eq!(audio.channels, 1);
            assert!(audio.duration_ms() > 100);
            assert!(audio.samples.iter().any(|sample| sample.abs() > 0.01));
            assert!(audio.samples.iter().all(|sample| sample.is_finite()));
            outputs.push(audio.samples);
        }
        assert_ne!(outputs[0], outputs[1]);
    }

    #[test]
    fn rejects_auto_language_and_honours_pre_cancellation() {
        let provider = EspeakNgProvider::new().unwrap();
        let auto = TtsRequest::new(1, "hello".to_string(), Language::Auto);
        assert!(matches!(
            provider.synthesize(&auto, &CancellationToken::new()),
            Err(VoiceError::Language(_))
        ));
        let request = TtsRequest::new(2, "hello".to_string(), Language::English);
        let cancel = CancellationToken::new();
        cancel.cancel();
        assert!(matches!(
            provider.synthesize(&request, &cancel),
            Err(VoiceError::Cancelled)
        ));
    }
}
