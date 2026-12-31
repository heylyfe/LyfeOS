//! What JARVIS hears with: the model picked in Settings, and TinyASR while
//! that one is missing or broken, so that JARVIS is never deaf.

use ai_downloads::{speech, Shelf, VOICE_DETECTOR};
use lyfe_voice::asr::{AsrCapabilities, AsrProvider, ServedAsrProvider};
use lyfe_voice::audio::CancellationToken;
use lyfe_voice::contract::{Language, Transcription};
use lyfe_voice::error::{VoiceError, VoiceResult};
use lyfe_voice::vad::AudioSegment;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[derive(Debug, PartialEq, Eq)]
pub struct SpeechModel {
    pub name: &'static str,
    /// `services/voice-transcribe`.
    pub worker: PathBuf,
    pub model: PathBuf,
    pub detector: PathBuf,
}

/// None for TinyASR. An error says what is missing. The worker is the first of
/// `workers` that is there.
pub fn find_speech(
    shelf: &Shelf,
    id: &str,
    workers: &[PathBuf],
) -> Result<Option<SpeechModel>, String> {
    let Some(item) = speech(id) else {
        return Ok(None);
    };
    let name = item.name;
    let (Some(model), Some(detector)) = (shelf.find(item), shelf.find(&VOICE_DETECTOR)) else {
        return Err(format!(
            "{name} is not on this PC yet: open JARVIS in Settings to download it"
        ));
    };
    let worker = workers.iter().find(|path| path.is_file()).ok_or_else(|| {
        format!("{name} needs transcribe-worker: name it with --transcribe-worker")
    })?;
    Ok(Some(SpeechModel {
        name,
        worker: worker.clone(),
        model,
        detector,
    }))
}

impl SpeechModel {
    pub fn provider(&self, timeout: Duration) -> ServedAsrProvider {
        let arguments = vec![
            "--model".to_string(),
            self.model.to_string_lossy().into_owned(),
            "--vad".to_string(),
            self.detector.to_string_lossy().into_owned(),
            "--serve".to_string(),
        ];
        ServedAsrProvider::new(self.name, &self.worker, arguments, timeout)
    }
}

pub struct Listening {
    chosen: Option<ServedAsrProvider>,
    /// The chosen one failed. TinyASR has it until JARVIS starts again.
    failed: AtomicBool,
    tinyasr: ServedAsrProvider,
}

impl Listening {
    pub fn new(chosen: Option<ServedAsrProvider>, tinyasr: ServedAsrProvider) -> Self {
        Self {
            chosen,
            failed: AtomicBool::new(false),
            tinyasr,
        }
    }

    fn now(&self) -> &ServedAsrProvider {
        match &self.chosen {
            Some(chosen) if !self.failed.load(Ordering::Relaxed) => chosen,
            _ => &self.tinyasr,
        }
    }

    pub fn warm_up(&self) -> VoiceResult<()> {
        self.now().warm_up()
    }

    pub fn rest(&self) {
        self.now().rest();
    }
}

impl AsrProvider for Listening {
    fn name(&self) -> &str {
        self.now().name()
    }

    fn capabilities(&self) -> AsrCapabilities {
        self.now().capabilities()
    }

    fn supported_languages(&self) -> Vec<Language> {
        self.now().supported_languages()
    }

    fn transcribe(
        &self,
        segment: &AudioSegment,
        language: Language,
        cancel: &CancellationToken,
        on_partial: &mut dyn FnMut(Transcription),
    ) -> VoiceResult<Transcription> {
        let now = self.now();
        match now.transcribe(segment, language, cancel, on_partial) {
            Err(error)
                if !matches!(error, VoiceError::Cancelled) && !std::ptr::eq(now, &self.tinyasr) =>
            {
                eprintln!(
                    "jarvis-host: {} failed ({error}). JARVIS listens with TinyASR until it starts again.",
                    now.name()
                );
                self.failed.store(true, Ordering::Relaxed);
                now.rest();
                self.tinyasr
                    .transcribe(segment, language, cancel, on_partial)
            }
            result => result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_needs_the_model_the_detector_and_the_worker() {
        let folder = tempfile::tempdir().unwrap();
        let shelf = Shelf::at(folder.path());
        let worker = folder.path().join("transcribe-worker");
        let workers = [folder.path().join("nowhere"), worker.clone()];
        let find = |id| find_speech(&shelf, id, &workers);
        assert_eq!(find("tinyasr"), Ok(None));
        let item = speech("cohere-nano").unwrap();
        for file in [item.file, VOICE_DETECTOR.file] {
            assert!(find(item.id).unwrap_err().contains("to download it"));
            std::fs::write(folder.path().join(file), "x").unwrap();
        }
        assert!(find(item.id).unwrap_err().contains("--transcribe-worker"));
        std::fs::write(&worker, "x").unwrap();
        let found = find(item.id).unwrap().unwrap();
        assert_eq!((found.name, found.worker), (item.name, worker));
        // Another one is not here.
        assert!(find("parakeet-ultra").is_err());
    }

    #[test]
    fn settings_offers_the_speech_models_there_are() {
        let mut ids: Vec<&str> = ai_downloads::SPEECH.iter().map(|it| it.id).collect();
        ids.push("tinyasr");
        assert_eq!(settings::JARVIS_HOST_SPEECH_MODELS.to_vec(), ids);
    }

    #[cfg(unix)]
    #[test]
    fn tinyasr_takes_over_from_a_model_that_fails_and_keeps_it() {
        use lyfe_voice::vad::SegmentEndReason;
        let served = |name: &str, script: &str| {
            let arguments = vec!["-c".to_string(), script.to_string()];
            ServedAsrProvider::new(name, "/bin/sh", arguments, Duration::from_secs(5))
        };
        let says =
            |text: &str| format!(r#"while read -r line; do echo '{{"text":"{text}"}}'; done"#);
        let hear = |listening: &Listening, cancel: &CancellationToken| {
            let segment = AudioSegment {
                id: 1,
                samples: vec![0.0; 160],
                sample_rate: 16_000,
                start_sample: 0,
                end_sample: 160,
                reason: SegmentEndReason::EndOfStream,
            };
            listening
                .transcribe(&segment, Language::English, cancel, &mut |_| {})
                .map(|said| said.text)
        };
        let cancel = CancellationToken::new();
        let good = Listening::new(
            Some(served("big", &says("big"))),
            served("tiny", &says("tiny")),
        );
        assert_eq!(hear(&good, &cancel).unwrap(), "big");
        let stopped = CancellationToken::new();
        stopped.cancel();
        assert!(hear(&good, &stopped).is_err());
        assert_eq!(hear(&good, &cancel).unwrap(), "big", "a stop is no failure");

        for broken in [
            "exit 1",
            r#"while read -r l; do echo '{"error":"no"}'; done"#,
        ] {
            let bad = Listening::new(Some(served("big", broken)), served("tiny", &says("tiny")));
            bad.warm_up().unwrap();
            assert_eq!(hear(&bad, &cancel).unwrap(), "tiny");
            assert_eq!(bad.name(), "tiny");
        }
        let none = Listening::new(None, served("tiny", &says("tiny")));
        assert_eq!(hear(&none, &cancel).unwrap(), "tiny");
    }
}
