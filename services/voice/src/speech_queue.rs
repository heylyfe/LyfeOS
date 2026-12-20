use crate::audio::CancellationToken;
use crate::contract::{
    AudioOutputEvent, TtsRequest, VoiceEvent, VOICE_CONTRACT_VERSION,
};
use crate::error::{ErrorInfo, VoiceError, VoiceResult};
use crate::io::AudioOutput;
use crate::metrics::PipelineMetrics;
use crate::tts::TtsProvider;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

enum SpeechCommand {
    Speak {
        request: TtsRequest,
        generation: u64,
        cancel: CancellationToken,
    },
    Stop,
}

struct ActiveSpeech {
    generation: u64,
    cancel: CancellationToken,
}

pub struct SpeechQueue {
    sender: Mutex<Option<SyncSender<SpeechCommand>>>,
    worker: Mutex<Option<JoinHandle<()>>>,
    generation: Arc<AtomicU64>,
    current: Arc<Mutex<Option<ActiveSpeech>>>,
    state_changed: Arc<Condvar>,
}

impl SpeechQueue {
    pub fn start(
        provider: Arc<dyn TtsProvider>,
        output: Arc<dyn AudioOutput>,
        device_id: Option<String>,
        capacity: usize,
        events: mpsc::Sender<VoiceEvent>,
        metrics: PipelineMetrics,
    ) -> VoiceResult<Self> {
        if capacity == 0 {
            return Err(VoiceError::InvalidConfig(
                "speech queue capacity must be positive".to_string(),
            ));
        }
        let (sender, receiver) = mpsc::sync_channel(capacity);
        let generation = Arc::new(AtomicU64::new(1));
        let current = Arc::new(Mutex::new(None));
        let state_changed = Arc::new(Condvar::new());
        let worker_generation = Arc::clone(&generation);
        let worker_current = Arc::clone(&current);
        let worker_state_changed = Arc::clone(&state_changed);
        let worker = thread::Builder::new()
            .name("voice-speech".to_string())
            .spawn(move || {
                speech_worker(
                    receiver,
                    provider,
                    output,
                    device_id,
                    events,
                    metrics,
                    worker_generation,
                    worker_current,
                    worker_state_changed,
                );
            })?;
        Ok(Self {
            sender: Mutex::new(Some(sender)),
            worker: Mutex::new(Some(worker)),
            generation,
            current,
            state_changed,
        })
    }

    pub fn speak(&self, request: TtsRequest) -> VoiceResult<()> {
        request.validate().map_err(VoiceError::InvalidConfig)?;
        if request.interrupt_previous {
            self.cancel_all();
        }
        let generation = self.generation.load(Ordering::Acquire);
        let cancel = CancellationToken::new();
        let sender = self
            .sender
            .lock()
            .expect("speech sender lock")
            .as_ref()
            .cloned()
            .ok_or(VoiceError::Disconnected)?;
        sender
            .send(SpeechCommand::Speak {
                request,
                generation,
                cancel,
            })
            .map_err(|_| VoiceError::Disconnected)
    }

    pub fn cancel_all(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
        if let Some(active) = self
            .current
            .lock()
            .expect("current speech lock")
            .as_ref()
        {
            active.cancel.cancel();
        }
    }

    pub fn interrupt(&self, timeout: Duration) -> VoiceResult<Option<Duration>> {
        let started = Instant::now();
        let invalidated_generation = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        let mut current = self.current.lock().expect("current speech lock");
        if let Some(active) = current
            .as_ref()
            .filter(|active| active.generation < invalidated_generation)
        {
            active.cancel.cancel();
        }
        if !current.as_ref().is_some_and(|active| {
            active.generation < invalidated_generation
        }) {
            return Ok(None);
        }
        loop {
            if !current.as_ref().is_some_and(|active| {
                active.generation < invalidated_generation
            }) {
                return Ok(Some(started.elapsed()));
            }
            let remaining = timeout.checked_sub(started.elapsed()).ok_or_else(|| {
                VoiceError::Timeout(format!(
                    "speech did not stop within {} ms",
                    timeout.as_millis()
                ))
            })?;
            let (next, wait) = self
                .state_changed
                .wait_timeout(current, remaining)
                .expect("current speech wait");
            current = next;
            if wait.timed_out()
                && current.as_ref().is_some_and(|active| {
                    active.generation < invalidated_generation
                })
            {
                return Err(VoiceError::Timeout(format!(
                    "speech did not stop within {} ms",
                    timeout.as_millis()
                )));
            }
        }
    }

