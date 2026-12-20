use super::{Language, SpeechEvent, SpeechRequest, TextToSpeech};
use crate::audio::CancellationToken;
use crate::contract::{Language as VoiceLanguage, TtsRequest};
use crate::error::{VoiceError, VoiceResult};
use crate::tts::TtsProvider;
use std::collections::HashMap;
use std::sync::Arc;

pub struct ContractTextToSpeech {
    provider: Arc<dyn TtsProvider>,
    chunk_frames: usize,
    active: HashMap<u64, ActiveSpeech>,
}

struct ActiveSpeech {
    cancel: CancellationToken,
    interruptible: bool,
}

impl ContractTextToSpeech {
    pub fn new(provider: Arc<dyn TtsProvider>) -> VoiceResult<Self> {
        Self::with_chunk_frames(provider, 3_200)
    }

    pub fn with_chunk_frames(
        provider: Arc<dyn TtsProvider>,
        chunk_frames: usize,
    ) -> VoiceResult<Self> {
        if chunk_frames == 0 || chunk_frames > 1_000_000 {
            return Err(VoiceError::InvalidConfig(
                "TTS chunk size must be between 1 and 1000000 frames".to_string(),
            ));
        }
        Ok(Self {
            provider,
            chunk_frames,
            active: HashMap::new(),
        })
    }

    pub fn cancel_interruptible(&mut self) {
        for active in self.active.values() {
            if active.interruptible {
                active.cancel.cancel();
            }
        }
    }
}

impl TextToSpeech for ContractTextToSpeech {
    fn speak(
        &mut self,
        request: SpeechRequest,
        cancel: &CancellationToken,
        sink: &mut dyn FnMut(SpeechEvent),
    ) -> VoiceResult<()> {
        if request.utterance_id == 0 || request.session_id == 0 {
            return Err(VoiceError::InvalidConfig(
                "utterance and session IDs must be non-zero".to_string(),
            ));
        }
        if request.text.trim().is_empty() {
            return Err(VoiceError::InvalidConfig(
                "TTS text is empty".to_string(),
            ));
        }
        let language = match request.language {
            Language::English => VoiceLanguage::English,
            Language::French => VoiceLanguage::French,
            Language::Unknown => {
                return Err(VoiceError::Language(
                    "TTS requires English or French".to_string(),
                ));
            }
        };
        if self.active.contains_key(&request.utterance_id) {
            return Err(VoiceError::QueueFull);
        }
        cancel.check()?;
        let utterance_id = request.utterance_id;
        let mut internal = TtsRequest::new(utterance_id, request.text, language);
        internal.voice = request.voice_id;
        internal.interrupt_previous = false;
        let local_cancel = cancel.child();
        self.active.insert(
            utterance_id,
            ActiveSpeech {
                cancel: local_cancel.clone(),
                interruptible: request.interruptible,
            },
        );
        sink(SpeechEvent::Started { utterance_id });
        let result = (|| {
            local_cancel.check()?;
            let audio = self
                .provider
                .synthesize(&internal, &local_cancel)?
                .resampled(16_000)?;
            let mono = audio.to_mono();
            for (sequence, chunk) in mono.chunks(self.chunk_frames).enumerate() {
                local_cancel.check()?;
                sink(SpeechEvent::AudioChunk {
                    utterance_id,
                    sequence: sequence as u64,
                    sample_rate_hz: 16_000,
                    channels: 1,
                    pcm_i16: chunk.iter().map(|sample| float_to_i16(*sample)).collect(),
                });
            }
            Ok(())
        })();
        self.active.remove(&utterance_id);
        match result {
            Ok(()) => {
                sink(SpeechEvent::Finished { utterance_id });
                Ok(())
            }
            Err(VoiceError::Cancelled) => {
                sink(SpeechEvent::Cancelled { utterance_id });
                Ok(())
            }
            Err(error) => Err(error),
        }
    }

    fn cancel_speech(&mut self, utterance_id: u64) -> VoiceResult<()> {
        if let Some(active) = self.active.get(&utterance_id) {
            active.cancel.cancel();
        }
        Ok(())
    }
}

