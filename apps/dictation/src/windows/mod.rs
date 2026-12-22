#![allow(unsafe_code)]
#![cfg_attr(not(feature = "native-audio"), allow(dead_code, unused_imports))]

mod overlay;
mod target;

use crate::config::{
    ensure_no_settings_conflicts, parse_hotkey, parse_language, select_model, DEFAULT_HOTKEY,
};
use crate::session::{capture_audio, transcribe_recording, CaptureOutcome};
use crate::transcript::TranscriptOutcome;
use lyfe_voice::audio::CancellationToken;
use lyfe_voice::core_contract::{Language, WorkerProcessConfig};
use lyfe_voice::io::AudioInput;
use overlay::Overlay;
use settings::PushToTalkHotkey;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use target::{Automation, TargetSnapshot};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL,
    MOD_NOREPEAT, MOD_SHIFT, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE, WM_HOTKEY, WM_QUIT,
};

const DICTATION_HOTKEY_ID: i32 = 0x4449;
const CANCEL_HOTKEY_ID: i32 = 0x4443;
const WORKER_TIMEOUT: Duration = Duration::from_secs(120);
const STATUS_HOLD: Duration = Duration::from_secs(4);

pub fn run() -> Result<(), String> {
    let Some(options) = parse_options()? else {
        print_usage();
        return Ok(());
    };
    if !options.enabled {
        print_usage();
        return Ok(());
    }
    let hotkey = parse_hotkey(&options.hotkey)?;
    ensure_no_settings_conflicts(hotkey, options.settings.clone())?;
    let language = parse_language(&options.language)?;
    let worker = worker_config(&options, language)?;
    #[cfg(not(feature = "native-audio"))]
    {
        let _ = (worker, language, hotkey);
        Err("live dictation requires rebuilding with --features native-audio".into())
    }
    #[cfg(feature = "native-audio")]
    run_windows(options, hotkey, language, worker)
}

#[cfg(feature = "native-audio")]
fn run_windows(
    options: Options,
    hotkey: PushToTalkHotkey,
    language: Language,
    worker: WorkerProcessConfig,
) -> Result<(), String> {
    use lyfe_voice::cpal_io::CpalAudioInput;

    let input: Arc<dyn AudioInput> = Arc::new(CpalAudioInput);
    let mut runtime = WindowsRuntime::new(hotkey)?;
    println!(
        "Dictation ready: hold {} ({}), release to transcribe, Esc to cancel.",
        runtime.hotkey.label(),
        language.as_str()
    );
    run_loop(&mut runtime, input, options.input_device, language, worker)
}

