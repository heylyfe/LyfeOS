//! Session manager: validates profiles, decides grants, records the audit log
//! and runs the emergency stop. Generic over the launcher, audit sink and
//! clock so the whole flow is tested with fakes.

use crate::audit::{AuditEvent, AuditSink};
use crate::launcher::{Clock, LaunchError, LaunchRequest, SandboxLauncher, TeardownReport};
use crate::plan::{plan, BrokerPorts, LaunchPlan};
use crate::policy::{
    FsAccess, FsGrant, GpuChoice, NetworkPolicy, PolicyViolation, Profile, ProfileKind,
};
use crate::tools::{self, ToolError};
use std::collections::BTreeMap;
use std::fmt;

/// Something an agent (or the owner) asks for during a session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GrantRequest {
    NetworkAllowlist(Vec<String>),
    NetworkOn,
    Gpu(GpuChoice),
    Clipboard,
    FsRead(String),
    FsWrite(String),
    Tool(String),
    /// Present so a request for it can be refused and logged; never granted.
    InjectInputIntoOwnerSession,
    /// Present so a request for it can be refused and logged; never granted.
    Administrator,
}

impl GrantRequest {
    fn label(&self) -> String {
        match self {
            GrantRequest::NetworkAllowlist(h) => format!("net.allowlist {}", h.join(",")),
            GrantRequest::NetworkOn => "net.outbound on".into(),
            GrantRequest::Gpu(g) => format!("gpu {g:?}"),
            GrantRequest::Clipboard => "clipboard".into(),
            GrantRequest::FsRead(p) => format!("fs.read {p}"),
            GrantRequest::FsWrite(p) => format!("fs.write {p}"),
            GrantRequest::Tool(t) => format!("tool {t}"),
            GrantRequest::InjectInputIntoOwnerSession => "input.host".into(),
            GrantRequest::Administrator => "elevation".into(),
        }
    }
}