fn float_to_i16(sample: f32) -> i16 {
    if sample <= -1.0 {
        i16::MIN
    } else if sample >= 1.0 {
        i16::MAX
    } else {
        (sample * f32::from(i16::MAX)).round() as i16
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::AudioData;
    use crate::tts::{MockTtsProvider, TtsCapabilities};

    fn request() -> SpeechRequest {
        SpeechRequest {
            utterance_id: 9,
            session_id: 7,
            text: "Bonjour Jarvis".to_string(),
            language: Language::French,
            voice_id: None,
            interruptible: true,
        }
    }

    #[test]
    fn complete_audio_becomes_ordered_canonical_pcm_chunks() {
        let mut adapter = ContractTextToSpeech::new(Arc::new(MockTtsProvider::default())).unwrap();
        let mut events = Vec::new();
        adapter
            .speak(request(), &CancellationToken::new(), &mut |event| {
                events.push(event);
            })
            .unwrap();
        assert!(matches!(events.first(), Some(SpeechEvent::Started { utterance_id: 9 })));
        assert!(matches!(events.last(), Some(SpeechEvent::Finished { utterance_id: 9 })));
        let chunks: Vec<&SpeechEvent> = events
            .iter()
            .filter(|event| matches!(event, SpeechEvent::AudioChunk { .. }))
            .collect();
        assert!(chunks.len() >= 2);
        for (sequence, event) in chunks.iter().enumerate() {
            let SpeechEvent::AudioChunk {
                utterance_id,
                sequence: actual_sequence,
                sample_rate_hz,
                channels,
                pcm_i16,
            } = event
            else {
                unreachable!()
            };
            assert_eq!(*utterance_id, 9);
            assert_eq!(*actual_sequence, sequence as u64);
            assert_eq!(*sample_rate_hz, 16_000);
            assert_eq!(*channels, 1);
            assert!(!pcm_i16.is_empty());
        }
    }

    struct CancelDuringSynthesis;

    impl TtsProvider for CancelDuringSynthesis {
        fn name(&self) -> &str {
            "cancel-during-synthesis"
        }

        fn capabilities(&self) -> TtsCapabilities {
            TtsCapabilities {
                offline: true,
                streaming: false,
            }
        }

        fn supported_languages(&self) -> Vec<VoiceLanguage> {
            vec![VoiceLanguage::French]
        }

        fn synthesize(
            &self,
            _request: &TtsRequest,
            cancel: &CancellationToken,
        ) -> VoiceResult<AudioData> {
            cancel.cancel();
            Err(VoiceError::Cancelled)
        }
    }

    #[test]
    fn cancellation_has_an_explicit_event() {
        let mut adapter = ContractTextToSpeech::new(Arc::new(CancelDuringSynthesis)).unwrap();
        let mut events = Vec::new();
        adapter
            .speak(request(), &CancellationToken::new(), &mut |event| {
                events.push(event);
            })
            .unwrap();
        assert_eq!(events.len(), 2);
        assert!(matches!(events[0], SpeechEvent::Started { utterance_id: 9 }));
        assert!(matches!(events[1], SpeechEvent::Cancelled { utterance_id: 9 }));
    }

    #[cfg(feature = "espeak-ng-provider")]
    #[test]
    fn real_french_provider_emits_non_silent_canonical_audio() {
        let mut adapter =
            ContractTextToSpeech::new(Arc::new(crate::tts::EspeakNgProvider::new().unwrap()))
                .unwrap();
        let mut events = Vec::new();
        adapter
            .speak(request(), &CancellationToken::new(), &mut |event| {
                events.push(event);
            })
            .unwrap();
        assert!(events.iter().any(|event| matches!(
            event,
            SpeechEvent::AudioChunk { pcm_i16, .. }
                if pcm_i16.iter().any(|sample| sample.abs() > 327)
        )));
        assert!(matches!(events.last(), Some(SpeechEvent::Finished { utterance_id: 9 })));
    }
}
