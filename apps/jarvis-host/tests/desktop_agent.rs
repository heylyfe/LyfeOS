use jarvis_core::model::mock::{ScriptedProvider, ScriptedProviderHandle};
use jarvis_core::model::{ModelRole, ModelSpec};
use jarvis_core::{CancelToken, CoreError, Result as CoreResult};
use jarvis_host::{
    run_host, DesktopAgentPort, DesktopTask, FakeAudioInput, FixedActivity, HostControl,
    HostCoreAdapter, HostRenderer, NoopHotkey, VoiceHost,
};
use jarvis_pill::{PillConfig, PillFrame, PillState};
use lyfe_voice::asr::MockAsrProvider;
use lyfe_voice::contract::{Language, Transcription, VoiceInputEvent, VOICE_CONTRACT_VERSION};
use lyfe_voice::core::{CoreAdapter, CoreDirective};
use lyfe_voice::io::{AudioDeviceInfo, AudioInput, NullAudioOutput};
use lyfe_voice::pipeline::{CaptureMode, PipelineConfig};
use lyfe_voice::tts::{MockTtsProvider, TtsCapabilities, TtsProvider};
use lyfe_voice::wake_word::DisabledWakeWord;
use lyfe_voice::{AudioData, CancellationToken, TtsRequest, VoiceError, VoiceResult};
use notifications_core::{FixedPresence, SystemPresence};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Default)]
struct FakeState {
    calls: Vec<String>,
    status: Option<DesktopTask>,
}

#[derive(Default)]
struct FakePort {
    state: Mutex<FakeState>,
    cancel_on_run: bool,
    fail_stop: bool,
    echo_down: AtomicBool,
}

impl FakePort {
    fn calls(&self) -> Vec<String> {
        self.state.lock().unwrap().calls.clone()
    }

    fn run_count(&self) -> usize {
        self.state
            .lock()
            .unwrap()
            .calls
            .iter()
            .filter(|call| call.starts_with("run:"))
            .count()
    }

    fn finish(&self) {
        let mut state = self.state.lock().unwrap();
        let mut task = state.status.clone().unwrap();
        task.state = "done".into();
        task.outcome = Some("completed".into());
        state.status = Some(task);
    }
}

impl DesktopAgentPort for FakePort {
    fn run_task(&self, task: &str, cancel: &CancelToken) -> CoreResult<DesktopTask> {
        cancel.check()?;
        let accepted = DesktopTask {
            id: 41,
            title: task.into(),
            state: "running".into(),
            outcome: None,
            notes: Vec::new(),
        };
        let mut state = self.state.lock().unwrap();
        state.calls.push(format!("run:{task}"));
        state.status = Some(accepted.clone());
        drop(state);
        if self.cancel_on_run {
            cancel.cancel();
        }
        Ok(accepted)
    }

    fn task_status(&self, id: u64, cancel: &CancelToken) -> CoreResult<DesktopTask> {
        cancel.check()?;
        if self.echo_down.load(Ordering::SeqCst) {
            return Err(CoreError::ToolFailed("Desktop Agent is not running".into()));
        }
        let state = self.state.lock().unwrap();
        state
            .status
            .clone()
            .filter(|task| task.id == id)
            .ok_or_else(|| CoreError::ToolFailed("unknown task: not started in this app session".into()))
    }

    fn stop(&self, cancel: &CancelToken) -> CoreResult<()> {
        cancel.check()?;
        let mut state = self.state.lock().unwrap();
        state.calls.push("stop".into());
        if self.echo_down.load(Ordering::SeqCst) {
            return Err(CoreError::ToolFailed("Desktop Agent is not running".into()));
        }
        if self.fail_stop {
            return Err(CoreError::ToolFailed("fake stop failed".into()));
        }
        if let Some(task) = state.status.as_mut() {
            task.state = "stopped".into();
            task.outcome = Some("stopped".into());
        }
        Ok(())
    }

    fn is_synthetic(&self) -> bool {
        true
    }
}

fn transcription(id: u64, text: &str) -> VoiceInputEvent {
    let mut transcription =
        Transcription::new(id, text.into(), Language::English, "fake-voice".into());
    transcription.is_final = true;
    transcription.detected_language = Some(Language::English);
    VoiceInputEvent::TranscriptionFinal {
        contract_version: VOICE_CONTRACT_VERSION.into(),
        transcription,
    }
}

