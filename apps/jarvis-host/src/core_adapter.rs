use crate::apps::VoiceAppTable;
use crate::desktop_agent::{
    DesktopAgentPort, DesktopAgentTool, DesktopContext, DesktopState, DesktopTask,
};
use crate::notes::{parse_note_command, NoteVault};
use jarvis_core::adapters::LauncherPort;
use jarvis_core::macros::LocalMacros;
use jarvis_core::setups::LocalSetups;
use jarvis_core::tools::ToolAdapters;
use jarvis_core::voice::TranscriptionResult;
use jarvis_core::{
    CancelToken, CoreError, JarvisCore, Language as CoreLanguage, PermissionPolicy, TurnResult,
};
use lyfe_voice::contract::{Language, TtsRequest, VoiceInputEvent, VOICE_CONTRACT_VERSION};
use lyfe_voice::core::{CoreAdapter, CoreDirective};
use lyfe_voice::error::{VoiceError, VoiceResult};
use lyfe_voice::CancellationToken;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

type ScreenWatcher = Box<dyn Fn(bool) + Send + Sync>;

pub struct HostCoreAdapter {
    core: Mutex<JarvisCore>,
    apps: VoiceAppTable,
    notes: NoteVault,
    desktop: Option<DesktopContext>,
    /// False while a game, a full-screen app or the lock screen is in front.
    screen_free: AtomicBool,
    screen_watcher: Option<ScreenWatcher>,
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

    pub fn with_desktop_agent(port: Arc<dyn DesktopAgentPort>) -> VoiceResult<Self> {
        let mut adapter = Self::new()?;
        adapter.attach_desktop_agent(port)?;
        Ok(adapter)
    }

    pub fn with_app_launcher(
        apps: VoiceAppTable,
        launcher: Arc<dyn LauncherPort>,
    ) -> VoiceResult<Self> {
        Self::with_app_launcher_and_notes(apps, launcher, NoteVault::from_user())
    }

    pub fn with_app_launcher_and_notes(
        apps: VoiceAppTable,
        launcher: Arc<dyn LauncherPort>,
        notes: NoteVault,
    ) -> VoiceResult<Self> {
        let mut policy = PermissionPolicy::default();
        policy.set_launch_enabled(true);
        for app in apps.iter() {
            policy.allow_root(app.path().to_path_buf());
        }
        let mut adapters = ToolAdapters {
            launcher,
            ..ToolAdapters::default()
        };
        if let Some(macros) = LocalMacros::for_user() {
            adapters.macros = Arc::new(macros);
        }
        if let Some(setups) = LocalSetups::for_user() {
            adapters.setups = Arc::new(setups);
        }
        let core = JarvisCore::builder()
            .with_policy(policy)
            .with_adapters(adapters)
            .build()
            .map_err(|error| VoiceError::Core(error.to_string()))?;
        Ok(Self::with_core_and_apps(core, apps, notes))
    }

    #[cfg(windows)]
    pub fn with_native_apps(apps: VoiceAppTable) -> VoiceResult<Self> {
        Self::with_native_apps_and_notes(apps, NoteVault::from_user())
    }

    #[cfg(windows)]
    pub fn with_native_apps_and_notes(apps: VoiceAppTable, notes: NoteVault) -> VoiceResult<Self> {
        Self::with_app_launcher_and_notes(
            apps,
            Arc::new(jarvis_core::adapters::NativeLauncher),
            notes,
        )
    }

    #[cfg(not(windows))]
    pub fn with_native_apps(apps: VoiceAppTable) -> VoiceResult<Self> {
        Self::with_native_apps_and_notes(apps, NoteVault::from_user())
    }

    #[cfg(not(windows))]
    pub fn with_native_apps_and_notes(
        _apps: VoiceAppTable,
        _notes: NoteVault,
    ) -> VoiceResult<Self> {
        Err(VoiceError::Core(
            "native per-user app launching requires Windows".to_string(),
        ))
    }

    pub fn with_core(core: JarvisCore) -> Self {
        Self::with_core_and_apps(core, VoiceAppTable::default(), NoteVault::from_user())
    }

    fn with_core_and_apps(core: JarvisCore, apps: VoiceAppTable, notes: NoteVault) -> Self {
        Self {
            core: Mutex::new(core),
            apps,
            notes,
            desktop: None,
            screen_free: AtomicBool::new(false),
            screen_watcher: None,
            cancel: CancelToken::new(),
            next_request_id: AtomicU64::new(1),
        }
    }

