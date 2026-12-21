use jarvis_core::voice::TranscriptionResult;
use jarvis_core::{CancelToken, JarvisCore, Language as CoreLanguage};
use lyfe_voice::contract::{
    Language, TtsRequest, VoiceInputEvent, VOICE_CONTRACT_VERSION,
};
use lyfe_voice::core::{CoreAdapter, CoreDirective};
use lyfe_voice::error::{VoiceError, VoiceResult};
use lyfe_voice::CancellationToken;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

pub struct HostCoreAdapter {
    core: Mutex<JarvisCore>,
    cancel: CancelToken,
    next_request_id: AtomicU64,
}

impl HostCoreAdapter {
    pub fn new() -> VoiceResult<Self> {
        let core = JarvisCore::builder()
            .build()
            .map_err(|error| VoiceError::Core(error.to_string()))?;
        Ok(Self::with_core(core))
    }

    pub fn with_core(core: JarvisCore) -> Self {
        Self {
            core: Mutex::new(core),
            cancel: CancelToken::new(),
            next_request_id: AtomicU64::new(1),
        }
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
    }
}

impl CoreAdapter for HostCoreAdapter {
    fn name(&self) -> &str {
        "jarvis-core"
    }

    fn handle_event(
        &self,
        event: &VoiceInputEvent,
        cancel: &CancellationToken,
    ) -> VoiceResult<CoreDirective> {
        cancel.check()?;
        self.cancel.check().map_err(map_core_error)?;
        let VoiceInputEvent::TranscriptionFinal {
            contract_version,
            transcription,
        } = event
        else {
            return Ok(CoreDirective::None);
        };
        if contract_version != VOICE_CONTRACT_VERSION {
            return Err(VoiceError::Core(format!(
                "unsupported voice contract {contract_version}; expected {VOICE_CONTRACT_VERSION}"
            )));
        }
        if transcription.text.trim().is_empty() {
            return Ok(CoreDirective::None);
        }
        let language = to_core_language(
            transcription
                .detected_language
                .unwrap_or(transcription.language),
        );
        let fallback_language = if language.is_supported() {
            language
        } else {
            CoreLanguage::English
        };
        let result = TranscriptionResult {
            session_id: 1,
            segment_id: transcription.segment_id,
            text: transcription.text.clone(),
            language,
            language_confidence: transcription.language_confidence,
            is_final: transcription.is_final,
            start_ms: transcription.start_ms,
            end_ms: transcription.end_ms,
        };
        let turn = self
            .core
            .lock()
            .map_err(|_| VoiceError::Core("JARVIS Core lock is poisoned".to_string()))?
            .handle_transcription(&result, &self.cancel)
            .map_err(map_core_error)?;
        cancel.check()?;
        let response = turn.response.trim().to_string();
        if response.is_empty() {
            return Ok(CoreDirective::None);
        }
        let response_language = if turn.language.is_supported() {
            to_voice_language(turn.language)
        } else {
            to_voice_language(fallback_language)
        };
        let request_id = self.next_request_id.fetch_add(1, Ordering::Relaxed);
        let mut request = TtsRequest::new(request_id, response, response_language);
        request.segment_id = Some(transcription.segment_id);
        Ok(CoreDirective::Speak(request))
    }
}

fn to_core_language(language: Language) -> CoreLanguage {
    match language {
        Language::Auto => CoreLanguage::Unknown,
        Language::English => CoreLanguage::English,
        Language::French => CoreLanguage::French,
    }
}

fn to_voice_language(language: CoreLanguage) -> Language {
    match language {
        CoreLanguage::Unknown => Language::Auto,
        CoreLanguage::English => Language::English,
        CoreLanguage::French => Language::French,
    }
}

fn map_core_error(error: jarvis_core::CoreError) -> VoiceError {
    match error {
        jarvis_core::CoreError::Cancelled => VoiceError::Cancelled,
        other => VoiceError::Core(other.to_string()),
    }
}