fn directive_text(directive: CoreDirective) -> String {
    match directive {
        CoreDirective::Speak(request) => request.text,
        CoreDirective::None => String::new(),
        CoreDirective::CancelSpeech { reason } => reason,
    }
}

fn handle(adapter: &HostCoreAdapter, id: u64, text: &str) -> String {
    directive_text(
        adapter
            .handle_event(&transcription(id, text), &CancellationToken::new())
            .unwrap(),
    )
}

fn model_spec() -> ModelSpec {
    ModelSpec {
        id: "primary".into(),
        role: ModelRole::Core,
        estimated_resident_bytes: 1,
        estimated_dedicated_vram_bytes: 0,
        estimated_shared_vram_bytes: 0,
        context_tokens: 4096,
    }
}

fn until(what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(Instant::now() < deadline, "waited too long for: {what}");
        thread::sleep(Duration::from_millis(5));
    }
}

fn response(text: &str) -> String {
    serde_json::json!({ "type": "response", "text": text }).to_string()
}

fn desktop_agent_call(task: &str) -> String {
    serde_json::json!({
        "type": "tool_call",
        "tool": "desktop_agent",
        "arguments": { "task": task }
    })
    .to_string()
}

fn adapter_with_model(
    port: Arc<FakePort>,
    responses: Vec<String>,
) -> (HostCoreAdapter, ScriptedProviderHandle) {
    let (provider, model) = ScriptedProvider::new(responses);
    let mut adapter = HostCoreAdapter::with_desktop_agent(port).unwrap();
    adapter
        .attach_model(model_spec(), Box::new(provider), Language::English)
        .unwrap();
    adapter.rest_model(false);
    until("the model warm-up", || model.complete_count() >= 1);
    (adapter, model)
}

struct RecordingTts {
    seen: Arc<Mutex<Vec<String>>>,
    inner: MockTtsProvider,
}

impl TtsProvider for RecordingTts {
    fn name(&self) -> &str {
        self.inner.name()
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
        self.seen.lock().unwrap().push(request.text.clone());
        self.inner.synthesize(request, cancel)
    }
}

fn start_confirmed_task(adapter: &HostCoreAdapter) {
    let prompt = handle(adapter, 1, "Echo, open my inbox");
    assert!(prompt.contains("Confirmation required"), "{prompt}");
    let response = handle(adapter, 2, "confirm");
    assert!(response.contains("accepted"), "{response}");
}

#[test]
fn voice_command_requires_core_confirmation_before_starting() {
    let port = Arc::new(FakePort::default());
    let adapter = HostCoreAdapter::with_desktop_agent(port.clone()).unwrap();
    let prompt = handle(&adapter, 1, "Echo, open my inbox");
    assert!(prompt.contains("Confirmation required"), "{prompt}");
    assert!(prompt.contains("open my inbox"), "{prompt}");
    assert_eq!(port.run_count(), 0);
    assert!(adapter.pending_confirmation_id().unwrap().is_some());

    let response = handle(&adapter, 2, "confirm");
    assert!(response.contains("accepted"), "{response}");
    assert!(response.contains("asynchronous"), "{response}");
    assert_eq!(port.calls(), vec!["run:open my inbox"]);
    assert!(adapter.pending_confirmation_id().unwrap().is_none());
}

#[test]
fn screen_request_uses_the_attached_desktop_agent() {
    let port = Arc::new(FakePort::default());
    let adapter = HostCoreAdapter::with_desktop_agent(port.clone()).unwrap();
    let prompt = handle(&adapter, 1, "click the Help button");
    assert!(prompt.contains("Confirmation required"), "{prompt}");
    assert!(prompt.contains("click the Help button"), "{prompt}");
    assert_eq!(port.run_count(), 0);
    let response = handle(&adapter, 2, "confirm");
    assert!(response.contains("accepted"), "{response}");
    assert_eq!(port.calls(), vec!["run:click the Help button"]);
    assert!(adapter.pending_confirmation_id().unwrap().is_none());
}