    pub fn attach_desktop_agent(&mut self, port: Arc<dyn DesktopAgentPort>) -> VoiceResult<()> {
        self.attach(port, false)
    }

    /// Spoken tasks start at once and Echo does them itself. Only for
    /// push-to-talk, where holding the key proves a person is speaking.
    pub fn attach_hands_on_agent(&mut self, port: Arc<dyn DesktopAgentPort>) -> VoiceResult<()> {
        self.attach(port, true)
    }

    /// Called with true when the screen becomes free, and with false again and
    /// again while a game is in front, to give memory back to it.
    pub fn on_screen_free(&mut self, watcher: impl Fn(bool) + Send + Sync + 'static) {
        self.screen_watcher = Some(Box::new(watcher));
    }

    /// Tell the adapter if something Echo must not act on is in front.
    /// A hands-on task that is running then stops.
    pub fn set_screen_free(&self, free: bool) -> VoiceResult<()> {
        let was_free = self.screen_free.swap(free, Ordering::AcqRel);
        if let Some(watcher) = self.screen_watcher.as_ref().filter(|_| !free || !was_free) {
            watcher(free);
        }
        if !free && self.hands_on() {
            self.cancel_desktop_task()?;
        }
        Ok(())
    }

    fn hands_on(&self) -> bool {
        self.desktop
            .as_ref()
            .is_some_and(|desktop| desktop.hands_on)
    }

    /// Puts right a misheard "Echo", and with hands-on control adds it to a
    /// known command, so "scroll down" is enough.
    fn echo_request(&self, text: &str) -> String {
        if self.desktop.is_none() {
            return text.to_string();
        }
        if let Some(request) = after_echo(text) {
            return format!("Echo, {request}");
        }
        if self.hands_on()
            && self.apps.resolve(text).is_none()
            && desktop_agent::instant::is_command(text)
        {
            return format!("Echo, {}", text.trim());
        }
        text.to_string()
    }

    fn attach(&mut self, port: Arc<dyn DesktopAgentPort>, hands_on: bool) -> VoiceResult<()> {
        let context = DesktopContext {
            port,
            state: Arc::new(Mutex::new(DesktopState::default())),
            hands_on,
        };
        let mut core = self
            .core
            .lock()
            .map_err(|_| VoiceError::Core("JARVIS Core lock is poisoned".to_string()))?;
        let tools = core.tools_mut();
        tools.policy_mut().set_launch_enabled(true);
        tools.policy_mut().allow_tool("desktop_agent");
        tools
            .register(Box::new(DesktopAgentTool::new(context.clone())))
            .map_err(map_core_error)?;
        self.desktop = Some(context);
        Ok(())
    }

    pub fn cancel(&self) {
        if let Err(error) = self.cancel_desktop_task() {
            eprintln!("jarvis-host: could not stop Desktop Agent during shutdown: {error}");
        }
        self.cancel.cancel();
    }

    pub fn pending_confirmation_id(&self) -> VoiceResult<Option<String>> {
        let core = self
            .core
            .lock()
            .map_err(|_| VoiceError::Core("JARVIS Core lock is poisoned".to_string()))?;
        Ok(core
            .status()
            .pending_confirmation
            .map(|pending| pending.id().to_string()))
    }

    pub fn poll_desktop_task(&self) -> VoiceResult<Option<DesktopTask>> {
        let Some(context) = self.desktop.clone() else {
            return Ok(None);
        };
        let current = context
            .state
            .lock()
            .map_err(|_| VoiceError::Core("Desktop Agent state lock is poisoned".into()))?
            .current
            .clone();
        let Some(current) = current else {
            return Ok(None);
        };
        if !current.is_running() {
            return Ok(Some(current));
        }
        let updated = context
            .port
            .task_status(current.id, &CancelToken::new())
            .map_err(map_core_error)?;
        let mut state = context
            .state
            .lock()
            .map_err(|_| VoiceError::Core("Desktop Agent state lock is poisoned".into()))?;
        if state.current.as_ref().map(|task| task.id) == Some(current.id) {
            state.current = Some(updated.clone());
            return Ok(Some(updated));
        }
        Ok(state.current.clone())
    }

