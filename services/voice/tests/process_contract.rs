use lyfe_voice::audio::CancellationToken;
use lyfe_voice::core_contract::{
    AudioFrame, ContractError, ErrorCategory, Language, ProcessSpeechToText, ProcessTextToSpeech,
    SpeechEvent, SpeechRequest, SpeechToText, TextToSpeech, TranscriptionEvent, VoiceSession,
    WorkerProcessConfig,
};
use lyfe_voice::error::VoiceError;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn config(mode: &str, delay_ms: u64, timeout: Duration) -> WorkerProcessConfig {
    WorkerProcessConfig::new(
        PathBuf::from(env!("CARGO_BIN_EXE_voice-mock-worker")),
        vec![
            format!("--{mode}"),
            "--delay-ms".to_string(),
            delay_ms.to_string(),
        ],
        timeout,
    )
    .unwrap()
}

fn session() -> VoiceSession {
    VoiceSession {
        session_id: 7,
        requested_language: Some(Language::English),
        streaming: true,
        wake_word_enabled: false,
        push_to_talk: true,
    }
}

fn speech() -> SpeechRequest {
    SpeechRequest {
        utterance_id: 9,
        session_id: 7,
        text: "Hello from the canonical contract".to_string(),
        language: Language::English,
        voice_id: None,
        interruptible: true,
    }
}

#[test]
fn asr_worker_round_trip_uses_canonical_events_and_busy_errors() {
    let mut client = ProcessSpeechToText::new(config("asr", 0, Duration::from_secs(2)));
    let cancel = CancellationToken::new();
    client.start_session(session(), &cancel).unwrap();
    let busy = client.start_session(session(), &cancel).unwrap_err();
    assert!(matches!(busy, VoiceError::QueueFull));
    assert_eq!(
        ContractError::from_voice(7, None, &busy).category,
        ErrorCategory::Busy
    );

    let samples = vec![8_192_i16; 160];
    let mut events = Vec::new();
    for sequence in 1..=100 {
        let frame = AudioFrame {
            session_id: 7,
            sequence,
            timestamp_ms: sequence * 10,
            sample_rate_hz: 16_000,
            channels: 1,
            samples: &samples,
        };
        events.extend(client.push_audio(frame, &cancel).unwrap());
    }
    events.extend(client.finish_session(7, &cancel).unwrap());
    let final_event = events
        .iter()
        .find(|event| matches!(event, TranscriptionEvent::Final(_)))
        .expect("final transcript");
    let TranscriptionEvent::Final(transcript) = final_event else {
        unreachable!()
    };
    assert_eq!(transcript.text, "hello from worker");
    assert_eq!(transcript.language, Language::English);
    assert_eq!(transcript.session_id, 7);
}

#[test]
fn tts_worker_flushes_first_audio_before_later_chunks() {
    let mut client = ProcessTextToSpeech::new(config("tts", 0, Duration::from_secs(2)));
    let started = Instant::now();
    let mut first_audio = None;
    let mut sequences = Vec::new();
    client
        .speak(speech(), &CancellationToken::new(), &mut |event| {
            if let SpeechEvent::AudioChunk { sequence, .. } = event {
                if first_audio.is_none() {
                    first_audio = Some(Instant::now());
                }
                sequences.push(sequence);
            }
        })
        .unwrap();
    let completed = Instant::now();
    let first_audio = first_audio.expect("first audio chunk");
    assert!(completed.duration_since(first_audio) >= Duration::from_millis(300));
    assert_eq!(sequences, vec![0, 1, 2]);
    assert!(started.elapsed() >= Duration::from_millis(400));
}

#[test]
fn tts_worker_deadline_maps_to_timeout() {
    let mut client = ProcessTextToSpeech::new(config("tts", 500, Duration::from_millis(50)));
    let error = client
        .speak(speech(), &CancellationToken::new(), &mut |_| {})
        .unwrap_err();
    assert!(matches!(error, VoiceError::Timeout(_)));
    assert_eq!(
        ContractError::from_voice(7, None, &error).category,
        ErrorCategory::Timeout
    );
}

#[test]
fn tts_worker_active_cancellation_kills_the_worker() {
    let mut client = ProcessTextToSpeech::new(config("tts", 500, Duration::from_secs(2)));
    let cancel = CancellationToken::new();
    let cancelled = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        cancelled.cancel();
    });
    let started = Instant::now();
    let error = client.speak(speech(), &cancel, &mut |_| {}).unwrap_err();
    assert!(matches!(error, VoiceError::Cancelled));
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(
        ContractError::from_voice(7, None, &error).category,
        ErrorCategory::Cancelled
    );
}

#[test]
fn external_core_style_cancellation_reaches_process_client() {
    let flag = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let external = Arc::clone(&flag);
    let cancel = CancellationToken::from_check(move || {
        external.load(std::sync::atomic::Ordering::Acquire)
    });
    let mut client = ProcessTextToSpeech::new(config("tts", 0, Duration::from_secs(2)));
    assert!(matches!(
        client.speak(speech(), &cancel, &mut |_| {}),
        Err(VoiceError::Cancelled)
    ));
}
