//! In-memory launcher and clock for tests on any OS. It models the parts of
//! Windows behaviour the design relies on: Job Object termination kills only
//! processes inside the job, a process can ignore the soft stop, and a process
//! started outside the job (for example by Task Scheduler) survives the hard
//! stop until the sweep.

use crate::launcher::{Clock, LaunchError, LaunchRequest, SandboxLauncher, TeardownReport};
use crate::plan::{JobPlan, LaunchPlan};
use std::cell::Cell;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FakeProcess {
    pub pid: u32,
    pub program: String,
    pub args: Vec<String>,
    pub in_job: bool,
    pub ignores_soft_stop: bool,
}

#[derive(Clone, Debug, Default)]
pub struct FakeSession {
    pub plan: Option<LaunchPlan>,
    pub job: Option<JobPlan>,
    pub processes: Vec<FakeProcess>,
    pub caps_updates: u32,
    pub torn_down: bool,
}

/// Records every call; behaviour is controlled by the public fields.
#[derive(Debug, Default)]
pub struct FakeLauncher {
    pub sessions: BTreeMap<String, FakeSession>,
    next_pid: u32,
    /// Next spawned process ignores the soft stop.
    pub next_ignores_soft_stop: bool,
    /// Fail `hard_stop` with this message (to test that later steps still run).
    pub fail_hard_stop: Option<String>,
    pub calls: Vec<String>,
}

impl FakeLauncher {
    pub fn new() -> Self {
        Self {
            next_pid: 1000,
            ..Self::default()
        }
    }

    /// Simulate a process the sandbox account started outside the job.
    pub fn add_escaped_process(&mut self, session: &str, program: &str) -> u32 {
        self.next_pid += 1;
        let pid = self.next_pid;
        self.sessions
            .entry(session.to_string())
            .or_default()
            .processes
            .push(FakeProcess {
                pid,
                program: program.to_string(),
                args: vec![],
                in_job: false,
                ignores_soft_stop: true,
            });
        pid
    }

    pub fn session(&self, id: &str) -> &FakeSession {
        &self.sessions[id]
    }

    fn get(&mut self, id: &str, op: &'static str) -> Result<&mut FakeSession, LaunchError> {
        self.sessions
            .get_mut(id)
            .ok_or_else(|| LaunchError::new(op, format!("no session {id}")))
    }
}

impl SandboxLauncher for FakeLauncher {
    fn prepare(&mut self, plan: &LaunchPlan) -> Result<(), LaunchError> {
        self.calls.push(format!("prepare {}", plan.session));
        let s = self.sessions.entry(plan.session.clone()).or_default();
        s.plan = Some(plan.clone());
        s.job = Some(plan.job.clone());
        Ok(())
    }

    fn spawn(&mut self, session: &str, request: &LaunchRequest) -> Result<u32, LaunchError> {
        self.calls
            .push(format!("spawn {session} {}", request.program));
        let ignores = std::mem::take(&mut self.next_ignores_soft_stop);
        self.next_pid += 1;
        let pid = self.next_pid;
        let s = self.get(session, "spawn")?;
        let limit = s
            .job
            .as_ref()
            .map(|j| j.active_process_limit)
            .unwrap_or(u32::MAX);
        let active = s.processes.iter().filter(|p| p.in_job).count() as u32;
        if active >= limit {
            return Err(LaunchError::new("spawn", "active process limit reached"));
        }
        s.processes.push(FakeProcess {
            pid,
            program: request.program.clone(),
            args: request.args.clone(),
            in_job: true,
            ignores_soft_stop: ignores,
        });
        Ok(pid)
    }

    fn update_caps(&mut self, session: &str, job: &JobPlan) -> Result<(), LaunchError> {
        self.calls
            .push(format!("update_caps {session} cpu_rate={}", job.cpu_rate));
        let s = self.get(session, "update_caps")?;
        s.job = Some(job.clone());
        s.caps_updates += 1;
        Ok(())
    }

    fn processes(&self, session: &str) -> Result<Vec<u32>, LaunchError> {
        Ok(self
            .sessions
            .get(session)
            .map(|s| {
                s.processes
                    .iter()
                    .filter(|p| p.in_job)
                    .map(|p| p.pid)
                    .collect()
            })
            .unwrap_or_default())
    }

    fn soft_stop(&mut self, session: &str) -> Result<(), LaunchError> {
        self.calls.push(format!("soft_stop {session}"));
        let s = self.get(session, "soft_stop")?;
        s.processes.retain(|p| p.ignores_soft_stop);
        Ok(())
    }

    fn hard_stop(&mut self, session: &str) -> Result<(), LaunchError> {
        self.calls.push(format!("hard_stop {session}"));
        if let Some(msg) = self.fail_hard_stop.clone() {
            return Err(LaunchError::new("hard_stop", msg));
        }
        let s = self.get(session, "hard_stop")?;
        s.processes.retain(|p| !p.in_job);
        Ok(())
    }

    fn sweep(&mut self, session: &str) -> Result<u32, LaunchError> {
        self.calls.push(format!("sweep {session}"));
        let s = self.get(session, "sweep")?;
        let n = s.processes.len() as u32;
        s.processes.clear();
        Ok(n)
    }

    fn teardown(&mut self, session: &str) -> Result<TeardownReport, LaunchError> {
        self.calls.push(format!("teardown {session}"));
        let s = self.get(session, "teardown")?;
        s.torn_down = true;
        let plan = s.plan.clone();
        Ok(match plan {
            Some(p) => TeardownReport {
                acl_grants_removed: p.acl.len() as u32,
                firewall_rules_removed: p.firewall.len() as u32,
                account_deleted: matches!(p.token.account, crate::plan::AccountPlan::Throwaway(_)),
            },
            None => TeardownReport::default(),
        })
    }
}

/// Manual clock: `sleep_ms` advances time instead of sleeping.
#[derive(Debug, Default)]
pub struct FakeClock {
    now: Cell<u64>,
}

impl FakeClock {
    pub fn at(ms: u64) -> Self {
        Self { now: Cell::new(ms) }
    }
    pub fn advance(&self, ms: u64) {
        self.now.set(self.now.get() + ms);
    }
}

impl Clock for FakeClock {
    fn now_ms(&self) -> u64 {
        self.now.get()
    }
    fn sleep_ms(&self, ms: u64) {
        self.advance(ms);
    }
}