    pub fn shutdown(&self) {
        let sender = self
            .sender
            .lock()
            .expect("speech sender lock")
            .take();
        if let Some(sender) = sender {
            let _ = sender.send(SpeechCommand::Stop);
        }
        let worker = self.worker.lock().expect("speech worker lock").take();
        if let Some(worker) = worker {
            if worker.thread().id() != thread::current().id() {
                let _ = worker.join();
            }
        }
    }
}

impl Drop for SpeechQueue {
    fn drop(&mut self) {
        self.cancel_all();
        self.shutdown();
    }
}

fn speech_worker(
    receiver: Receiver<SpeechCommand>,
    provider: Arc<dyn TtsProvider>,
    output: Arc<dyn AudioOutput>,
    device_id: Option<String>,
    events: mpsc::Sender<VoiceEvent>,
    metrics: PipelineMetrics,
    generation: Arc<AtomicU64>,
    current: Arc<Mutex<Option<ActiveSpeech>>>,
    state_changed: Arc<Condvar>,
) {
    while let Ok(command) = receiver.recv() {
        match command {
            SpeechCommand::Stop => break,
            SpeechCommand::Speak {
                request,
                generation: command_generation,
                cancel,
            } => {
                {
                    let mut active = current.lock().expect("current speech lock");
                    if command_generation != generation.load(Ordering::Acquire)
                        || cancel.is_cancelled()
                    {
                        continue;
                    }
                    *active = Some(ActiveSpeech {
                        generation: command_generation,
                        cancel: cancel.clone(),
                    });
                }
                let request_id = request.request_id;
                send_output(
                    &events,
                    AudioOutputEvent::SynthesisStarted {
                        contract_version: VOICE_CONTRACT_VERSION.to_string(),
                        request_id,
                    },
                );
                let synthesis_started = Instant::now();
                let synthesized = provider.synthesize(&request, &cancel);
                metrics.synthesis(synthesis_started.elapsed());
                match synthesized {
                    Ok(audio) => {
                        let sample_rate = audio.sample_rate;
                        let duration_ms = audio.duration_ms();
                        send_output(
                            &events,
                            AudioOutputEvent::PlaybackStarted {
                                contract_version: VOICE_CONTRACT_VERSION.to_string(),
                                request_id,
                                sample_rate,
                                duration_ms,
                            },
                        );
                        let playback_started = Instant::now();
                        let result = output.play(device_id.as_deref(), audio, &cancel);
                        metrics.playback(playback_started.elapsed());
                        match result {
                            Ok(()) => send_output(
                                &events,
                                AudioOutputEvent::PlaybackFinished {
                                    contract_version: VOICE_CONTRACT_VERSION.to_string(),
                                    request_id,
                                },
                            ),
                            Err(VoiceError::Cancelled) => {
                                metrics.cancelled();
                                send_output(
                                    &events,
                                    AudioOutputEvent::Cancelled {
                                        contract_version: VOICE_CONTRACT_VERSION.to_string(),
                                        request_id,
                                    },
                                );
                            }
                            Err(error) => {
                                metrics.error();
                                send_output(
                                    &events,
                                    AudioOutputEvent::Error {
                                        contract_version: VOICE_CONTRACT_VERSION.to_string(),
                                        request_id,
                                        error: ErrorInfo::new(&error, request.segment_id),
                                    },
                                );
                            }
                        }
                    }
                    Err(VoiceError::Cancelled) => {
                        metrics.cancelled();
                        send_output(
                            &events,
                            AudioOutputEvent::Cancelled {
                                contract_version: VOICE_CONTRACT_VERSION.to_string(),
                                request_id,
                            },
                        );
                    }
                    Err(error) => {
                        metrics.error();
                        send_output(
                            &events,
                            AudioOutputEvent::Error {
                                contract_version: VOICE_CONTRACT_VERSION.to_string(),
                                request_id,
                                error: ErrorInfo::new(&error, request.segment_id),
                            },
                        );
                    }
                }
                *current.lock().expect("current speech lock") = None;
                state_changed.notify_all();
            }
        }
    }
}

