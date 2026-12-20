use crate::audio::CancellationToken;
use crate::contract::{Language, Transcription};
use crate::error::VoiceResult;
use crate::resources::ResourceUsage;
use crate::vad::AudioSegment;

mod process;
#[cfg(feature = "tinyasr-provider")]
mod tinyasr;

pub use process::ProcessAsrProvider;
#[cfg(feature = "tinyasr-provider")]
pub use tinyasr::TinyAsrProvider;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AsrCapabilities {
    pub offline: bool,
    pub streaming: bool,
    pub word_timestamps: bool,
    pub confidence: bool,
}

pub trait AsrProvider: Send + Sync {
    fn name(&self) -> &str;
    fn capabilities(&self) -> AsrCapabilities;
    fn supported_languages(&self) -> Vec<Language>;
    fn last_resource_usage(&self) -> Option<ResourceUsage> {
        None
    }

    fn transcribe(
        &self,
        segment: &AudioSegment,
        language: Language,
        cancel: &CancellationToken,
        on_partial: &mut dyn FnMut(Transcription),
    ) -> VoiceResult<Transcription>;
}

#[derive(Clone, Debug)]
pub struct MockAsrProvider {
    pub transcript: String,
    pub language: Language,
    pub partial: bool,
}

impl MockAsrProvider {
    pub fn new(transcript: impl Into<String>, language: Language) -> Self {
        Self {
            transcript: transcript.into(),
            language,
            partial: true,
        }
    }
}

impl AsrProvider for MockAsrProvider {
    fn name(&self) -> &str {
        "mock-asr"
    }

    fn capabilities(&self) -> AsrCapabilities {
        AsrCapabilities {
            offline: true,
            streaming: self.partial,
            word_timestamps: false,
            confidence: false,
        }
    }

    fn supported_languages(&self) -> Vec<Language> {
        vec![Language::English, Language::French]
    }

    fn transcribe(
        &self,
        segment: &AudioSegment,
        language: Language,
        cancel: &CancellationToken,
        on_partial: &mut dyn FnMut(Transcription),
    ) -> VoiceResult<Transcription> {
        cancel.check()?;
        let requested = if language == Language::Auto {
            self.language
        } else {
            language
        };
        let mut transcription = Transcription::new(
            segment.id,
            self.transcript.clone(),
            requested,
            self.name().to_string(),
        );
        transcription.detected_language = Some(requested);
        transcription.start_ms = segment.start_ms();
        transcription.end_ms = segment.end_ms();
        if self.partial {
            on_partial(transcription.clone());
        }
        cancel.check()?;
        transcription.is_final = true;
        Ok(transcription)
    }
}