#[test]
fn clear_screen_requests_go_to_core_instead_of_name_hint() {
    for (text, task) in [
        ("type hello in search", "type hello in search"),
        ("can you open notepad?", "can you open notepad?"),
        ("open notepad", "open notepad"),
    ] {
        let port = Arc::new(FakePort::default());
        let adapter = HostCoreAdapter::with_desktop_agent(port.clone()).unwrap();
        let prompt = handle(&adapter, 1, text);
        assert!(prompt.contains("Confirmation required"), "{text}: {prompt}");
        assert!(!prompt.contains("Say Echo first"), "{text}: {prompt}");
        let response = handle(&adapter, 2, "confirm");
        assert!(response.contains("accepted"), "{text}: {response}");
        let calls = port.calls();
        if text == "can you open notepad?" {
            assert_eq!(calls.len(), 1, "{text}: {calls:?}");
            assert!(calls[0].contains("open notepad"), "{text}: {calls:?}");
        } else {
            assert_eq!(calls, vec![format!("run:{task}")], "{text}");
        }
    }
}

#[test]
fn a_task_lost_by_an_echo_restart_is_stopped_instead_of_blocking() {
    let port = Arc::new(FakePort::default());
    let adapter = HostCoreAdapter::with_desktop_agent(port.clone()).unwrap();
    start_confirmed_task(&adapter);
    // Echo restarted; its new session no longer knows the running task.
    port.state.lock().unwrap().status = None;
    let status = adapter.poll_desktop_task().unwrap().unwrap();
    assert_eq!(status.state, "stopped");
    assert!(
        status
            .notes
            .iter()
            .any(|note| note.contains("Echo session ended")),
        "{status:?}"
    );
    assert!(!port.calls().iter().any(|call| call == "stop"));
    // The next screen request is accepted instead of blocked as busy.
    let prompt = handle(&adapter, 3, "Echo, open my inbox");
    assert!(prompt.contains("Confirmation required"), "{prompt}");
    let response = handle(&adapter, 4, "confirm");
    assert!(response.contains("accepted"), "{response}");
    assert_eq!(port.run_count(), 2);
}

#[test]
fn a_task_is_cleared_when_echo_is_not_running() {
    let port = Arc::new(FakePort::default());
    let adapter = HostCoreAdapter::with_desktop_agent(port.clone()).unwrap();
    start_confirmed_task(&adapter);
    port.echo_down.store(true, Ordering::SeqCst);
    let status = adapter.poll_desktop_task().unwrap().unwrap();
    assert_eq!(status.state, "stopped");
    assert!(
        status
            .notes
            .iter()
            .any(|note| note.contains("Echo session ended")),
        "{status:?}"
    );
    let prompt = handle(&adapter, 3, "Echo, open my inbox");
    assert!(prompt.contains("Confirmation required"), "{prompt}");
    let response = handle(&adapter, 4, "confirm");
    assert!(response.contains("accepted"), "{response}");
    assert_eq!(port.run_count(), 2);
}

#[test]
fn cancel_still_clears_the_task_and_pending_when_echo_is_down() {
    let port = Arc::new(FakePort::default());
    let adapter = HostCoreAdapter::with_desktop_agent(port.clone()).unwrap();
    start_confirmed_task(&adapter);
    port.echo_down.store(true, Ordering::SeqCst);
    let response = handle(&adapter, 3, "cancel");
    assert!(response.contains("stopped"), "{response}");
    assert!(adapter.poll_desktop_task().unwrap().unwrap().state == "stopped");
}

#[test]
fn voice_cancel_stops_the_active_task() {
    let port = Arc::new(FakePort::default());
    let adapter = HostCoreAdapter::with_desktop_agent(port.clone()).unwrap();
    start_confirmed_task(&adapter);
    let response = handle(&adapter, 3, "cancel");
    assert!(response.contains("stopped"), "{response}");
    assert!(port.calls().iter().any(|call| call == "stop"));
    let status = adapter.poll_desktop_task().unwrap().unwrap();
    assert_eq!(status.state, "stopped");
}