#[cfg(feature = "native-audio")]
fn run_loop(
    runtime: &mut WindowsRuntime,
    input: Arc<dyn AudioInput>,
    device_id: Option<String>,
    language: Language,
    worker: WorkerProcessConfig,
) -> Result<(), String> {
    let (sender, events) = mpsc::channel::<WorkerEvent>();
    let mut active: Option<ActiveSession> = None;
    let mut hide_at: Option<Instant> = None;
    let result = (|| -> Result<(), String> {
        loop {
            for event in runtime.pump()? {
                match event {
                    RuntimeEvent::Pressed => {
                        if active.is_none() {
                            hide_at = None;
                            begin_session(
                                runtime,
                                &mut active,
                                &sender,
                                &input,
                                device_id.as_deref(),
                                language,
                                &worker,
                                &mut hide_at,
                            )?;
                        }
                    }
                    RuntimeEvent::Released => {
                        if let Some(session) = active.as_mut() {
                            if matches!(session.phase, Phase::Starting | Phase::Capturing) {
                                let mic_on = session.phase == Phase::Capturing;
                                session.stop_capture.cancel();
                                session.phase = Phase::Stopping;
                                let message = if mic_on {
                                    "MIC ON — stopping after release…"
                                } else {
                                    "Microphone stopping after release…"
                                };
                                runtime.show(message, mic_on)?;
                            }
                        }
                    }
                    RuntimeEvent::Cancel => {
                        let cancellation = if let Some(session) = active.as_mut() {
                            session.cancel.cancel();
                            session.stop_capture.cancel();
                            session.pending = None;
                            let worker_none = session.worker.is_none();
                            let mic_on = matches!(
                                session.phase,
                                Phase::Starting | Phase::Capturing | Phase::Stopping
                            );
                            Some((worker_none, mic_on))
                        } else {
                            None
                        };
                        if let Some((worker_none, mic_on)) = cancellation {
                            if worker_none {
                                active = None;
                                runtime.set_cancel_active(false)?;
                                runtime.hide();
                            } else {
                                if let Some(session) = active.as_mut() {
                                    session.phase = Phase::Cancelling;
                                }
                                let message = if mic_on {
                                    "Cancelling — stopping microphone and worker…"
                                } else {
                                    "Cancelling — stopping worker…"
                                };
                                runtime.show(message, mic_on)?;
                            }
                        } else {
                            runtime.hide();
                            hide_at = None;
                        }
                    }
                    RuntimeEvent::Quit => return Ok(()),
                }
            }

            if let Some(session) = active.as_mut() {
                if session.phase == Phase::AwaitingKeys && !runtime.modifiers_down() {
                    let session = active.take().expect("active session present");
                    runtime.set_cancel_active(false)?;
                    finish_insertion(runtime, session, &mut hide_at)?;
                }
            }

            match events.recv_timeout(Duration::from_millis(15)) {
                Ok(WorkerEvent::MicActive) => {
                    if let Some(session) = active.as_mut() {
                        if session.phase == Phase::Starting && !session.cancel.is_cancelled() {
                            session.phase = Phase::Capturing;
                            runtime
                                .show("MIC ON — speak now · release to type · Esc cancels", true)?;
                        }
                    }
                }
                Ok(WorkerEvent::Transcribing) => {
                    if let Some(session) = active.as_mut() {
                        if !session.cancel.is_cancelled() {
                            session.phase = Phase::Transcribing;
                            runtime.show("Mic off — transcribing locally · Esc cancels", false)?;
                        }
                    }
                }
                Ok(WorkerEvent::Finished(outcome)) => {
                    if let Some(session) = active.take() {
                        runtime.set_cancel_active(false)?;
                        finish_session(runtime, &mut active, session, outcome, &mut hide_at)?;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("dictation worker channel disconnected".into())
                }
            }

            if let Some(deadline) = hide_at {
                if active.is_none() && Instant::now() >= deadline {
                    runtime.hide();
                    hide_at = None;
                }
            }
        }
    })();

    drop(active.take());
    let _ = runtime.set_cancel_active(false);
    runtime.hide();
    result
}

#[cfg(feature = "native-audio")]
#[allow(clippy::too_many_arguments)]
fn begin_session(
    runtime: &mut WindowsRuntime,
    active: &mut Option<ActiveSession>,
    sender: &mpsc::Sender<WorkerEvent>,
    input: &Arc<dyn AudioInput>,
    device_id: Option<&str>,
    language: Language,
    worker: &WorkerProcessConfig,
    hide_at: &mut Option<Instant>,
) -> Result<(), String> {
    let target = match runtime.capture_target() {
        Ok(target) => target,
        Err(error) => {
            show_temporary(
                runtime,
                hide_at,
                &format!("Dictation blocked: {error}"),
                false,
            )?;
            return Ok(());
        }
    };
    runtime.set_cancel_active(true)?;
    let cancel = CancellationToken::new();
    let stop_capture = CancellationToken::new();
    let thread_cancel = cancel.clone();
    let thread_stop = stop_capture.clone();
    let thread_input = Arc::clone(input);
    let thread_device = device_id.map(str::to_string);
    let thread_worker = worker.clone();
    let thread_sender = sender.clone();
    let spawned = thread::Builder::new()
        .name("dictation-session".into())
        .spawn(move || {
            let notifications = thread_sender.clone();
            let mut first_audio = move || {
                let _ = notifications.send(WorkerEvent::MicActive);
            };
            let captured = capture_audio(
                thread_input.as_ref(),
                thread_device.as_deref(),
                &thread_stop,
                &thread_cancel,
                &mut first_audio,
            );
            let outcome = match captured {
                Ok(CaptureOutcome::Recorded(recording)) => {
                    let _ = thread_sender.send(WorkerEvent::Transcribing);
                    transcribe_recording(&recording, language, thread_worker, &thread_cancel)
                }
                Ok(CaptureOutcome::Cancelled) => Ok(TranscriptOutcome::Cancelled),
                Err(error) => Err(error),
            };
            let _ = thread_sender.send(WorkerEvent::Finished(outcome));
        });
    match spawned {
        Ok(worker) => {
            *active = Some(ActiveSession {
                target,
                cancel,
                stop_capture,
                worker: Some(worker),
                phase: Phase::Starting,
                pending: None,
            });
            runtime.show("Starting microphone…", false)?;
            Ok(())
        }
        Err(error) => {
            let _ = runtime.set_cancel_active(false);
            show_temporary(
                runtime,
                hide_at,
                &format!("Cannot start dictation: {error}"),
                false,
            )
        }
    }
}

#[cfg(feature = "native-audio")]
fn finish_session(
    runtime: &mut WindowsRuntime,
    active: &mut Option<ActiveSession>,
    mut session: ActiveSession,
    outcome: Result<TranscriptOutcome, String>,
    hide_at: &mut Option<Instant>,
) -> Result<(), String> {
    if let Some(worker) = session.worker.take() {
        worker
            .join()
            .map_err(|_| "dictation worker panicked; nothing was typed".to_string())?;
    }
    if session.cancel.is_cancelled() || outcome == Ok(TranscriptOutcome::Cancelled) {
        runtime.hide();
        *hide_at = None;
        return Ok(());
    }
    match outcome {
        Ok(TranscriptOutcome::Text(text)) => {
            session.pending = Some(text);
            if runtime.modifiers_down() {
                session.phase = Phase::AwaitingKeys;
                runtime.set_cancel_active(true)?;
                *active = Some(session);
                runtime.show(
                    "Mic off — release Ctrl/Alt/Shift to insert · Esc cancels",
                    false,
                )?;
                Ok(())
            } else {
                finish_insertion(runtime, session, hide_at)
            }
        }
        Ok(TranscriptOutcome::Empty) => show_temporary(
            runtime,
            hide_at,
            "No speech heard; nothing was typed",
            false,
        ),
        Ok(TranscriptOutcome::Cancelled) => {
            runtime.hide();
            Ok(())
        }
        Err(error) => show_temporary(
            runtime,
            hide_at,
            &format!("Dictation failed: {error}"),
            false,
        ),
    }
}

#[cfg(feature = "native-audio")]
fn finish_insertion(
    runtime: &mut WindowsRuntime,
    session: ActiveSession,
    hide_at: &mut Option<Instant>,
) -> Result<(), String> {
    let text = session.pending.clone().unwrap_or_default();
    if text.is_empty() {
        return Err("dictation internal error: no pending transcript".into());
    }
    match runtime.insert_text(&session.target, &text) {
        Ok(()) => show_temporary(
            runtime,
            hide_at,
            "Dictation inserted; no Enter was sent",
            false,
        ),
        Err(error) => show_temporary(runtime, hide_at, &format!("Not inserted: {error}"), false),
    }
}

#[cfg(feature = "native-audio")]
fn show_temporary(
    runtime: &mut WindowsRuntime,
    hide_at: &mut Option<Instant>,
    text: &str,
    mic_on: bool,
) -> Result<(), String> {
    runtime.show(text, mic_on)?;
    *hide_at = Some(Instant::now() + STATUS_HOLD);
    Ok(())
}

#[cfg(feature = "native-audio")]
struct ActiveSession {
    target: TargetSnapshot,
    cancel: CancellationToken,
    stop_capture: CancellationToken,
    worker: Option<JoinHandle<()>>,
    phase: Phase,
    pending: Option<String>,
}

#[cfg(feature = "native-audio")]
impl Drop for ActiveSession {
    fn drop(&mut self) {
        self.cancel.cancel();
        self.stop_capture.cancel();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(feature = "native-audio")]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Starting,
    Capturing,
    Stopping,
    Transcribing,
    AwaitingKeys,
    Cancelling,
}

#[cfg(feature = "native-audio")]
enum WorkerEvent {
    MicActive,
    Transcribing,
    Finished(Result<TranscriptOutcome, String>),
}

struct WindowsRuntime {
    automation: Automation,
    overlay: Overlay,
    hotkey: PushToTalkHotkey,
    pressed: bool,
    cancel_active: bool,
}

#[derive(Clone, Copy)]
enum RuntimeEvent {
    Pressed,
    Released,
    Cancel,
    Quit,
}

impl WindowsRuntime {
    fn new(hotkey: PushToTalkHotkey) -> Result<Self, String> {
        let automation = Automation::new()?;
        let overlay = Overlay::new()?;
        let mut modifiers = MOD_NOREPEAT;
        if hotkey.alt {
            modifiers |= MOD_ALT;
        }
        if hotkey.control {
            modifiers |= MOD_CONTROL;
        }
        if hotkey.shift {
            modifiers |= MOD_SHIFT;
        }
        unsafe {
            RegisterHotKey(
                Some(overlay.hwnd()),
                DICTATION_HOTKEY_ID,
                modifiers,
                hotkey.virtual_key(),
            )
            .map_err(|error| {
                format!(
                    "cannot register dictation hotkey {}; another application may own it: {error}",
                    hotkey.label()
                )
            })?;
        }
        Ok(Self {
            automation,
            overlay,
            hotkey,
            pressed: false,
            cancel_active: false,
        })
    }

    fn pump(&mut self) -> Result<Vec<RuntimeEvent>, String> {
        let mut events = Vec::new();
        unsafe {
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_QUIT {
                    events.push(RuntimeEvent::Quit);
                }
                if message.message == WM_HOTKEY {
                    match message.wParam.0 as i32 {
                        DICTATION_HOTKEY_ID => {
                            if !self.pressed {
                                self.pressed = true;
                                events.push(RuntimeEvent::Pressed);
                            }
                        }
                        CANCEL_HOTKEY_ID => events.push(RuntimeEvent::Cancel),
                        _ => {}
                    }
                }
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        if self.pressed && !self.keys_down() {
            self.pressed = false;
            events.push(RuntimeEvent::Released);
        }
        Ok(events)
    }

    fn keys_down(&self) -> bool {
        if !key_down(self.hotkey.virtual_key()) {
            return false;
        }
        if self.hotkey.control && !key_down(VK_CONTROL.0 as u32) {
            return false;
        }
        if self.hotkey.alt && !key_down(VK_MENU.0 as u32) {
            return false;
        }
        if self.hotkey.shift && !key_down(VK_SHIFT.0 as u32) {
            return false;
        }
        true
    }

    fn modifiers_down(&self) -> bool {
        [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN]
            .into_iter()
            .any(|key| key_down(key.0 as u32))
    }

    fn set_cancel_active(&mut self, active: bool) -> Result<(), String> {
        if self.cancel_active == active {
            return Ok(());
        }
        unsafe {
            if active {
                RegisterHotKey(
                    Some(self.overlay.hwnd()),
                    CANCEL_HOTKEY_ID,
                    HOT_KEY_MODIFIERS(0),
                    0x1B,
                )
                .map_err(|error| format!("cannot register Esc to cancel dictation: {error}"))?;
            } else {
                let _ = UnregisterHotKey(Some(self.overlay.hwnd()), CANCEL_HOTKEY_ID);
            }
        }
        self.cancel_active = active;
        Ok(())
    }

    fn capture_target(&self) -> Result<TargetSnapshot, String> {
        self.automation.capture_target()
    }

    fn insert_text(&self, target: &TargetSnapshot, text: &str) -> Result<(), String> {
        self.automation.insert_text(target, text)
    }

    fn show(&mut self, text: &str, mic_on: bool) -> Result<(), String> {
        self.overlay.show(text, mic_on)
    }

    fn hide(&mut self) {
        self.overlay.hide();
    }
}

impl Drop for WindowsRuntime {
    fn drop(&mut self) {
        unsafe {
            let _ = UnregisterHotKey(Some(self.overlay.hwnd()), DICTATION_HOTKEY_ID);
            let _ = UnregisterHotKey(Some(self.overlay.hwnd()), CANCEL_HOTKEY_ID);
        }
    }
}

fn key_down(key: u32) -> bool {
    unsafe { GetAsyncKeyState(key as i32) < 0 }
}

struct Options {
    enabled: bool,
    hotkey: String,
    language: String,
    worker: Option<PathBuf>,
    model: Option<PathBuf>,
    french_model: Option<PathBuf>,
    vad: Option<PathBuf>,
    settings: Option<PathBuf>,
    input_device: Option<String>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            enabled: false,
            hotkey: DEFAULT_HOTKEY.into(),
            language: "en".into(),
            worker: None,
            model: None,
            french_model: None,
            vad: None,
            settings: None,
            input_device: None,
        }
    }
}

