use crate::audit::{AuditEvent, AuditRecord, FileSink};
use crate::launcher::{Clock, LaunchRequest, SandboxLauncher};
use crate::plan::BrokerPorts;
use crate::policy::{Caps, GpuChoice, Profile, ProfileKind};
use crate::session::SessionManager;
use std::path::{Path, PathBuf};

pub const PROTECTION_SUMMARY: &str = "Same user · Job Object limits only · Not isolated";
pub const UNAVAILABLE_PROTECTIONS: &str = "Not available yet: separate accounts, file/network/input isolation, GPU limits, and sweeping processes outside the job. No firewall or Windows security settings are changed.";
pub const STRICT_WARNING: &str = "Strict protections are NOT available yet. The program runs as your user with tighter Job Object limits only: no throwaway account, Low integrity, read-only source, scratch copy, network block, GPU limit, or input isolation. The selected folder remains writable.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunningSession {
    pub id: String,
    pub kind: ProfileKind,
    pub pids: Vec<u32>,
    pub cpu_percent: u8,
    pub memory_mib: u32,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine {
    pub sequence: u64,
    pub session: String,
    pub text: String,
}

pub struct AppController<L: SandboxLauncher, C: Clock> {
    manager: SessionManager<L, FileSink, C>,
    audit_path: PathBuf,
    next_session: u64,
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
        let audit = FileSink::open(&audit_path)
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
        })
    }

    pub fn start(
        &mut self,
        folder: &str,
        program: &str,
        kind: ProfileKind,
    ) -> Result<String, String> {
        let folder = folder.trim();
        let program = program.trim();
        if folder.is_empty() || program.is_empty() {
            return Err("Choose both a folder and a program.".into());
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
        if strict {
            profile.kind = ProfileKind::Strict;
            profile.caps = Caps::STRICT;
        }
        self.manager
            .start(&id, profile)
            .map_err(|error| format!("Could not prepare {id}: {error}"))?;
        let request = LaunchRequest {
            program: program.to_string(),
            args: Vec::new(),
            working_dir: Some(folder.to_string()),
        };
        if let Err(error) = self.manager.spawn(&id, &request) {
            return Err(match self.manager.emergency_stop(&id, "start failed") {
                Ok(_) => format!("Could not start {program}: {error}. The prepared session was stopped."),
                Err(cleanup) => format!(
                    "Could not start {program}: {error}. Cleanup also reported: {cleanup}. Check Task Manager; closing Sandbox releases its job handles."
                ),
            });
        }
        Ok(id)
    }

    pub fn stop_all(&mut self, trigger: &str) -> Vec<String> {
        self.manager
            .stop_all(trigger)
            .into_iter()
            .filter_map(|result| result.err().map(|error| error.to_string()))
            .collect()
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
                    id,
                    kind: profile.kind,
                    pids,
                    cpu_percent: (plan.job.cpu_rate / 100) as u8,
                    memory_mib: (plan.job.job_memory_bytes / (1024 * 1024)) as u32,
                    error,
                })
            })
            .collect()
    }

    pub fn log(&self) -> Result<Vec<LogLine>, String> {
        let text = std::fs::read_to_string(&self.audit_path)
            .map_err(|error| format!("Could not read {}: {error}", self.audit_path.display()))?;
        let lines: Vec<_> = text.lines().collect();
        let first = lines.len().saturating_sub(100);
        lines[first..]
            .iter()
            .map(|line| {
                let record: AuditRecord = serde_json::from_str(line)
                    .map_err(|error| format!("Could not read the session log: {error}"))?;
                Ok(LogLine {
                    sequence: record.seq,
                    session: event_session(&record.event),
                    text: event_text(&record.event),
                })
            })
            .collect()
    }

    pub fn rows(&self) -> Vec<(String, String)> {
        let mut rows = vec![
            ("Protection".into(), "Job limits on · isolation off".into()),
            (
                "Included".into(),
                "CPU · RAM · process · UI limits · stop in job".into(),
            ),
            (
                "Not included".into(),
                "Account · file · network · input · GPU isolation".into(),
            ),
            (
                "Strict".into(),
                "Tighter budgets only · no extra isolation".into(),
            ),
        ];
        let running = self.running();
        if running.is_empty() {
            rows.push(("Sessions".into(), "No sessions yet".into()));
        } else {
            for session in running {
                let kind = match session.kind {
                    ProfileKind::Standard => "Standard",
                    ProfileKind::Strict => "Strict",
                };
                let state = if let Some(error) = session.error {
                    format!("Status error: {error}")
                } else if session.pids.is_empty() {
                    "No processes · stop to clean up".into()
                } else {
                    let pids = session
                        .pids
                        .iter()
                        .map(u32::to_string)
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!("PID {pids}")
                };
                rows.push((
                    format!("Session · {}", session.id),
                    format!(
                        "{kind} · {state} · {}% CPU · {}",
                        session.cpu_percent,
                        memory_label(session.memory_mib)
                    ),
                ));
            }
        }
        match self.log() {
            Ok(log) if log.is_empty() => {
                rows.push(("Activity".into(), "No session activity yet".into()))
            }
            Ok(log) => {
                for line in log.into_iter().rev() {
                    rows.push((
                        format!("Activity · #{}", line.sequence),
                        format!("{} · {}", line.session, line.text),
                    ));
                }
            }
            Err(error) => rows.push(("Activity error".into(), error)),
        }
        rows
    }
}

