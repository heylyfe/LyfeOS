use crate::transcript::{collect_transcript, TranscriptOutcome};
use lyfe_voice::audio::{AudioData, CancellationToken};
use lyfe_voice::core_contract::{
    AudioFrame, Language, ProcessSpeechToText, SpeechToText, VoiceSession, WorkerProcessConfig,
};
use lyfe_voice::error::{VoiceError, VoiceResult};
use lyfe_voice::io::AudioInput;

pub const SAMPLE_RATE: u32 = 16_000;
pub const MAX_RECORDING_SECONDS: u64 = 60;
pub const MAX_SAMPLES: usize = SAMPLE_RATE as usize * MAX_RECORDING_SECONDS as usize;
const FRAME_SAMPLES: usize = 1_600;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Recording {
    samples: Vec<i16>,
}

impl Recording {
    /// `false` once there is no room for more; what fits is kept.
    pub fn push(&mut self, audio: AudioData) -> Result<bool, String> {
        let audio = audio
            .resampled(SAMPLE_RATE)
            .map_err(|error| error.to_string())?;
        let mono = audio.to_mono();
        let room = MAX_SAMPLES.saturating_sub(self.samples.len());
        let fits = mono.len() <= room;
        self.samples.extend(
            mono.into_iter()
                .take(room)
                .map(|sample| (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16),
        );
        Ok(fits)
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    pub fn samples(&self) -> &[i16] {
        &self.samples
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum CaptureOutcome {
    Recorded(Recording),
    Cancelled,
}

pub fn capture_audio(
    input: &dyn AudioInput,
    device_id: Option<&str>,
    stop_capture: &CancellationToken,
    cancel_session: &CancellationToken,
    on_first_audio: &mut dyn FnMut(),
) -> Result<CaptureOutcome, String> {
    let mut recording = Recording::default();
    let mut first_audio = true;
    let mut full = false;
    let result = input.capture(device_id, SAMPLE_RATE, stop_capture, &mut |audio| {
        cancel_session
            .check()
            .map_err(|error| VoiceError::AudioInput(error.to_string()))?;
        full = !recording.push(audio).map_err(VoiceError::AudioInput)?;
        if first_audio {
            first_audio = false;
            on_first_audio();
        }
        if full {
            // Out of time: the microphone stops, and what was said is typed.
            stop_capture.cancel();
            return Err(VoiceError::Cancelled);
        }
        Ok(())
    });
    if cancel_session.is_cancelled() {
        return Ok(CaptureOutcome::Cancelled);
    }
    match result {
        Ok(()) => Ok(CaptureOutcome::Recorded(recording)),
        Err(VoiceError::Cancelled) if stop_capture.is_cancelled() => {
            Ok(CaptureOutcome::Recorded(recording))
        }
        Err(error) => Err(error.to_string()),
    }
}

pub fn transcribe_recording(
    recording: &Recording,
    language: Language,
    worker: WorkerProcessConfig,
    cancel: &CancellationToken,
) -> Result<TranscriptOutcome, String> {
    if cancel.is_cancelled() {
        return Ok(TranscriptOutcome::Cancelled);
    }
    if recording.is_empty() {
        return Ok(TranscriptOutcome::Empty);
    }
    let mut client = ProcessSpeechToText::new(worker);
    let result = transcribe_with(&mut client, recording, language, cancel);
    drop(client);
    if cancel.is_cancelled() {
        return Ok(TranscriptOutcome::Cancelled);
    }
    result
}

pub fn transcribe_with(
    client: &mut dyn SpeechToText,
    recording: &Recording,
    language: Language,
    cancel: &CancellationToken,
) -> Result<TranscriptOutcome, String> {
    const SESSION_ID: u64 = 1;
    if cancel.is_cancelled() {
        return Ok(TranscriptOutcome::Cancelled);
    }
    if recording.is_empty() {
        return Ok(TranscriptOutcome::Empty);
    }
    let mut events = Vec::new();
    let result = (|| -> VoiceResult<()> {
        client.start_session(
            VoiceSession {
                session_id: SESSION_ID,
                requested_language: Some(language),
                streaming: false,
                wake_word_enabled: false,
                push_to_talk: true,
            },
            cancel,
        )?;
        for (index, samples) in recording.samples.chunks(FRAME_SAMPLES).enumerate() {
            cancel.check()?;
            let sequence = index as u64 + 1;
            let frame = AudioFrame {
                session_id: SESSION_ID,
                sequence,
                timestamp_ms: (index * FRAME_SAMPLES) as u64 * 1_000 / u64::from(SAMPLE_RATE),
                sample_rate_hz: SAMPLE_RATE,
                channels: 1,
                samples,
            };
            events.extend(client.push_audio(frame, cancel)?);
        }
        events.extend(client.finish_session(SESSION_ID, cancel)?);
        Ok(())
    })();
    if let Err(error) = result {
        if cancel.is_cancelled() || matches!(error, VoiceError::Cancelled) {
            return Ok(TranscriptOutcome::Cancelled);
        }
        return Err(error.to_string());
    }
    collect_transcript(&events, SESSION_ID, language)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lyfe_voice::core_contract::{TranscriptionEvent, TranscriptionResult};
    use lyfe_voice::io::AudioDeviceInfo;
    use std::sync::Mutex;

    #[test]
    fn recording_downmixes_and_bounds_memory() {
        let mut recording = Recording::default();
        recording
            .push(AudioData::new(vec![1.0, -1.0, 0.5, -0.5], SAMPLE_RATE, 2).unwrap())
            .unwrap();
        assert_eq!(recording.samples(), &[0, 0]);
        let large = AudioData::mono(vec![0.0; MAX_SAMPLES + 1], SAMPLE_RATE);
        assert!(!recording.push(large).unwrap());
        assert_eq!(recording.samples().len(), MAX_SAMPLES);
    }

    struct FakeInput {
        calls: Mutex<usize>,
    }

    impl AudioInput for FakeInput {
        fn name(&self) -> &str {
            "fake"
        }

        fn list_devices(&self) -> VoiceResult<Vec<AudioDeviceInfo>> {
            Ok(Vec::new())
        }

        fn capture(
            &self,
            _device_id: Option<&str>,
            _target_sample_rate: u32,
            cancel: &CancellationToken,
            on_audio: &mut dyn FnMut(AudioData) -> VoiceResult<()>,
        ) -> VoiceResult<()> {
            *self.calls.lock().unwrap() += 1;
            on_audio(AudioData::mono(vec![0.25; 160], SAMPLE_RATE))?;
            cancel.check()
        }
    }

    #[test]
    fn release_stops_capture_but_escape_discards_it() {
        let input = FakeInput {
            calls: Mutex::new(0),
        };
        let stop = CancellationToken::new();
        stop.cancel();
        let cancel = CancellationToken::new();
        let mut first_audio_notifications = 0;
        let outcome = capture_audio(&input, None, &stop, &cancel, &mut || {
            first_audio_notifications += 1
        })
        .unwrap();
        let CaptureOutcome::Recorded(recording) = outcome else {
            panic!("release was treated as Escape")
        };
        assert_eq!(recording.samples().len(), 160);
        assert_eq!(first_audio_notifications, 1);

        let stop = CancellationToken::new();
        let cancel = CancellationToken::new();
        cancel.cancel();
        assert_eq!(
            capture_audio(&input, None, &stop, &cancel, &mut || {}).unwrap(),
            CaptureOutcome::Cancelled
        );
        assert_eq!(*input.calls.lock().unwrap(), 2);
    }

    struct EndlessInput;

    impl AudioInput for EndlessInput {
        fn name(&self) -> &str {
            "endless"
        }

        fn list_devices(&self) -> VoiceResult<Vec<AudioDeviceInfo>> {
            Ok(Vec::new())
        }

        fn capture(
            &self,
            _device_id: Option<&str>,
            _target_sample_rate: u32,
            cancel: &CancellationToken,
            on_audio: &mut dyn FnMut(AudioData) -> VoiceResult<()>,
        ) -> VoiceResult<()> {
            loop {
                cancel.check()?;
                on_audio(AudioData::mono(vec![0.25; 7_000], SAMPLE_RATE))?;
            }
        }
    }

    #[test]
    fn a_minute_of_speech_is_kept_when_time_runs_out() {
        let (stop, cancel) = (CancellationToken::new(), CancellationToken::new());
        let outcome = capture_audio(&EndlessInput, None, &stop, &cancel, &mut || {}).unwrap();
        let CaptureOutcome::Recorded(recording) = outcome else {
            panic!("the recording was thrown away")
        };
        assert_eq!(recording.samples().len(), MAX_SAMPLES);
    }

    #[derive(Default)]
    struct FakeAsr {
        started: bool,
        finished: bool,
        frames: usize,
        language: Option<Language>,
    }

    impl SpeechToText for FakeAsr {
        fn start_session(
            &mut self,
            session: VoiceSession,
            cancel: &CancellationToken,
        ) -> VoiceResult<()> {
            cancel.check()?;
            self.started = true;
            self.language = session.requested_language;
            Ok(())
        }

        fn push_audio(
            &mut self,
            frame: AudioFrame<'_>,
            cancel: &CancellationToken,
        ) -> VoiceResult<Vec<TranscriptionEvent>> {
            cancel.check()?;
            assert!(self.started);
            self.frames += 1;
            assert_eq!(frame.sample_rate_hz, SAMPLE_RATE);
            assert_eq!(frame.channels, 1);
            Ok(Vec::new())
        }

        fn finish_session(
            &mut self,
            session_id: u64,
            cancel: &CancellationToken,
        ) -> VoiceResult<Vec<TranscriptionEvent>> {
            cancel.check()?;
            self.finished = true;
            Ok(vec![TranscriptionEvent::Final(TranscriptionResult {
                session_id,
                segment_id: 1,
                text: "bonjour".into(),
                language: Language::French,
                language_confidence: None,
                is_final: true,
                start_ms: 0,
                end_ms: 100,
            })])
        }

        fn cancel_session(&mut self, _session_id: u64) -> VoiceResult<()> {
            Ok(())
        }
    }

    #[test]
    fn asr_receives_the_explicit_language_and_all_audio() {
        let mut recording = Recording::default();
        recording
            .push(AudioData::mono(vec![0.0; FRAME_SAMPLES + 1], SAMPLE_RATE))
            .unwrap();
        let mut asr = FakeAsr::default();
        let outcome = transcribe_with(
            &mut asr,
            &recording,
            Language::French,
            &CancellationToken::new(),
        )
        .unwrap();
        assert_eq!(outcome, TranscriptOutcome::Text("bonjour".into()));
        assert!(asr.started && asr.finished);
        assert_eq!(asr.frames, 2);
        assert_eq!(asr.language, Some(Language::French));
    }

    #[test]
    fn cancelled_asr_never_finishes_or_returns_text() {
        let mut recording = Recording::default();
        recording
            .push(AudioData::mono(vec![0.0; 160], SAMPLE_RATE))
            .unwrap();
        let mut asr = FakeAsr::default();
        let cancel = CancellationToken::new();
        cancel.cancel();
        assert_eq!(
            transcribe_with(&mut asr, &recording, Language::English, &cancel).unwrap(),
            TranscriptOutcome::Cancelled
        );
        assert!(!asr.started && !asr.finished);
    }
}
