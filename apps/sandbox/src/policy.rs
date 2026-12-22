//! Sandbox profiles and the rules every profile must obey.
//!
//! A profile is pure data. Nothing here touches the operating system; `plan.rs`
//! turns a validated profile into the concrete Windows settings.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Which kind of sandbox session this is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileKind {
    /// Own repositories: persistent `sandbox-agent` account, network by grant.
    Standard,
    /// Untrusted code: throwaway account, Low integrity, no network, no GPU.
    Strict,
}

/// GPU the sandbox may use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GpuChoice {
    /// Software rendering only.
    None,
    /// The integrated GPU (minimum-power preference).
    Igpu,
    /// The discrete GPU. Session grant only, never in gaming mode.
    Dgpu,
}

/// Outbound network policy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "mode", content = "hosts")]
pub enum NetworkPolicy {
    /// No outbound traffic at all.
    Off,
    /// Outbound only through the broker's egress proxy, to these hosts.
    /// `*.example.com` matches subdomains only.
    Allowlist(Vec<String>),
    /// Any outbound host (still through the per-account firewall rules).
    On,
}

/// Access to one filesystem path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FsAccess {
    Read,
    Write,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FsGrant {
    pub path: String,
    pub access: FsAccess,
}

/// Resource caps. CPU is a percentage of the whole machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Caps {
    pub cpu_percent: u8,
    pub memory_mib: u32,
    pub max_processes: u32,
    /// Outbound bandwidth cap in bytes per second; `None` means no cap.
    pub net_bytes_per_sec: Option<u64>,
}

impl Caps {
    pub const STANDARD: Caps = Caps {
        cpu_percent: 50,
        memory_mib: 4096,
        max_processes: 256,
        net_bytes_per_sec: None,
    };
    pub const STRICT: Caps = Caps {
        cpu_percent: 25,
        memory_mib: 2048,
        max_processes: 128,
        net_bytes_per_sec: Some(0),
    };
    pub const GAMING_STANDARD_CPU: u8 = 10;
    pub const GAMING_STRICT_CPU: u8 = 5;
    pub const GAMING_NET_BYTES_PER_SEC: u64 = 2 * 1024 * 1024;
}

/// A complete sandbox profile.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub kind: ProfileKind,
    pub caps: Caps,
    pub gpu: GpuChoice,
    pub network: NetworkPolicy,
    /// Loopback-only inference endpoint of the host AI service, protected by a
    /// per-session token.
    pub inference: bool,
    pub clipboard: bool,
    pub fs: Vec<FsGrant>,
    /// Keep the program out of every file that `fs` does not name, with an
    /// AppContainer. Needs no separate account.
    #[serde(default)]
    pub contain_files: bool,
    /// Agent tools (by catalogue id) this profile may start.
    pub tools: Vec<String>,
}

impl Profile {
    /// Default profile for T3 Code and agents on the owner's own repositories.
    pub fn standard(name: &str, worktree: &str) -> Profile {
        Profile {
            name: name.to_string(),
            kind: ProfileKind::Standard,
            caps: Caps::STANDARD,
            gpu: GpuChoice::Igpu,
            network: NetworkPolicy::Off,
            inference: true,
            clipboard: false,
            fs: vec![FsGrant {
                path: worktree.to_string(),
                access: FsAccess::Write,
            }],
            contain_files: false,
            tools: vec![
                "ripgrep".into(),
                "fd".into(),
                "jaq".into(),
                "ast-grep".into(),
                "difftastic".into(),
            ],
        }
    }

    /// Default profile for untrusted code. `source` is shared read-only,
    /// `scratch` is the only writable path.
    pub fn strict(name: &str, source: &str, scratch: &str) -> Profile {
        Profile {
            name: name.to_string(),
            kind: ProfileKind::Strict,
            caps: Caps::STRICT,
            gpu: GpuChoice::None,
            network: NetworkPolicy::Off,
            inference: false,
            clipboard: false,
            fs: vec![
                FsGrant {
                    path: source.to_string(),
                    access: FsAccess::Read,
                },
                FsGrant {
                    path: scratch.to_string(),
                    access: FsAccess::Write,
                },
            ],
            contain_files: false,
            tools: vec![
                "ripgrep".into(),
                "fd".into(),
                "jaq".into(),
                "ast-grep".into(),
            ],
        }
    }

