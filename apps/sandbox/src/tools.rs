//! Agent tools: small separately-run programs an agent may use inside a
//! sandbox session. Nothing is bundled or downloaded by this crate; the owner
//! installs a tool, the broker checks its SHA-256 pin, and the tool runs as a
//! child of the session (same account, same Job Object, same caps).
//!
//! The catalogue records the upstream facts checked on 2026-12-20. See
//! `docs/sandbox/AGENT-TOOLS.md` for sources and the keep/skip reasoning.

use crate::policy::{NetworkPolicy, Profile};
use sha2::{Digest, Sha256};

/// How the agent talks to the tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolTransport {
    /// Run once per call, arguments in, stdout out.
    Cli,
    /// Model Context Protocol over stdin/stdout.
    McpStdio,
    /// Chrome DevTools Protocol on a loopback port.
    CdpLoopback,
}

/// One catalogue entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolManifest {
    pub id: &'static str,
    pub purpose: &'static str,
    pub url: &'static str,
    /// Version recorded at review time. Installs must pin an exact build.
    pub reviewed_version: &'static str,
    pub licence: &'static str,
    pub transport: ToolTransport,
    pub needs_network: bool,
    /// Arguments the broker always refuses, matched exactly or as `flag=…`.
    pub forbidden_args: &'static [&'static str],
}

const OBSCURA_FORBIDDEN: &[&str] = &[
    // Anti-detection mode: dual-use, not needed for development work.
    "--stealth",
    // Would turn off its built-in block of private/internal addresses.
    "--allow-private-network",
    // Would let it listen beyond loopback; its default is 127.0.0.1.
    "--host",
    // The broker sets the proxy itself; the agent may not replace it. The
    // `mcp` and `serve` subcommands also take their own --proxy, which wins
    // over the global one upstream, so it is refused in every position.
    "--proxy",
    // A saved identity can switch stealth on and carry its own proxy.
    "--identity",
    // Raw V8 engine flags.
    "--v8-flags",
    // Serves MCP over HTTP; loopback is not firewalled, so stdio only.
    "--http",
    // Platform the stealth identity claims; only meaningful with stealth.
    "--platform",
];

const FS_MCP_FORBIDDEN: &[&str] = &[
    // Read-only is its default; writing goes through the workspace grant only.
    "--allow-write",
    "-w",
];

/// Reviewed tools. Ids are stable; profiles refer to them.
pub fn catalogue() -> &'static [ToolManifest] {
    &[
        ToolManifest {
            id: "ripgrep",
            purpose: "Fast text search in the workspace",
            url: "https://github.com/BurntSushi/ripgrep",
            reviewed_version: "16.0.0",
            licence: "Unlicense OR MIT",
            transport: ToolTransport::Cli,
            needs_network: false,
            forbidden_args: &["--pre"],
        },
        ToolManifest {
            id: "fd",
            purpose: "Find files by name",
            url: "https://github.com/sharkdp/fd",
            reviewed_version: "10.5.2",
            licence: "MIT OR Apache-2.0",
            transport: ToolTransport::Cli,
            needs_network: false,
            // -x / -X run arbitrary commands per result.
            forbidden_args: &["-x", "--exec", "-X", "--exec-batch"],
        },
        ToolManifest {
            id: "jaq",
            purpose: "JSON queries (jq clone in Rust)",
            url: "https://github.com/01mf02/jaq",
            reviewed_version: "3.2.0",
            licence: "MIT",
            transport: ToolTransport::Cli,
            needs_network: false,
            forbidden_args: &[],
        },
        ToolManifest {
            id: "ast-grep",
            purpose: "Structural code search and rewrite",
            url: "https://github.com/ast-grep/ast-grep",
            reviewed_version: "0.51.4",
            licence: "MIT",
            transport: ToolTransport::Cli,
            needs_network: false,
            forbidden_args: &[],
        },
        ToolManifest {
            id: "difftastic",
            purpose: "Syntax-aware diffs for reviewing agent changes",
            url: "https://github.com/Wilfred/difftastic",
            reviewed_version: "0.72.0",
            licence: "MIT",
            transport: ToolTransport::Cli,
            needs_network: false,
            forbidden_args: &[],
        },
        ToolManifest {
            id: "rust-mcp-filesystem",
            purpose: "Read-only filesystem MCP server over the workspace",
            url: "https://github.com/rust-mcp-stack/rust-mcp-filesystem",
            reviewed_version: "0.5.1",
            licence: "MIT",
            transport: ToolTransport::McpStdio,
            needs_network: false,
            forbidden_args: FS_MCP_FORBIDDEN,
        },
        ToolManifest {
            id: "obscura",
            purpose: "Lightweight headless browser for agents (CDP and MCP)",
            url: "https://github.com/h4ckf0r0day/obscura",
            reviewed_version: "v0.2.4",
            licence: "Apache-2.0",
            transport: ToolTransport::McpStdio,
            needs_network: true,
            forbidden_args: OBSCURA_FORBIDDEN,
        },
    ]
}

/// Look up a catalogue entry.
pub fn find(id: &str) -> Option<&'static ToolManifest> {
    catalogue().iter().find(|t| t.id == id)
}

/// Why a tool launch was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolError {
    UnknownTool(String),
    NotInProfile(String),
    ForbiddenArgument {
        tool: String,
        arg: String,
    },
    NeedsNetwork(String),
    PinMismatch {
        tool: String,
        expected: String,
        actual: String,
    },
    BadPin(String),
}

/// Lower-case hex SHA-256 of a tool binary.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Compare a binary with the pin recorded when the owner installed it.
pub fn verify_pin(tool: &str, bytes: &[u8], expected_hex: &str) -> Result<(), ToolError> {
    let expected = expected_hex.trim().to_ascii_lowercase();
    if expected.len() != 64 || !expected.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(ToolError::BadPin(tool.to_string()));
    }
    let actual = sha256_hex(bytes);
    if actual == expected {
        Ok(())
    } else {
        Err(ToolError::PinMismatch {
            tool: tool.to_string(),
            expected,
            actual,
        })
    }
}

/// Build the final argument list for a tool in a session. Refuses tools the
/// profile does not list, forbidden flags, and network tools without network.
/// For network tools, the broker's egress proxy is always injected first.
pub fn build_args(
    profile: &Profile,
    tool_id: &str,
    agent_args: &[String],
    proxy_port: u16,
) -> Result<Vec<String>, ToolError> {
    let tool = find(tool_id).ok_or_else(|| ToolError::UnknownTool(tool_id.to_string()))?;
    if !profile.tools.iter().any(|t| t == tool_id) {
        return Err(ToolError::NotInProfile(tool_id.to_string()));
    }
    for arg in agent_args {
        let flag = arg.split('=').next().unwrap_or(arg);
        if tool.forbidden_args.contains(&flag) {
            return Err(ToolError::ForbiddenArgument {
                tool: tool_id.to_string(),
                arg: arg.clone(),
            });
        }
    }
    let mut args = Vec::new();
    if tool.needs_network {
        if profile.network == NetworkPolicy::Off {
            return Err(ToolError::NeedsNetwork(tool_id.to_string()));
        }
        args.push("--proxy".to_string());
        args.push(format!("http://127.0.0.1:{proxy_port}"));
    }
    args.extend(agent_args.iter().cloned());
    Ok(args)
}