fn parse_options() -> Result<Option<Options>, String> {
    let mut options = Options::default();
    let mut args = std::env::args().skip(1);
    let mut any = false;
    while let Some(argument) = args.next() {
        any = true;
        let mut value = |name: &str| {
            args.next()
                .ok_or_else(|| format!("{name} requires a value"))
        };
        match argument.as_str() {
            "--enabled" => options.enabled = true,
            "--hotkey" => options.hotkey = value("--hotkey")?,
            "--language" => options.language = value("--language")?,
            "--tinyasr-worker" => options.worker = Some(PathBuf::from(value("--tinyasr-worker")?)),
            "--tinyasr-model" => options.model = Some(PathBuf::from(value("--tinyasr-model")?)),
            "--tinyasr-french-model" => {
                options.french_model = Some(PathBuf::from(value("--tinyasr-french-model")?))
            }
            "--tinyasr-vad" => options.vad = Some(PathBuf::from(value("--tinyasr-vad")?)),
            "--settings" => options.settings = Some(PathBuf::from(value("--settings")?)),
            "--input-device" => options.input_device = Some(value("--input-device")?),
            "--help" | "-h" => return Ok(None),
            _ => return Err(format!("unknown argument {argument:?}\n{}", usage())),
        }
    }
    Ok(any.then_some(options))
}