    /// Caps and grants while the owner is gaming. Never loosens anything.
    pub fn for_gaming_mode(&self) -> Profile {
        let mut p = self.clone();
        let gaming_cpu = match self.kind {
            ProfileKind::Standard => Caps::GAMING_STANDARD_CPU,
            ProfileKind::Strict => Caps::GAMING_STRICT_CPU,
        };
        p.caps.cpu_percent = p.caps.cpu_percent.min(gaming_cpu);
        p.caps.net_bytes_per_sec = Some(match p.caps.net_bytes_per_sec {
            Some(n) => n.min(Caps::GAMING_NET_BYTES_PER_SEC),
            None => Caps::GAMING_NET_BYTES_PER_SEC,
        });
        if p.gpu == GpuChoice::Dgpu {
            p.gpu = GpuChoice::Igpu;
        }
        p
    }

    /// Checks every rule. An empty list means the profile may be used.
    pub fn validate(&self) -> Vec<PolicyViolation> {
        let mut v = Vec::new();
        if self.name.trim().is_empty() {
            v.push(PolicyViolation::EmptyName);
        }
        if self.caps.cpu_percent == 0 || self.caps.cpu_percent > 100 {
            v.push(PolicyViolation::CpuOutOfRange(self.caps.cpu_percent));
        }
        if self.caps.memory_mib < 256 {
            v.push(PolicyViolation::MemoryTooSmall(self.caps.memory_mib));
        }
        if self.caps.max_processes == 0 {
            v.push(PolicyViolation::NoProcessesAllowed);
        }
        if let NetworkPolicy::Allowlist(hosts) = &self.network {
            for h in hosts {
                if !crate::netallow::is_valid_pattern(h) {
                    v.push(PolicyViolation::BadHostPattern(h.clone()));
                }
            }
        }
        for g in &self.fs {
            if !is_absolute_windows_or_unix(&g.path) {
                v.push(PolicyViolation::RelativePath(g.path.clone()));
            }
            if is_drive_or_fs_root(&g.path) {
                v.push(PolicyViolation::WholeDrive(g.path.clone()));
            }
        }
        if self.kind == ProfileKind::Strict {
            if self.network != NetworkPolicy::Off {
                v.push(PolicyViolation::StrictNetwork);
            }
            if self.gpu != GpuChoice::None {
                v.push(PolicyViolation::StrictGpu);
            }
            if self.clipboard {
                v.push(PolicyViolation::StrictClipboard);
            }
            let writable = self
                .fs
                .iter()
                .filter(|g| g.access == FsAccess::Write)
                .count();
            if writable > 1 {
                v.push(PolicyViolation::StrictMultipleWritablePaths(writable));
            }
            if self.caps.cpu_percent > Caps::STRICT.cpu_percent
                || self.caps.memory_mib > Caps::STRICT.memory_mib
                || self.caps.max_processes > Caps::STRICT.max_processes
            {
                v.push(PolicyViolation::StrictCapsAboveDefault);
            }
        }
        for id in &self.tools {
            match crate::tools::catalogue().iter().find(|t| t.id == id) {
                None => v.push(PolicyViolation::UnknownTool(id.clone())),
                Some(t) => {
                    if self.kind == ProfileKind::Strict && t.needs_network {
                        v.push(PolicyViolation::StrictNetworkTool(id.clone()));
                    }
                    if t.needs_network && self.network == NetworkPolicy::Off {
                        v.push(PolicyViolation::ToolNeedsNetwork(id.clone()));
                    }
                }
            }
        }
        v
    }
}

/// Why a profile or grant was refused.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "rule", content = "detail")]
pub enum PolicyViolation {
    EmptyName,
    CpuOutOfRange(u8),
    MemoryTooSmall(u32),
    NoProcessesAllowed,
    BadHostPattern(String),
    RelativePath(String),
    WholeDrive(String),
    StrictNetwork,
    StrictGpu,
    StrictClipboard,
    StrictMultipleWritablePaths(usize),
    StrictCapsAboveDefault,
    StrictNetworkTool(String),
    UnknownTool(String),
    ToolNeedsNetwork(String),
}

impl fmt::Display for PolicyViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

fn is_absolute_windows_or_unix(p: &str) -> bool {
    let b = p.as_bytes();
    let drive = b.len() >= 3
        && b[0].is_ascii_alphabetic()
        && b[1] == b':'
        && (b[2] == b'\\' || b[2] == b'/');
    drive || p.starts_with('/') || p.starts_with("\\\\")
}

fn is_drive_or_fs_root(p: &str) -> bool {
    let t = p.trim_end_matches(['\\', '/']);
    t.is_empty() || (t.len() == 2 && t.as_bytes()[1] == b':')
}
