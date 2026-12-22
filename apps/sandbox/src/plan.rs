//! Turns a validated profile into the concrete settings a Windows launcher
//! applies. Pure data, so every rule is testable on Linux.
//!
//! Constant values are the documented Win32 values (winnt.h), copied here so
//! the plan does not depend on `windows-sys` and can be checked on any OS.
//! `tests/plan.rs` and the Windows backend's tests compare them.

use crate::policy::{FsAccess, GpuChoice, NetworkPolicy, Profile, ProfileKind};
use serde::{Deserialize, Serialize};

pub const JOB_OBJECT_UILIMIT_HANDLES: u32 = 0x0000_0001;
pub const JOB_OBJECT_UILIMIT_READCLIPBOARD: u32 = 0x0000_0002;
pub const JOB_OBJECT_UILIMIT_WRITECLIPBOARD: u32 = 0x0000_0004;
pub const JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS: u32 = 0x0000_0008;
pub const JOB_OBJECT_UILIMIT_DISPLAYSETTINGS: u32 = 0x0000_0010;
pub const JOB_OBJECT_UILIMIT_GLOBALATOMS: u32 = 0x0000_0020;
pub const JOB_OBJECT_UILIMIT_DESKTOP: u32 = 0x0000_0040;
pub const JOB_OBJECT_UILIMIT_EXITWINDOWS: u32 = 0x0000_0080;

/// Every UI restriction except the clipboard pair, which depends on the grant.
pub const UI_RESTRICTIONS_BASE: u32 = JOB_OBJECT_UILIMIT_HANDLES
    | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS
    | JOB_OBJECT_UILIMIT_DISPLAYSETTINGS
    | JOB_OBJECT_UILIMIT_GLOBALATOMS
    | JOB_OBJECT_UILIMIT_DESKTOP
    | JOB_OBJECT_UILIMIT_EXITWINDOWS;

/// Settings for the session's Job Object.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobPlan {
    /// Hard-cap CPU rate in hundredths of a percent (20 % = 2000), as the
    /// JOBOBJECT_CPU_RATE_CONTROL_INFORMATION `CpuRate` field expects.
    pub cpu_rate: u32,
    pub job_memory_bytes: u64,
    pub active_process_limit: u32,
    pub ui_restrictions: u32,
    pub kill_on_job_close: bool,
    pub allow_breakaway: bool,
    pub die_on_unhandled_exception: bool,
    pub below_normal_priority: bool,
    pub net_bytes_per_sec: Option<u64>,
}

/// Which account the session runs as.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "name")]
pub enum AccountPlan {
    /// The persistent standard account for the Standard profile.
    Persistent(String),
    /// A new standard account created for one session and deleted after it.
    Throwaway(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntegrityLevel {
    Low,
    Medium,
}

/// Token restrictions applied on top of the account's own token.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenPlan {
    pub account: AccountPlan,
    pub integrity: IntegrityLevel,
    /// CreateRestrictedToken DISABLE_MAX_PRIVILEGE: drop every privilege but
    /// SeChangeNotifyPrivilege.
    pub disable_max_privilege: bool,
    /// Never true: the sandbox is never an administrator.
    pub administrator: bool,
}

/// Where processes live. The window station is never WinSta0.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationPlan {
    pub window_station: String,
    pub desktop: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FirewallAction {
    Allow,
    Block,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoteScope {
    /// Every address except 127.0.0.0/8 and ::1.
    NonLoopback,
}

/// One Windows Firewall block rule scoped to the session account's SID
/// (`New-NetFirewallRule -LocalUser`). Only block rules are planned: in
/// Windows Firewall a matching block rule wins over an allow rule, so
/// "block everything, then allow one thing" cannot be expressed per SID.
/// Loopback is therefore never firewalled here; the inference endpoint is
/// protected by its token instead (assumption A-32: Windows Firewall does not
/// filter loopback for desktop processes).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirewallRule {
    pub outbound: bool,
    pub action: FirewallAction,
    pub remote: RemoteScope,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AclGrant {
    pub path: String,
    pub write: bool,
    /// Label the folder Low integrity so a Low-IL process may write there.
    pub low_integrity_label: bool,
}

/// Everything a launcher needs for one session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchPlan {
    pub session: String,
    pub job: JobPlan,
    pub token: TokenPlan,
    pub station: StationPlan,
    pub firewall: Vec<FirewallRule>,
    pub acl: Vec<AclGrant>,
    /// Start programs in an AppContainer that can open only `acl`.
    pub contain_files: bool,
    pub gpu: GpuChoice,
    pub egress_proxy_port: Option<u16>,
    pub inference_port: Option<u16>,
}

/// Ports the broker owns on loopback. Recorded in the plan so tools and the
/// agent get the right endpoints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrokerPorts {
    pub egress_proxy: u16,
    pub inference: u16,
}