fn send_output(events: &mpsc::Sender<VoiceEvent>, event: AudioOutputEvent) {
    let _ = events.send(VoiceEvent::Output(event));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::AudioData;
    use crate::contract::Language;
    use crate::io::MockAudioOutput;
    use crate::tts::{MockTtsProvider, TtsCapabilities, TtsProvider};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Condvar;
    use std::time::{Duration, Instant};

    struct BlockingTts {
        inner: MockTtsProvider,
        started: Arc<AtomicBool>,
        release: Arc<(Mutex<bool>, Condvar)>,
    }

    struct GatedOutput {
        started: Arc<AtomicBool>,
        release: Arc<(Mutex<bool>, Condvar)>,
    }

    struct ReleaseGateOnDrop {
        release: Arc<(Mutex<bool>, Condvar)>,
    }

    impl ReleaseGateOnDrop {
        fn release(&self) {
            let (lock, condition) = &*self.release;
            *lock.lock().expect("test gate lock") = true;
            condition.notify_all();
        }
    }

    impl Drop for ReleaseGateOnDrop {
        fn drop(&mut self) {
            self.release();
        }
    }

    impl AudioOutput for GatedOutput {
        fn name(&self) -> &str {
            "gated-test-output"
        }

        fn list_devices(&self) -> VoiceResult<Vec<crate::io::AudioDeviceInfo>> {
            Ok(Vec::new())
        }

        fn play(
            &self,
            _device_id: Option<&str>,
            audio: AudioData,
            cancel: &CancellationToken,
        ) -> VoiceResult<()> {
            audio.validate()?;
            self.started.store(true, Ordering::Release);
            let (lock, condition) = &*self.release;
            let mut released = lock.lock().expect("test gate lock");
            while !*released {
                released = condition.wait(released).expect("test gate wait");
            }
            drop(released);
            cancel.check()
        }
    }

    impl TtsProvider for BlockingTts {
        fn name(&self) -> &str {
            "blocking-test-tts"
        }

        fn capabilities(&self) -> TtsCapabilities {
            self.inner.capabilities()
        }

        fn supported_languages(&self) -> Vec<Language> {
            self.inner.supported_languages()
        }

        fn synthesize(
            &self,
            request: &TtsRequest,
            cancel: &CancellationToken,
        ) -> VoiceResult<AudioData> {
            self.started.store(true, Ordering::Release);
            let (lock, condition) = &*self.release;
            let mut released = lock.lock().expect("test gate lock");
            while !*released {
                released = condition.wait(released).expect("test gate wait");
            }
            drop(released);
            self.inner.synthesize(request, cancel)
        }
    }

    #[test]
    fn speech_is_synthesized_and_played() {
        let (events, receiver) = mpsc::channel();
        let output = Arc::new(MockAudioOutput::default());
        let queue = SpeechQueue::start(
            Arc::new(MockTtsProvider::default()),
            output.clone(),
            None,
            2,
            events,
            PipelineMetrics::default(),
        )
        .unwrap();
        queue
            .speak(TtsRequest::new(
                42,
                "Bonjour".to_string(),
                Language::French,
            ))
            .unwrap();
        queue.shutdown();
        assert_eq!(output.played().len(), 1);
        let events: Vec<_> = receiver.try_iter().collect();
        assert!(events.iter().any(|event| matches!(
            event,
            VoiceEvent::Output(AudioOutputEvent::PlaybackFinished { request_id: 42, .. })
        )));
    }

    #[test]
    fn interruption_invalidates_queued_work() {
        let (events, _) = mpsc::channel();
        let output = Arc::new(MockAudioOutput::default());
        let started = Arc::new(AtomicBool::new(false));
        let release = Arc::new((Mutex::new(false), Condvar::new()));
        let queue = SpeechQueue::start(
            Arc::new(BlockingTts {
                inner: MockTtsProvider::default(),
                started: started.clone(),
                release: release.clone(),
            }),
            output.clone(),
            None,
            4,
            events,
            PipelineMetrics::default(),
        )
        .unwrap();
        let mut first = TtsRequest::new(1, "first".to_string(), Language::English);
        first.interrupt_previous = false;
        queue.speak(first).unwrap();
        let deadline = Instant::now() + Duration::from_secs(1);
        while !started.load(Ordering::Acquire) {
            assert!(Instant::now() < deadline, "TTS worker did not start");
            thread::yield_now();
        }
        for id in 2..=3 {
            let mut request = TtsRequest::new(id, "queued".to_string(), Language::English);
            request.interrupt_previous = false;
            queue.speak(request).unwrap();
        }
        queue.speak(TtsRequest::new(
            4,
            "nouveau".to_string(),
            Language::French,
        ))
        .unwrap();
        let (lock, condition) = &*release;
        *lock.lock().expect("test gate lock") = true;
        condition.notify_all();
        queue.shutdown();
        let played = output.played();
        assert_eq!(played.len(), 1);
        assert_eq!(played[0].duration_ms(), 245);
    }

    #[test]
    fn full_speech_queue_applies_backpressure() {
        let (events, _) = mpsc::channel();
        let output = Arc::new(MockAudioOutput::default());
        let started = Arc::new(AtomicBool::new(false));
        let release = Arc::new((Mutex::new(false), Condvar::new()));
        let queue = Arc::new(
            SpeechQueue::start(
                Arc::new(BlockingTts {
                    inner: MockTtsProvider::default(),
                    started: started.clone(),
                    release: release.clone(),
                }),
                output.clone(),
                None,
                1,
                events,
                PipelineMetrics::default(),
            )
            .unwrap(),
        );
        for id in 1..=2 {
            let mut request = TtsRequest::new(id, "speech".to_string(), Language::English);
            request.interrupt_previous = false;
            queue.speak(request).unwrap();
            if id == 1 {
                let deadline = Instant::now() + Duration::from_secs(1);
                while !started.load(Ordering::Acquire) {
                    assert!(Instant::now() < deadline, "TTS worker did not start");
                    thread::yield_now();
                }
            }
        }
        let third_finished = Arc::new(AtomicBool::new(false));
        let sender = Arc::clone(&queue);
        let finished = Arc::clone(&third_finished);
        let handle = thread::spawn(move || {
            let mut request = TtsRequest::new(3, "third".to_string(), Language::English);
            request.interrupt_previous = false;
            sender.speak(request).unwrap();
            finished.store(true, Ordering::Release);
        });
        thread::sleep(Duration::from_millis(20));
        assert!(!third_finished.load(Ordering::Acquire));
        let (lock, condition) = &*release;
        *lock.lock().expect("test gate lock") = true;
        condition.notify_all();
        handle.join().unwrap();
        queue.shutdown();
        assert!(third_finished.load(Ordering::Acquire));
        assert_eq!(output.played().len(), 3);
    }

    #[test]
    fn interrupt_reports_when_cancellation_acknowledgement_exceeds_bound() {
        let (events, _) = mpsc::channel();
        let started = Arc::new(AtomicBool::new(false));
        let release = Arc::new((Mutex::new(false), Condvar::new()));
        let queue = SpeechQueue::start(
            Arc::new(MockTtsProvider::default()),
            Arc::new(GatedOutput {
                started: Arc::clone(&started),
                release: Arc::clone(&release),
            }),
            None,
            2,
            events,
            PipelineMetrics::default(),
        )
        .unwrap();
        let release_on_drop = ReleaseGateOnDrop {
            release: Arc::clone(&release),
        };
        let mut request = TtsRequest::new(1, "speech".to_string(), Language::English);
        request.interrupt_previous = false;
        queue.speak(request).unwrap();
        let deadline = Instant::now() + Duration::from_secs(1);
        while !started.load(Ordering::Acquire) {
            assert!(Instant::now() < deadline, "playback did not start");
            thread::yield_now();
        }
        let timeout = Duration::from_millis(20);
        let interrupted = Instant::now();
        assert!(matches!(
            queue.interrupt(timeout),
            Err(VoiceError::Timeout(_))
        ));
        assert!(
            interrupted.elapsed() >= timeout.saturating_sub(Duration::from_millis(5)),
            "interrupt returned before the timeout minus timer tolerance"
        );
        release_on_drop.release();
        queue.shutdown();
    }
}
