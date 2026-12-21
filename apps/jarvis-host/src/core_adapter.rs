use crate::apps::VoiceAppTable;
use jarvis_core::adapters::LauncherPort;
use jarvis_core::tools::ToolAdapters;
use jarvis_core::voice::TranscriptionResult;
use jarvis_core::{
    CancelToken, CoreError, JarvisCore, Language as CoreLanguage, PermissionPolicy, TurnResult,
};
use lyfe_voice::contract::{Language, TtsRequest, VoiceInputEvent, VOICE_CONTRACT_VERSION};
use lyfe_voice::core::{CoreAdapter, CoreDirective};
use lyfe_voice::error::{VoiceError, VoiceResult};
use lyfe_voice::CancellationToken;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub struct HostCoreAdapter {
    core: Mutex<JarvisCore>,
    apps: VoiceAppTable,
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

    pub fn with_app_launcher(
        apps: VoiceAppTable,
        launcher: Arc<dyn LauncherPort>,
    ) -> VoiceResult<Self> {
        let mut policy = PermissionPolicy::default();
        policy.set_launch_enabled(true);
        for app in apps.iter() {
            policy.allow_root(app.path().to_path_buf());
        }
        let adapters = ToolAdapters {
            launcher,
            ..ToolAdapters::default()
        };
        let core = JarvisCore::builder()
            .with_policy(policy)
            .with_adapters(adapters)
            .build()
            .map_err(|error| VoiceError::Core(error.to_string()))?;
        Ok(Self::with_core_and_apps(core, apps))
    }

    #[cfg(windows)]
    pub fn with_native_apps(apps: VoiceAppTable) -> VoiceResult<Self> {
        Self::with_app_launcher(apps, Arc::new(jarvis_core::adapters::NativeLauncher))
    }

    #[cfg(not(windows))]
    pub fn with_native_apps(_apps: VoiceAppTable) -> VoiceResult<Self> {
        Err(VoiceError::Core(
            "native per-user app launching requires Windows".to_string(),
        ))
    }

    pub fn with_core(core: JarvisCore) -> Self {
        Self::with_core_and_apps(core, VoiceAppTable::default())
    }

    fn with_core_and_apps(core: JarvisCore, apps: VoiceAppTable) -> Self {
        Self {
            core: Mutex::new(core),
            apps,
            cancel: CancelToken::new(),
            next_request_id: AtomicU64::new(1),
        }
    }

    pub fn cancel(&self) {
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
        let confirmation = confirmation_command(&transcription.text);
        let text = if confirmation.is_none() {
            self.apps
                .resolve(&transcription.text)
                .map(|app| app.core_command())
                .unwrap_or_else(|| transcription.text.clone())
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
                        (ConfirmationAction::Confirm, Some(id)) => {
                            core.confirm(&id, &self.cancel)
                        }
                        (ConfirmationAction::Deny, Some(id)) => core.deny(&id),
                        (action, None) => {
                            let id = core
                                .status()
                                .pending_confirmation
                                .map(|pending| pending.id().to_string())
                                .ok_or(CoreError::ConfirmationNotFound)
                                .map_err(map_core_error)?;
                            match action {
                                ConfirmationAction::Confirm => {
                                    core.confirm(&id, &self.cancel)
                                }
                                ConfirmationAction::Deny => core.deny(&id),
                            }
                        }
                    };
                    result.map_err(map_core_error)?
                }
                None => core
                    .handle_transcription(&result, &self.cancel)
                    .map_err(map_core_error)?,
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
    let response = turn.response.trim().to_string();
    if response.is_empty() {
        return CoreDirective::None;
    }
    let response_language = if turn.language.is_supported() {
        to_voice_language(turn.language)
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