pub const PERSISTENT_ACCOUNT: &str = "sandbox-agent";

/// Build the plan. Call `Profile::validate` first; this function assumes a
/// valid profile and never loosens it.
pub fn plan(profile: &Profile, session: &str, ports: BrokerPorts) -> LaunchPlan {
    let strict = profile.kind == ProfileKind::Strict;
    let mut ui = UI_RESTRICTIONS_BASE;
    if !profile.clipboard {
        ui |= JOB_OBJECT_UILIMIT_READCLIPBOARD | JOB_OBJECT_UILIMIT_WRITECLIPBOARD;
    }
    let job = JobPlan {
        cpu_rate: u32::from(profile.caps.cpu_percent) * 100,
        job_memory_bytes: u64::from(profile.caps.memory_mib) * 1024 * 1024,
        active_process_limit: profile.caps.max_processes,
        ui_restrictions: ui,
        kill_on_job_close: true,
        allow_breakaway: false,
        die_on_unhandled_exception: true,
        below_normal_priority: true,
        net_bytes_per_sec: profile.caps.net_bytes_per_sec,
    };
    let account = if strict {
        AccountPlan::Throwaway(format!("sandbox-strict-{}", short_id(session)))
    } else {
        AccountPlan::Persistent(PERSISTENT_ACCOUNT.to_string())
    };
    let token = TokenPlan {
        account,
        integrity: if strict {
            IntegrityLevel::Low
        } else {
            IntegrityLevel::Medium
        },
        disable_max_privilege: true,
        administrator: false,
    };
    let station = StationPlan {
        window_station: format!("Sandbox-{}", short_id(session)),
        desktop: "Default".to_string(),
    };

    let mut firewall = Vec::new();
    // Allowlist mode: the broker's egress proxy, which runs under the broker's
    // account, makes the real connections; the sandbox account only needs
    // loopback to reach it.
    if profile.network != NetworkPolicy::On {
        firewall.push(FirewallRule {
            outbound: true,
            action: FirewallAction::Block,
            remote: RemoteScope::NonLoopback,
            reason: match profile.network {
                NetworkPolicy::Allowlist(_) => "only the loopback egress proxy may be used".into(),
                _ => "network off".into(),
            },
        });
    }
    firewall.push(FirewallRule {
        outbound: false,
        action: FirewallAction::Block,
        remote: RemoteScope::NonLoopback,
        reason: "sandbox listeners are never reachable from other machines".into(),
    });

    let acl = profile
        .fs
        .iter()
        .map(|g| AclGrant {
            path: g.path.clone(),
            write: g.access == FsAccess::Write,
            low_integrity_label: strict && g.access == FsAccess::Write,
        })
        .collect();

    LaunchPlan {
        session: session.to_string(),
        job,
        token,
        station,
        firewall,
        acl,
        contain_files: profile.contain_files,
        gpu: profile.gpu,
        egress_proxy_port: match profile.network {
            NetworkPolicy::Allowlist(_) => Some(ports.egress_proxy),
            _ => None,
        },
        inference_port: profile.inference.then_some(ports.inference),
    }
}

fn short_id(session: &str) -> String {
    session
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(8)
        .collect::<String>()
        .to_ascii_lowercase()
}