pub fn start_question(kind: ProfileKind) -> String {
    let warning = match kind {
        ProfileKind::Standard => UNAVAILABLE_PROTECTIONS,
        ProfileKind::Strict => STRICT_WARNING,
    };
    format!("{PROTECTION_SUMMARY}\n\n{warning}\n\nStart this program anyway?")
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

fn event_session(event: &AuditEvent) -> String {
    match event {
        AuditEvent::SessionStarted { session, .. }
        | AuditEvent::SessionEnded { session }
        | AuditEvent::GrantRequested { session, .. }
        | AuditEvent::GrantDecided { session, .. }
        | AuditEvent::ProcessStarted { session, .. }
        | AuditEvent::ProcessExited { session, .. }
        | AuditEvent::CapsChanged { session, .. }
        | AuditEvent::CapHit { session, .. }
        | AuditEvent::GpuViolation { session, .. }
        | AuditEvent::ToolStarted { session, .. }
        | AuditEvent::ToolRefused { session, .. }
        | AuditEvent::EgressRefused { session, .. }
        | AuditEvent::EmergencyStop { session, .. }
        | AuditEvent::PersistenceFound { session, .. } => session.clone(),
        AuditEvent::RecoveredAfterTruncation { .. } => "log".into(),
    }
}

fn event_text(event: &AuditEvent) -> String {
    match event {
        AuditEvent::SessionStarted { kind, .. } => {
            format!("{} session started", title_case(kind))
        }
        AuditEvent::ProcessStarted { pid, image, .. } => {
            format!("{} started · PID {pid}", file_name(image))
        }
        AuditEvent::ProcessExited { pid, exit_code, .. } => {
            format!("PID {pid} exited · code {exit_code:?}")
        }
        AuditEvent::EmergencyStop {
            trigger,
            millis_to_clear,
            survivors_after_hard_stop,
            swept,
            ..
        } => format!(
            "Stop · {trigger} · {millis_to_clear} ms · {survivors_after_hard_stop} in job · {swept} swept"
        ),
        AuditEvent::SessionEnded { .. } => "Session closed".into(),
        _ => format!("{event:?}"),
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

fn title_case(value: &str) -> String {
    let mut characters = value.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().collect::<String>() + characters.as_str(),
        None => String::new(),
    }
}

fn memory_label(memory_mib: u32) -> String {
    if memory_mib % 1024 == 0 {
        format!("{} GiB", memory_mib / 1024)
    } else {
        format!("{memory_mib} MiB")
    }
}
