use crate::audit::{AuditEvent, AuditRecord, FileSink};
use crate::launcher::{Clock, LaunchRequest, SandboxLauncher};
use crate::plan::BrokerPorts;
use crate::policy::{Caps, GpuChoice, PolicyViolation, Profile, ProfileKind};
use crate::session::{SessionError, SessionManager};
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const STRICT_WARNING: &str = " Strict only makes the processor and memory limits tighter.";
/// Why a session was cleaned up when its program was already gone.
const ENDED: &str = "ended";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunningSession {
    pub id: String,
    pub program: String,
    pub folder: String,
    pub kind: ProfileKind,
    pub protected: bool,
    pub pids: Vec<u32>,
    pub cpu_percent: u8,
    pub memory_mib: u32,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine {
    pub time_ms: u64,
    pub text: String,
    pub detail: String,
}

pub struct AppController<L: SandboxLauncher, C: Clock> {
    manager: SessionManager<L, FileSink, C>,
    audit_path: PathBuf,
    next_session: u64,
    /// The file name of each session's program.
    programs: BTreeMap<String, String>,
    /// Where a damaged log was put aside when this one was started.
    pub damaged_log: Option<PathBuf>,
}

impl<L: SandboxLauncher, C: Clock> AppController<L, C> {
    pub fn new(launcher: L, clock: C, audit_path: PathBuf) -> Result<Self, String> {
        if let Some(parent) = audit_path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("Could not create {}: {error}", parent.display()))?;
        }
        let mut damaged_log = None;
        let audit = FileSink::open(&audit_path)
            .or_else(|error| {
                if error.kind() != ErrorKind::InvalidData {
                    return Err(error);
                }
                // A damaged log is kept, and never written to again.
                let aside = audit_path.with_extension(format!("damaged-{}.jsonl", clock.now_ms()));
                std::fs::rename(&audit_path, &aside)?;
                damaged_log = Some(aside);
                FileSink::open(&audit_path)
            })
            .map_err(|error| format!("Could not open {}: {error}", audit_path.display()))?;
        let mut manager = SessionManager::new(
            launcher,
            audit,
            clock,
            BrokerPorts {
                egress_proxy: 47001,
                inference: 47002,
            },
        );
        manager.soft_grace_ms = 0;
        Ok(Self {
            manager,
            audit_path,
            next_session: 1,
            programs: BTreeMap::new(),
            damaged_log,
        })
    }

    pub fn start(
        &mut self,
        folder: &str,
        program: &str,
        kind: ProfileKind,
        protect: bool,
    ) -> Result<String, String> {
        let folder = folder.trim();
        let program = program.trim();
        if folder.is_empty() || program.is_empty() {
            return Err("Choose a program and a folder first.".into());
        }
        if folder.contains('\0') || program.contains('\0') {
            return Err("Folder and program paths must not contain NUL.".into());
        }
        if !is_absolute(program) {
            return Err("Choose the program's full path.".into());
        }
        let id = format!("s{:07x}", self.next_session);
        self.next_session += 1;
        let strict = kind == ProfileKind::Strict;
        let mut profile = Profile::standard(if strict { "Strict" } else { "Standard" }, folder);
        profile.inference = false;
        profile.gpu = GpuChoice::None;
        profile.tools.clear();
        profile.contain_files = protect;
        if strict {
            profile.kind = ProfileKind::Strict;
            profile.caps = Caps::STRICT;
        }
        self.manager
            .start(&id, profile)
            .map_err(|error| format!("Could not set the limits: {}", reason(&error)))?;
        let request = LaunchRequest {
            program: program.to_string(),
            args: Vec::new(),
            working_dir: Some(folder.to_string()),
        };
        if let Err(error) = self.manager.spawn(&id, &request) {
            return Err(match self.manager.emergency_stop(&id, "start failed") {
                Ok(_) => format!("Could not start {}: {}", file_name(program), reason(&error)),
                Err(cleanup) => format!(
                    "Could not start {}: {}. Clearing up failed too: {}. Close Sandbox to end what is left.",
                    file_name(program), reason(&error), reason(&cleanup)
                ),
            });
        }
        self.programs.insert(id.clone(), file_name(program).into());
        Ok(id)
    }

    pub fn stop_all(&mut self, trigger: &str) -> Vec<String> {
        self.programs.clear();
        self.manager
            .stop_all(trigger)
            .into_iter()
            .filter_map(|result| result.err().map(|error| reason(&error)))
            .collect()
    }

    pub fn launcher_mut(&mut self) -> &mut L {
        self.manager.launcher_mut()
    }

    pub fn has_sessions(&self) -> bool {
        !self.manager.session_ids().is_empty()
    }

    pub fn running(&self) -> Vec<RunningSession> {
        self.manager
            .session_ids()
            .into_iter()
            .filter_map(|id| {
                let profile = self.manager.profile(&id)?;
                let plan = self.manager.current_plan(&id)?;
                let (pids, error) = match self.manager.launcher().processes(&id) {
                    Ok(pids) => (pids, None),
                    Err(error) => (Vec::new(), Some(error.to_string())),
                };
                Some(RunningSession {
                    program: self.programs.get(&id).cloned().unwrap_or_default(),
                    folder: profile.fs.first().map(|grant| grant.path.clone())?,
                    id,
                    kind: profile.kind,
                    protected: profile.contain_files,
                    pids,
                    cpu_percent: (plan.job.cpu_rate / 100) as u8,
                    memory_mib: (plan.job.job_memory_bytes / (1024 * 1024)) as u32,
                    error,
                })
            })
            .collect()
    }

    /// Programs that ended by themselves; their sessions are cleaned up.
    pub fn clear_ended(&mut self) -> Vec<String> {
        let ended: Vec<_> = self
            .running()
            .into_iter()
            .filter(|session| session.pids.is_empty() && session.error.is_none())
            .collect();
        for session in &ended {
            // Nothing is left to stop, so an error here has no one to help.
            let _ = self.manager.emergency_stop(&session.id, ENDED);
            self.programs.remove(&session.id);
        }
        ended.into_iter().map(|session| session.program).collect()
    }

    /// The last 100 things that happened, newest first.
    pub fn log(&self) -> Result<Vec<LogLine>, String> {
        let text = match std::fs::read_to_string(&self.audit_path) {
            Ok(text) => text,
            // The file is made when the first program starts.
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => {
                return Err(format!(
                    "Could not read {}: {error}",
                    self.audit_path.display()
                ))
            }
        };
        // Session names start again each time the window opens.
        let mut names: BTreeMap<String, String> = BTreeMap::new();
        let mut kinds: BTreeMap<String, String> = BTreeMap::new();
        let mut lines = Vec::new();
        for line in text.lines() {
            let record: AuditRecord = serde_json::from_str(line)
                .map_err(|error| format!("Could not read the log: {error}"))?;
            let (text, detail) = match record.event {
                AuditEvent::SessionStarted { session, kind, .. } => {
                    names.remove(&session);
                    kinds.insert(session, title_case(&kind));
                    continue;
                }
                AuditEvent::SessionEnded { .. } => continue,
                AuditEvent::ProcessStarted { session, image, .. } => {
                    let name = file_name(&image).to_string();
                    let text = format!("{name} started");
                    names.insert(session.clone(), name);
                    (text, kinds.get(&session).cloned().unwrap_or_default())
                }
                AuditEvent::EmergencyStop {
                    session, trigger, ..
                } => match (names.get(&session), trigger.as_str()) {
                    (None, _) => ("A program could not start".into(), String::new()),
                    (Some(name), ENDED) => (format!("{name} ended"), "By itself".into()),
                    (Some(name), _) => (format!("{name} stopped"), trigger),
                },
                AuditEvent::RecoveredAfterTruncation { .. } => (
                    "The end of the log was lost".into(),
                    "The PC or the app stopped while writing".into(),
                ),
                other => (format!("{other:?}"), String::new()),
            };
            lines.push(LogLine {
                time_ms: record.time_ms,
                text,
                detail,
            });
        }
        lines.reverse();
        lines.truncate(100);
        Ok(lines)
    }
}