/// The engine's answer before the owner is asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    /// Show the owner a consent prompt.
    NeedsConsent,
    /// Refused by policy; the owner is not asked.
    Deny(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionError {
    InvalidProfile(Vec<PolicyViolation>),
    UnknownSession(String),
    AlreadyRunning(String),
    Denied(String),
    Tool(ToolError),
    Launch(LaunchError),
    Audit(String),
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for SessionError {}

impl From<LaunchError> for SessionError {
    fn from(e: LaunchError) -> Self {
        SessionError::Launch(e)
    }
}

/// Result of an emergency stop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StopReport {
    pub session: String,
    pub millis_to_clear: u64,
    pub exited_on_soft_stop: bool,
    pub survivors_after_hard_stop: u32,
    pub swept: u32,
    pub teardown: TeardownReport,
}

struct Session {
    base: Profile,
    plan: LaunchPlan,
}

/// Owns every running session.
pub struct SessionManager<L: SandboxLauncher, A: AuditSink, C: Clock> {
    launcher: L,
    audit: A,
    clock: C,
    ports: BrokerPorts,
    gaming: bool,
    /// How long processes get to exit after the soft stop.
    pub soft_grace_ms: u64,
    sessions: BTreeMap<String, Session>,
}

impl<L: SandboxLauncher, A: AuditSink, C: Clock> SessionManager<L, A, C> {
    pub fn new(launcher: L, audit: A, clock: C, ports: BrokerPorts) -> Self {
        Self {
            launcher,
            audit,
            clock,
            ports,
            gaming: false,
            soft_grace_ms: 1000,
            sessions: BTreeMap::new(),
        }
    }

    pub fn launcher(&self) -> &L {
        &self.launcher
    }
    pub fn launcher_mut(&mut self) -> &mut L {
        &mut self.launcher
    }
    pub fn audit(&self) -> &A {
        &self.audit
    }
    pub fn gaming_mode(&self) -> bool {
        self.gaming
    }
    pub fn session_ids(&self) -> Vec<String> {
        self.sessions.keys().cloned().collect()
    }
    /// The plan currently applied to a session (gaming mode included).
    pub fn current_plan(&self, session: &str) -> Option<&LaunchPlan> {
        self.sessions.get(session).map(|s| &s.plan)
    }
    /// The session's profile before gaming-mode tightening.
    pub fn profile(&self, session: &str) -> Option<&Profile> {
        self.sessions.get(session).map(|s| &s.base)
    }

    fn log(&mut self, event: AuditEvent) -> Result<(), SessionError> {
        let now = self.clock.now_ms();
        self.audit
            .append(now, event)
            .map(|_| ())
            .map_err(|e| SessionError::Audit(e.to_string()))
    }

    fn effective(&self, base: &Profile) -> Profile {
        if self.gaming {
            base.for_gaming_mode()
        } else {
            base.clone()
        }
    }

    /// Validate, plan and prepare a session.
    pub fn start(&mut self, session: &str, profile: Profile) -> Result<&LaunchPlan, SessionError> {
        if self.sessions.contains_key(session) {
            return Err(SessionError::AlreadyRunning(session.to_string()));
        }
        let violations = profile.validate();
        if !violations.is_empty() {
            return Err(SessionError::InvalidProfile(violations));
        }
        let launch_plan = plan(&self.effective(&profile), session, self.ports);
        self.log(AuditEvent::SessionStarted {
            session: session.to_string(),
            profile: profile.name.clone(),
            kind: format!("{:?}", profile.kind).to_ascii_lowercase(),
        })?;
        self.launcher.prepare(&launch_plan)?;
        self.sessions.insert(
            session.to_string(),
            Session {
                base: profile,
                plan: launch_plan,
            },
        );
        Ok(&self.sessions[session].plan)
    }

    pub fn spawn(&mut self, session: &str, request: &LaunchRequest) -> Result<u32, SessionError> {
        if !self.sessions.contains_key(session) {
            return Err(SessionError::UnknownSession(session.to_string()));
        }
        let pid = self.launcher.spawn(session, request)?;
        self.log(AuditEvent::ProcessStarted {
            session: session.to_string(),
            pid,
            image: request.program.clone(),
        })?;
        Ok(pid)
    }

    /// Start a catalogue tool after checking its pin and arguments.
    pub fn start_tool(
        &mut self,
        session: &str,
        tool_id: &str,
        program_path: &str,
        binary: &[u8],
        pinned_sha256: &str,
        agent_args: &[String],
    ) -> Result<u32, SessionError> {
        let profile = self
            .sessions
            .get(session)
            .map(|s| self.effective(&s.base))
            .ok_or_else(|| SessionError::UnknownSession(session.to_string()))?;
        let checked = tools::verify_pin(tool_id, binary, pinned_sha256).and_then(|_| {
            tools::build_args(&profile, tool_id, agent_args, self.ports.egress_proxy)
        });
        let args = match checked {
            Ok(a) => a,
            Err(e) => {
                self.log(AuditEvent::ToolRefused {
                    session: session.to_string(),
                    tool: tool_id.to_string(),
                    reason: format!("{e:?}"),
                })?;
                return Err(SessionError::Tool(e));
            }
        };
        let version = tools::find(tool_id)
            .map(|t| t.reviewed_version)
            .unwrap_or("?");
        self.log(AuditEvent::ToolStarted {
            session: session.to_string(),
            tool: tool_id.to_string(),
            version: version.to_string(),
        })?;
        self.spawn(
            session,
            &LaunchRequest {
                program: program_path.to_string(),
                args,
                working_dir: None,
            },
        )
    }

    /// What the policy says before anyone is asked.
    pub fn decide(&self, session: &str, request: &GrantRequest) -> Result<Decision, SessionError> {
        let s = self
            .sessions
            .get(session)
            .ok_or_else(|| SessionError::UnknownSession(session.to_string()))?;
        let strict = s.base.kind == ProfileKind::Strict;
        let deny = |why: &str| Ok(Decision::Deny(why.to_string()));
        match request {
            GrantRequest::InjectInputIntoOwnerSession => {
                deny("input into the owner's session is never grantable")
            }
            GrantRequest::Administrator => deny("the sandbox never runs as administrator"),
            GrantRequest::NetworkOn | GrantRequest::NetworkAllowlist(_) if strict => {
                deny("strict sessions have no network")
            }
            GrantRequest::Gpu(g) if strict && *g != GpuChoice::None => {
                deny("strict sessions have no GPU")
            }
            GrantRequest::Gpu(GpuChoice::Dgpu) if self.gaming => {
                deny("discrete GPU is refused in gaming mode")
            }
            GrantRequest::Clipboard if strict => deny("strict sessions have no clipboard"),
            GrantRequest::FsWrite(_) if strict => {
                deny("strict sessions write only to their scratch copy")
            }
            GrantRequest::Tool(id) => match tools::find(id) {
                None => deny("unknown tool"),
                Some(t) if strict && t.needs_network => {
                    deny("network tools are not allowed in strict sessions")
                }
                Some(_) => Ok(Decision::NeedsConsent),
            },
            GrantRequest::NetworkAllowlist(hosts) => {
                if hosts.iter().all(|h| crate::netallow::is_valid_pattern(h)) {
                    Ok(Decision::NeedsConsent)
                } else {
                    deny("invalid host pattern")
                }
            }
            _ => Ok(Decision::NeedsConsent),
        }
    }

    /// Record the agent's request and the owner's answer; apply it if allowed.
    /// `owner_approved` must come from the owner's consent prompt, never from
    /// the sandbox.
    pub fn resolve_grant(
        &mut self,
        session: &str,
        request: GrantRequest,
        owner_approved: bool,
    ) -> Result<bool, SessionError> {
        let decision = self.decide(session, &request)?;
        let label = request.label();
        self.log(AuditEvent::GrantRequested {
            session: session.to_string(),
            permission: label.clone(),
            detail: format!("{decision:?}"),
        })?;
        let allowed = owner_approved && decision == Decision::NeedsConsent;
        let by = match decision {
            Decision::Deny(_) => "policy",
            Decision::NeedsConsent => "owner",
        };
        self.log(AuditEvent::GrantDecided {
            session: session.to_string(),
            permission: label,
            allowed,
            by: by.to_string(),
        })?;
        if !allowed {
            if let Decision::Deny(why) = decision {
                return Err(SessionError::Denied(why));
            }
            return Ok(false);
        }
        let mut updated = self.sessions[session].base.clone();
        match request {
            GrantRequest::NetworkAllowlist(hosts) => {
                updated.network = NetworkPolicy::Allowlist(hosts)
            }
            GrantRequest::NetworkOn => updated.network = NetworkPolicy::On,
            GrantRequest::Gpu(g) => updated.gpu = g,
            GrantRequest::Clipboard => updated.clipboard = true,
            GrantRequest::FsRead(p) => updated.fs.push(FsGrant {
                path: p,
                access: FsAccess::Read,
            }),
            GrantRequest::FsWrite(p) => updated.fs.push(FsGrant {
                path: p,
                access: FsAccess::Write,
            }),
            GrantRequest::Tool(t) => {
                if !updated.tools.contains(&t) {
                    updated.tools.push(t)
                }
            }
            GrantRequest::InjectInputIntoOwnerSession | GrantRequest::Administrator => {
                unreachable!("always denied")
            }
        }
        let violations = updated.validate();
        if !violations.is_empty() {
            return Err(SessionError::InvalidProfile(violations));
        }
        let new_plan = plan(&self.effective(&updated), session, self.ports);
        self.launcher.update_caps(session, &new_plan.job)?;
        let s = self.sessions.get_mut(session).expect("checked above");
        s.base = updated;
        s.plan = new_plan;
        Ok(true)
    }

    /// Tighten (or restore) every session's caps.
    pub fn set_gaming_mode(&mut self, on: bool) -> Result<(), SessionError> {
        self.gaming = on;
        let ids: Vec<String> = self.sessions.keys().cloned().collect();
        for id in ids {
            let base = self.sessions[&id].base.clone();
            let new_plan = plan(&self.effective(&base), &id, self.ports);
            self.launcher.update_caps(&id, &new_plan.job)?;
            let cpu = (new_plan.job.cpu_rate / 100) as u8;
            let mem = (new_plan.job.job_memory_bytes / (1024 * 1024)) as u32;
            self.sessions.get_mut(&id).expect("listed").plan = new_plan;
            self.log(AuditEvent::CapsChanged {
                session: id.clone(),
                cpu_percent: cpu,
                memory_mib: mem,
                reason: if on {
                    "gaming mode on".into()
                } else {
                    "gaming mode off".into()
                },
            })?;
        }
        Ok(())
    }

    /// Soft stop, wait up to `soft_grace_ms`, hard stop, sweep, teardown,
    /// audit. Each step runs even if an earlier one failed; the first error
    /// is returned after the audit record is written.
    pub fn emergency_stop(
        &mut self,
        session: &str,
        trigger: &str,
    ) -> Result<StopReport, SessionError> {
        if !self.sessions.contains_key(session) {
            return Err(SessionError::UnknownSession(session.to_string()));
        }
        let started = self.clock.now_ms();
        let mut first_error: Option<LaunchError> = None;
        let mut keep = |r: Result<(), LaunchError>| {
            if let Err(e) = r {
                first_error.get_or_insert(e);
            }
        };

        keep(self.launcher.soft_stop(session));
        let mut exited = false;
        let deadline = started + self.soft_grace_ms;
        loop {
            match self.launcher.processes(session) {
                Ok(p) if p.is_empty() => {
                    exited = true;
                    break;
                }
                Ok(_) => {}
                Err(e) => {
                    keep(Err(e));
                    break;
                }
            }
            if self.clock.now_ms() >= deadline {
                break;
            }
            self.clock.sleep_ms(50);
        }
        keep(self.launcher.hard_stop(session));
        let survivors = match self.launcher.processes(session) {
            Ok(p) => p.len() as u32,
            Err(e) => {
                keep(Err(e));
                0
            }
        };
        let swept = match self.launcher.sweep(session) {
            Ok(n) => n,
            Err(e) => {
                keep(Err(e));
                0
            }
        };
        let teardown = match self.launcher.teardown(session) {
            Ok(t) => t,
            Err(e) => {
                keep(Err(e));
                TeardownReport::default()
            }
        };
        let millis = self.clock.now_ms().saturating_sub(started);
        self.sessions.remove(session);
        self.log(AuditEvent::EmergencyStop {
            session: session.to_string(),
            trigger: trigger.to_string(),
            millis_to_clear: millis,
            survivors_after_hard_stop: survivors,
            swept,
        })?;
        self.log(AuditEvent::SessionEnded {
            session: session.to_string(),
        })?;
        if let Some(e) = first_error {
            return Err(SessionError::Launch(e));
        }
        Ok(StopReport {
            session: session.to_string(),
            millis_to_clear: millis,
            exited_on_soft_stop: exited,
            survivors_after_hard_stop: survivors,
            swept,
            teardown,
        })
    }

    /// Stop every session (the hotkey and the tray button call this).
    pub fn stop_all(&mut self, trigger: &str) -> Vec<Result<StopReport, SessionError>> {
        let ids: Vec<String> = self.sessions.keys().cloned().collect();
        ids.iter()
            .map(|id| self.emergency_stop(id, trigger))
            .collect()
    }
}
