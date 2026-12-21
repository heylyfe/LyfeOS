use lyfe_voice::asr::{AsrCapabilities, AsrProvider, ProcessAsrProvider};
use lyfe_voice::contract::{Language, Transcription};
use lyfe_voice::error::{VoiceError, VoiceResult};
use lyfe_voice::resources::ResourceUsage;
use lyfe_voice::tts::{ProcessTtsProvider, TtsCapabilities, TtsProvider};
use lyfe_voice::vad::AudioSegment;
use lyfe_voice::{AudioData, CancellationToken, TtsRequest};

pub struct RestartingAsrProvider {
    inner: ProcessAsrProvider,
}

impl RestartingAsrProvider {
    pub fn new(inner: ProcessAsrProvider) -> Self {
        Self { inner }
    }
}

impl AsrProvider for RestartingAsrProvider {
    fn name(&self) -> &str {
        self.inner.name()
    }

    fn capabilities(&self) -> AsrCapabilities {
        self.inner.capabilities()
    }

    fn supported_languages(&self) -> Vec<Language> {
        self.inner.supported_languages()
    }

    fn last_resource_usage(&self) -> Option<ResourceUsage> {
        self.inner.last_resource_usage()
    }

    fn transcribe(
        &self,
        segment: &AudioSegment,
        language: Language,
        cancel: &CancellationToken,
        on_partial: &mut dyn FnMut(Transcription),
    ) -> VoiceResult<Transcription> {
        match self
            .inner
            .transcribe(segment, language, cancel, &mut *on_partial)
        {
            Err(VoiceError::Asr(_) | VoiceError::Disconnected) => {
                self.inner
                    .transcribe(segment, language, cancel, on_partial)
            }
            result => result,
        }
    }
}

pub struct RestartingTtsProvider {
    inner: ProcessTtsProvider,
}

impl RestartingTtsProvider {
    pub fn new(inner: ProcessTtsProvider) -> Self {
        Self { inner }
    }
}

impl TtsProvider for RestartingTtsProvider {
    fn name(&self) -> &str {
        self.inner.name()
    }

    fn capabilities(&self) -> TtsCapabilities {
        self.inner.capabilities()
    }

    fn supported_languages(&self) -> Vec<Language> {
        self.inner.supported_languages()
    }

    fn last_resource_usage(&self) -> Option<ResourceUsage> {
        self.inner.last_resource_usage()
    }

    fn synthesize(
        &self,
        request: &TtsRequest,
        cancel: &CancellationToken,
    ) -> VoiceResult<AudioData> {
        match self.inner.synthesize(request, cancel) {
            Err(VoiceError::Tts(_) | VoiceError::Disconnected) => {
                self.inner.synthesize(request, cancel)
            }
            result => result,
        }
    }
}