    pub fn cancel_desktop_task(&self) -> VoiceResult<Option<DesktopTask>> {
        let Some(context) = self.desktop.clone() else {
            return Ok(None);
        };
        let current = context
            .state
            .lock()
            .map_err(|_| VoiceError::Core("Desktop Agent state lock is poisoned".into()))?
            .current
            .clone();
        let Some(current) = current.filter(DesktopTask::is_running) else {
            return Ok(None);
        };
        context
            .port
            .stop(&CancelToken::new())
            .map_err(map_core_error)?;
        let stopped = DesktopTask {
            state: "stopped".into(),
            outcome: Some("stopped".into()),
            ..current
        };
        let mut state = context
            .state
            .lock()
            .map_err(|_| VoiceError::Core("Desktop Agent state lock is poisoned".into()))?;
        if state.current.as_ref().map(|task| task.id) == Some(stopped.id) {
            state.current = Some(stopped.clone());
        }
        Ok(Some(stopped))
    }
}

impl HostCoreAdapter {
    /// The person turned hands-on voice control on in Settings and holds the
    /// talk key, so the task itself needs no second yes. Echo's own gate still
    /// asks before every risky step.
    fn start_hands_on(&self, core: &mut JarvisCore, id: &str, task: &str) -> VoiceResult<String> {
        if !self.screen_free.load(Ordering::Acquire) {
            core.deny(id).map_err(map_core_error)?;
            return Ok("Not now, a game or full-screen app is open.".into());
        }
        match core.confirm(id, &self.cancel) {
            Ok(_) => Ok(format!("On it: {task}")),
            Err(CoreError::Cancelled) => Err(VoiceError::Cancelled),
            Err(error) => Ok(error.to_string()),
        }
    }
}

/// The Echo task this turn just asked about, with its confirmation id.
fn hands_on_task(turn: &TurnResult) -> Option<(String, String)> {
    let pending = turn.pending.as_ref()?;
    let call = pending.call().filter(|call| call.tool == "desktop_agent")?;
    let task = call.arguments.get("task")?.as_str()?.trim();
    Some((pending.id().to_string(), task.to_string()))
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
        if let VoiceInputEvent::Cancelled {
            contract_version, ..
        } = event
        {
            if contract_version != VOICE_CONTRACT_VERSION {
                return Err(VoiceError::Core(format!(
                    "unsupported voice contract {contract_version}; expected {VOICE_CONTRACT_VERSION}"
                )));
            }
            self.cancel_desktop_task()?;
            return Ok(CoreDirective::None);
        }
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
        if is_desktop_cancel(&transcription.text) {
            let stopped = self.cancel_desktop_task()?;
            // A later "confirm" must not run what was just cancelled.
            let denied = match self.pending_confirmation_id()? {
                Some(id) => Some(
                    self.core
                        .lock()
                        .map_err(|_| VoiceError::Core("JARVIS Core lock is poisoned".to_string()))?
                        .deny(&id)
                        .map_err(map_core_error)?
                        .response,
                ),
                None => None,
            };
            if let Some(response) = stopped.map(|task| task.summary()).or(denied) {
                return Ok(speech_response_directive(
                    response,
                    language,
                    fallback_language,
                    transcription.segment_id,
                    &self.next_request_id,
                ));
            }
        }
        if let Some(command) = parse_note_command(&transcription.text) {
            let response = note_response(command, &self.notes);
            cancel.check()?;
            return Ok(speech_response_directive(
                response,
                language,
                fallback_language,
                transcription.segment_id,
                &self.next_request_id,
            ));
        }
        let confirmation = confirmation_command(&transcription.text);
        let text = if confirmation.is_none() {
            self.apps
                .resolve(&transcription.text)
                .map(|app| app.core_command())
                .unwrap_or_else(|| self.echo_request(&transcription.text))
        } else {
            transcription.text.clone()
        };
        let result = TranscriptionResult {
            session_id: 1,
            segment_id: transcription.segment_id,
            text,
            language,
            language_confidence: transcription.language_confidence,
            is_final: transcription.is_final,
            start_ms: transcription.start_ms,
            end_ms: transcription.end_ms,
        };
        let turn = {
            let mut core = self
                .core
                .lock()
                .map_err(|_| VoiceError::Core("JARVIS Core lock is poisoned".to_string()))?;
            match confirmation {
                Some((action, requested_id)) => {
                    let result = match (action, requested_id) {
                        (ConfirmationAction::Confirm, Some(id)) => core.confirm(&id, &self.cancel),
                        (ConfirmationAction::Deny, Some(id)) => core.deny(&id),
                        (action, None) => {
                            let id = core
                                .status()
                                .pending_confirmation
                                .map(|pending| pending.id().to_string())
                                .ok_or(CoreError::ConfirmationNotFound)
                                .map_err(map_core_error)?;
                            match action {
                                ConfirmationAction::Confirm => core.confirm(&id, &self.cancel),
                                ConfirmationAction::Deny => core.deny(&id),
                            }
                        }
                    };
                    result.map_err(map_core_error)?
                }
                None => match core.handle_transcription(&result, &self.cancel) {
                    // Such as a macro name that was misheard: say it, keep listening.
                    Err(CoreError::ToolFailed(reason) | CoreError::ToolUnavailable(reason)) => {
                        return Ok(speech_response_directive(
                            reason,
                            language,
                            fallback_language,
                            transcription.segment_id,
                            &self.next_request_id,
                        ));
                    }
                    turn => {
                        let turn = turn.map_err(map_core_error)?;
                        match hands_on_task(&turn).filter(|_| self.hands_on()) {
                            Some((id, task)) => {
                                let response = self.start_hands_on(&mut core, &id, &task)?;
                                return Ok(speech_response_directive(
                                    response,
                                    language,
                                    fallback_language,
                                    transcription.segment_id,
                                    &self.next_request_id,
                                ));
                            }
                            None => turn,
                        }
                    }
                },
            }
        };
        cancel.check()?;
        Ok(speech_directive(
            turn,
            fallback_language,
            transcription.segment_id,
            &self.next_request_id,
        ))
    }
}