fn worker_config(options: &Options, language: Language) -> Result<WorkerProcessConfig, String> {
    let (worker, model, french_model, vad) = match (
        &options.worker,
        &options.model,
        &options.french_model,
        &options.vad,
    ) {
        (Some(worker), Some(model), Some(french_model), Some(vad)) => {
            (worker, model, french_model, vad)
        }
        _ => {
            return Err(concat!(
                "--enabled requires --tinyasr-worker, --tinyasr-model, ",
                "--tinyasr-french-model and --tinyasr-vad"
            )
            .into())
        }
    };
    for (label, path) in [
        ("TinyASR worker", worker),
        ("English model", model),
        ("French model", french_model),
        ("Silero VAD", vad),
    ] {
        require_file(label, path)?;
    }
    let selected_model = select_model(language, model, french_model)?;
    let args = vec![
        "--model".into(),
        selected_model.to_string_lossy().into_owned(),
        "--vad".into(),
        vad.to_string_lossy().into_owned(),
        "--threads".into(),
        "2".into(),
        "--beam".into(),
        "4".into(),
        "--decode-mode".into(),
        "finished_recording".into(),
    ];
    WorkerProcessConfig::new(worker, args, WORKER_TIMEOUT).map_err(|error| error.to_string())
}

fn require_file(label: &str, path: &Path) -> Result<(), String> {
    if path.is_file() {
        Ok(())
    } else {
        Err(format!("{label} is not a file: {}", path.display()))
    }
}

fn print_usage() {
    println!("{}", usage());
}

fn usage() -> &'static str {
    concat!(
        "Dictation is off until --enabled and all local worker/model paths are supplied.\n",
        "dictation --enabled --tinyasr-worker PATH --tinyasr-model PATH \\\n",
        "  --tinyasr-french-model PATH --tinyasr-vad PATH [--language en|fr] \\\n",
        "  [--hotkey Ctrl+Alt+D] [--input-device ID] [--settings CONFIG.json]\n",
        "Hold the hotkey, speak, and release. Esc cancels. No Enter is sent.\n",
        "Build with --features native-audio. No downloads, Python, cloud, or Unsloth changes."
    )
}