/// What a program in here is kept from, and what it is not.
pub struct Protection {
    pub title: &'static str,
    pub detail: &'static str,
    pub on: bool,
}

pub const PROTECTIONS: [Protection; 3] = [
    Protection {
        title: "Clipboard",
        detail: "It cannot read or change what you copied",
        on: true,
    },
    Protection {
        title: "Internet",
        detail: "It can go online",
        on: false,
    },
    Protection {
        title: "Screen, keyboard and mouse",
        detail: "It shares your desktop with your other apps",
        on: false,
    },
];

pub fn start_question(kind: ProfileKind, program: &str, protected: Option<&str>) -> String {
    let files = match protected {
        Some(folder) => format!("It can open and change files in {folder}, but not your other files. It can still go online and see your screen."),
        None => "It can open, change and delete all your files, and go online.".into(),
    };
    let strict = match kind {
        ProfileKind::Standard => "",
        ProfileKind::Strict => STRICT_WARNING,
    };
    format!(
        "Start {}?\n\n{files}{strict}\n\nOnly start programs you trust.",
        file_name(program)
    )
}

/// The limits in words.
pub fn limits(kind: ProfileKind) -> String {
    let caps = match kind {
        ProfileKind::Standard => Caps::STANDARD,
        ProfileKind::Strict => Caps::STRICT,
    };
    format!(
        "{}% processor, {} GB memory",
        caps.cpu_percent,
        caps.memory_mib / 1024
    )
}

fn is_absolute(path: &str) -> bool {
    let bytes = path.as_bytes();
    Path::new(path).is_absolute()
        || (bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && matches!(bytes[2], b'\\' | b'/'))
        || path.starts_with("\\\\")
}

pub fn file_name(path: &str) -> &str {
    path.trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(path)
}

/// `SessionError` prints itself for programmers.
fn reason(error: &SessionError) -> String {
    match error {
        SessionError::Launch(error) => error.message.clone(),
        SessionError::InvalidProfile(rules)
            if rules
                .iter()
                .any(|rule| matches!(rule, PolicyViolation::WholeDrive(_))) =>
        {
            "choose a folder, not a whole drive".into()
        }
        other => other.to_string(),
    }
}

fn title_case(value: &str) -> String {
    let mut characters = value.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().collect::<String>() + characters.as_str(),
        None => String::new(),
    }
}