#[test]
fn a_task_that_waits_for_continue_can_still_be_stopped_or_go_on() {
    let port = Arc::new(FakePort::default());
    let adapter = HostCoreAdapter::with_desktop_agent(port.clone()).unwrap();
    start_confirmed_task(&adapter);
    let set = |state: &str| {
        port.state.lock().unwrap().status.as_mut().unwrap().state = state.into();
        adapter.poll_desktop_task().unwrap().unwrap().state
    };
    assert_eq!(set("paused"), "paused");
    // The person pressed Continue on Echo's pill.
    assert_eq!(set("running"), "running");
    assert_eq!(set("paused"), "paused");
    assert!(handle(&adapter, 3, "cancel").contains("stopped"));
    assert!(port.calls().iter().any(|call| call == "stop"));
}

#[test]
fn bare_confirmation_words_with_nothing_pending_get_a_plain_reply() {
    let port = Arc::new(FakePort::default());
    let adapter = HostCoreAdapter::with_desktop_agent(port.clone()).unwrap();
    for word in ["yes", "no", "confirm", "deny", "Yes.", "DENY"] {
        let response = handle(&adapter, 1, word);
        assert!(response.contains("nothing waiting for confirmation"), "{word}: {response}");
        assert_eq!(port.run_count(), 0, "{word}");
        assert!(adapter.pending_confirmation_id().unwrap().is_none(), "{word}");
    }
}

#[test]
fn a_second_confirmation_after_one_was_used_gets_a_plain_reply() {
    let port = Arc::new(FakePort::default());
    let adapter = HostCoreAdapter::with_desktop_agent(port.clone()).unwrap();
    let prompt = handle(&adapter, 1, "Echo, open my inbox");
    assert!(prompt.contains("Confirmation required"), "{prompt}");
    let first = handle(&adapter, 2, "confirm");
    assert!(first.contains("accepted"), "{first}");
    let second = handle(&adapter, 3, "confirm");
    assert!(second.contains("nothing waiting for confirmation"), "{second}");
    assert_eq!(port.run_count(), 1);
}

#[test]
fn voice_cancel_drops_a_pending_confirmation() {
    let port = Arc::new(FakePort::default());
    let adapter = HostCoreAdapter::with_desktop_agent(port.clone()).unwrap();
    for word in ["stop", "Cancel."] {
        let prompt = handle(&adapter, 1, "Echo, open my inbox");
        assert!(prompt.contains("Confirmation required"), "{prompt}");
        let response = handle(&adapter, 2, word);
        assert!(response.contains("denied"), "{response}");
        assert!(adapter.pending_confirmation_id().unwrap().is_none());
    }
    let late = handle(&adapter, 3, "confirm");
    assert!(late.contains("nothing waiting for confirmation"), "{late}");
    assert_eq!(port.run_count(), 0);
}

#[test]
fn voice_cancellation_event_stops_the_active_task() {
    let port = Arc::new(FakePort::default());
    let adapter = HostCoreAdapter::with_desktop_agent(port.clone()).unwrap();
    start_confirmed_task(&adapter);
    let directive = adapter
        .handle_event(
            &VoiceInputEvent::Cancelled {
                contract_version: VOICE_CONTRACT_VERSION.into(),
                segment_id: Some(3),
                reason: "fake barge-in".into(),
            },
            &CancellationToken::new(),
        )
        .unwrap();
    assert_eq!(directive, CoreDirective::None);
    assert!(port.calls().iter().any(|call| call == "stop"));
}

#[test]
fn cancellation_immediately_after_acceptance_still_requests_stop() {
    let port = Arc::new(FakePort {
        cancel_on_run: true,
        ..FakePort::default()
    });
    let adapter = HostCoreAdapter::with_desktop_agent(port.clone()).unwrap();
    let prompt = handle(&adapter, 1, "Echo, open my inbox");
    assert!(prompt.contains("Confirmation required"), "{prompt}");
    let _ = adapter.handle_event(&transcription(2, "confirm"), &CancellationToken::new());
    assert!(port.calls().iter().any(|call| call == "stop"));
}

#[test]
fn stop_failure_is_returned_to_the_voice_caller() {
    let port = Arc::new(FakePort {
        fail_stop: true,
        ..FakePort::default()
    });
    let adapter = HostCoreAdapter::with_desktop_agent(port.clone()).unwrap();
    start_confirmed_task(&adapter);
    let error = adapter
        .handle_event(&transcription(3, "cancel"), &CancellationToken::new())
        .unwrap_err();
    assert!(error.to_string().contains("fake stop failed"), "{error}");
}