fn note_response(command: Result<String, String>, notes: &NoteVault) -> String {
    match command {
        Ok(name) => match notes.read_by_name(&name) {
            Ok(note) => format!("Reading note {}. {}", note.name, note.text),
            Err(error) => format!("I could not read that note. {error}"),
        },
        Err(error) => format!("I could not read that note. {error}"),
    }
}

fn is_desktop_cancel(text: &str) -> bool {
    matches!(
        text.trim()
            .trim_end_matches(['.', '!', '?'])
            .to_lowercase()
            .as_str(),
        "cancel" | "stop" | "stop echo" | ":stop" | "arrête" | "arrete" | "annule"
    )
}

/// What follows "Echo", also when speech recognition wrote it another way.
fn after_echo(text: &str) -> Option<&str> {
    let (name, request) = text.trim().split_once([' ', ','])?;
    let name = name.trim_end_matches(['.', '!']).to_lowercase();
    let request = request.trim_start_matches([' ', ',']);
    (!request.is_empty()
        && matches!(
            name.as_str(),
            "echo" | "écho" | "eko" | "ekko" | "ecko" | "ecco" | "eco" | "éco" | "echos" | "hecho"
        ))
    .then_some(request)
}

#[derive(Clone, Copy)]
enum ConfirmationAction {
    Confirm,
    Deny,
}

fn confirmation_command(text: &str) -> Option<(ConfirmationAction, Option<String>)> {
    let mut parts = text.split_whitespace();
    let action = match parts.next()?.to_ascii_lowercase().as_str() {
        "confirm" | ":confirm" => ConfirmationAction::Confirm,
        "deny" | ":deny" => ConfirmationAction::Deny,
        _ => return None,
    };
    let id = parts.next().map(str::to_string);
    if parts.next().is_some() {
        return None;
    }
    Some((action, id))
}

fn speech_directive(
    turn: TurnResult,
    fallback_language: CoreLanguage,
    segment_id: u64,
    next_request_id: &AtomicU64,
) -> CoreDirective {
    speech_response_directive(
        turn.response.trim().to_string(),
        turn.language,
        fallback_language,
        segment_id,
        next_request_id,
    )
}

fn speech_response_directive(
    response: String,
    language: CoreLanguage,
    fallback_language: CoreLanguage,
    segment_id: u64,
    next_request_id: &AtomicU64,
) -> CoreDirective {
    if response.is_empty() {
        return CoreDirective::None;
    }
    let response_language = if language.is_supported() {
        to_voice_language(language)
    } else {
        to_voice_language(fallback_language)
    };
    let request_id = next_request_id.fetch_add(1, Ordering::Relaxed);
    let mut request = TtsRequest::new(request_id, response, response_language);
    request.segment_id = Some(segment_id);
    CoreDirective::Speak(request)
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