#[test]
fn a_second_voice_task_is_refused_while_one_is_acting() {
    let port = Arc::new(FakePort::default());
    let adapter = HostCoreAdapter::with_desktop_agent(port.clone()).unwrap();
    start_confirmed_task(&adapter);
    let error = adapter
        .handle_event(
            &transcription(3, "Echo, open my calendar"),
            &CancellationToken::new(),
        )
        .unwrap_err();
    assert!(error.to_string().contains("already acting"), "{error}");
    assert_eq!(port.run_count(), 1);
}

struct HoldInput;

impl AudioInput for HoldInput {
    fn name(&self) -> &str {
        "fake-hold-input"
    }

    fn list_devices(&self) -> VoiceResult<Vec<AudioDeviceInfo>> {
        Ok(Vec::new())
    }

    fn capture(
        &self,
        _device_id: Option<&str>,
        _target_sample_rate: u32,
        cancel: &CancellationToken,
        _on_audio: &mut dyn FnMut(AudioData) -> VoiceResult<()>,
    ) -> VoiceResult<()> {
        while !cancel.is_cancelled() {
            thread::sleep(Duration::from_millis(5));
        }
        Err(VoiceError::Cancelled)
    }
}

#[derive(Default)]
struct TestRenderer {
    frames: Vec<PillFrame>,
}

impl HostRenderer for TestRenderer {
    fn show(&mut self, frame: &PillFrame) -> Result<(), String> {
        self.frames.push(frame.clone());
        Ok(())
    }

    fn hide(&mut self) -> Result<(), String> {
        Ok(())
    }
}

#[test]
fn host_pill_shows_thinking_acting_then_done() {
    let port = Arc::new(FakePort::default());
    let core = Arc::new(HostCoreAdapter::with_desktop_agent(port.clone()).unwrap());
    let config = PipelineConfig {
        capture_mode: CaptureMode::PushToTalk,
        language: Language::English,
        barge_in: false,
        ..PipelineConfig::default()
    };
    let host = VoiceHost::with_core(
        config,
        Arc::new(HoldInput),
        Arc::new(MockAsrProvider::new("unused", Language::English)),
        core,
        Arc::new(MockTtsProvider::default()),
        Arc::new(NullAudioOutput),
        Box::new(DisabledWakeWord),
    )
    .unwrap();
    let (sender, controls) = std::sync::mpsc::channel();
    let worker = thread::spawn(move || {
        let mut renderer = TestRenderer::default();
        let mut activity = FixedActivity::new(notifications_core::PolicyState::Normal);
        let presence = FixedPresence(SystemPresence::Available);
        let mut hotkey = NoopHotkey;
        let result = run_host(
            host,
            &mut renderer,
            &mut activity,
            &presence,
            &mut hotkey,
            PillConfig {
                reduced_motion: true,
                ..PillConfig::default()
            },
            controls,
            false,
        );
        (result, renderer)
    });
    sender.send(HostControl::SetPushToTalk(true)).unwrap();
    thread::sleep(Duration::from_millis(60));
    sender.send(HostControl::SetPushToTalk(false)).unwrap();
    thread::sleep(Duration::from_millis(60));
    sender
        .send(HostControl::SubmitText("Echo, open my inbox".into()))
        .unwrap();
    thread::sleep(Duration::from_millis(150));
    sender
        .send(HostControl::SubmitText("confirm".into()))
        .unwrap();
    thread::sleep(Duration::from_millis(650));
    assert_eq!(port.run_count(), 1);
    port.finish();
    thread::sleep(Duration::from_millis(400));
    sender.send(HostControl::Quit).unwrap();
    let (result, renderer) = worker.join().unwrap();
    result.unwrap();

    let states: Vec<PillState> = renderer.frames.iter().map(|frame| frame.state).collect();
    let thinking = states
        .iter()
        .position(|state| *state == PillState::Thinking);
    let acting = states.iter().position(|state| *state == PillState::Acting);
    let done_after_acting = acting.and_then(|acting| {
        states
            .iter()
            .enumerate()
            .skip(acting + 1)
            .find(|(_, state)| **state == PillState::Done)
            .map(|(index, _)| index)
    });
    assert!(thinking.is_some(), "{states:?}");
    assert!(acting.is_some(), "{states:?}");
    assert!(done_after_acting.is_some(), "{states:?}");
    assert!(thinking.unwrap() < acting.unwrap(), "{states:?}");
}

#[test]
fn first_typed_question_after_restart_never_starts_desktop_confirmation() {
    let port = Arc::new(FakePort::default());
    let leaked = "Read the input text and extract any relevant information or perform a task as requested. The user said 'Language: en\\nInput:\\nIn six times...'";
    let (adapter, model) = adapter_with_model(
        port.clone(),
        vec![
            response("Ready."),
            desktop_agent_call(leaked),
            response("Paris."),
        ],
    );
    let adapter = Arc::new(adapter);
    let spoken = Arc::new(Mutex::new(Vec::new()));
    let tts = Arc::new(RecordingTts {
        seen: spoken.clone(),
        inner: MockTtsProvider::default(),
    });
    let host = VoiceHost::with_core(
        PipelineConfig::default(),
        Arc::new(FakeAudioInput::new(Vec::new(), Duration::ZERO)),
        Arc::new(MockAsrProvider::new("unused", Language::English)),
        adapter.clone(),
        tts,
        Arc::new(NullAudioOutput),
        Box::new(DisabledWakeWord),
    )
    .unwrap();

    host.submit_text("What is the capital of France?", Language::English)
        .unwrap();
    until("the typed answer", || !spoken.lock().unwrap().is_empty());
    let said = spoken.lock().unwrap().join("\n");

    assert!(said.contains("Paris."), "{said}");
    assert!(!said.contains("Confirmation required"), "{said}");
    assert!(!said.contains("Read the input text"), "{said}");
    assert!(!said.contains("Language: en"), "{said}");
    assert!(adapter.pending_confirmation_id().unwrap().is_none());
    assert!(port.calls().is_empty(), "{:?}", port.calls());
    assert_eq!(model.complete_count(), 3);
}

#[test]
fn plain_question_while_confirmation_pending_clears_it() {
    for source in ["fake-voice", "text-input"] {
        let port = Arc::new(FakePort::default());
        let (adapter, model) = adapter_with_model(
            port.clone(),
            vec![response("Ready."), response("Paris.")],
        );
        let prompt = handle(&adapter, 1, "Echo, open my inbox");
        assert!(prompt.contains("Confirmation required"), "{source}: {prompt}");
        assert!(adapter.pending_confirmation_id().unwrap().is_some());

        let mut said = Transcription::new(
            2,
            "What is the capital of France?".into(),
            Language::English,
            source.into(),
        );
        said.is_final = true;
        said.detected_language = Some(Language::English);
        let event = VoiceInputEvent::TranscriptionFinal {
            contract_version: VOICE_CONTRACT_VERSION.into(),
            transcription: said,
        };
        let answer = directive_text(
            adapter
                .handle_event(&event, &CancellationToken::new())
                .unwrap(),
        );
        assert_eq!(answer, "Paris.", "{source}");
        assert!(adapter.pending_confirmation_id().unwrap().is_none(), "{source}");
        assert!(port.calls().is_empty(), "{source}: {:?}", port.calls());
        assert_eq!(model.complete_count(), 2, "{source}");
    }
}

#[test]
fn yes_and_deny_still_work_with_a_real_confirmation_pending() {
    for (answer, expected, runs) in [("yes", "accepted", 1), ("no", "denied", 0)] {
        let port = Arc::new(FakePort::default());
        let adapter = HostCoreAdapter::with_desktop_agent(port.clone()).unwrap();
        let prompt = handle(&adapter, 1, "Echo, open my inbox");
        assert!(prompt.contains("Confirmation required"), "{answer}: {prompt}");
        assert!(adapter.pending_confirmation_id().unwrap().is_some());

        let reply = handle(&adapter, 2, answer);
        assert!(reply.contains(expected), "{answer}: {reply}");
        assert!(adapter.pending_confirmation_id().unwrap().is_none(), "{answer}");
        assert_eq!(port.run_count(), runs, "{answer}: {:?}", port.calls());
    }
}
