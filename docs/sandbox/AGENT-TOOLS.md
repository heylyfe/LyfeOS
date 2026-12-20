# Sandbox — agent tools

Small programs an AI agent can use *inside* a sandbox session: a headless browser, search and
query helpers, and MCP servers. Owner request (2026-12-20): add agent-friendly, lightweight
tools such as [Obscura](https://github.com/h4ckf0r0day/obscura), and search GitHub for similar
ones.

All facts were checked on 2026-12-20 from the upstream's own files (`LICENSE`, `Cargo.toml`,
README, release page) or crates.io metadata. Upstream claims about size and speed are quoted as
claims; **no tool has been run or benchmarked on the owner's PC.**

## Rules every tool must meet

| Rule | Why |
|---|---|
| Permissive licence (MIT, Apache-2.0, BSD, Unlicense). No GPL/LGPL/AGPL | Project rule: no GPL in the main binary; tools are separate processes, but LyfeOS may be shared or shipped, so copyleft tools stay out of the default set |
| Native Windows x86_64 build, single binary preferred | Works on Home, no WSL, no installer |
| No Python, no mandatory cloud, no account | Project rules |
| Runs as a child of the session | Same account, same Job Object caps, same emergency stop |
| Pinned by SHA-256 at install | The broker refuses a binary whose hash changed (`tools::verify_pin`) |
| Network only through the broker's egress proxy | Host allow-list, private and loopback addresses refused (`netallow.rs`) |
| Never in Git | Binaries are installed by the owner under `D:\LyfeOS\sandbox\tools\<id>\<version>\`, read-only to sandbox accounts |

## Shortlist

Footprint is the crates.io package size where available (source size, not binary size) or the
upstream's own claim. Maintenance is the last crates.io publish or release date seen.

| Tool | What the agent gets | URL | Version checked | Licence | Footprint | Maintenance | Windows | Call |
|---|---|---|---|---|---|---|---|---|
| **Obscura** | Headless browser with its own engine and V8; CDP server and an MCP server (`obscura mcp`, stdio) | https://github.com/h4ckf0r0day/obscura | Release **v0.2.4** (release page, 2026); workspace `Cargo.toml` still says `0.1.0` | Apache-2.0 (`LICENSE`, `Cargo.toml`) | README: Docker image ≈57 MB compressed; no binary size or memory figure given. To measure (OWNER-TESTS T1) | Active: releases v0.2.2 to v0.2.4 on the release page | README lists `obscura-x86_64-windows.zip` (x86_64 only) and a scoop package; asset not inspected | **Keep, optional.** Non-stealth build only; Standard profile with an allow-list; never in Strict |
| ripgrep | Fast text search | https://github.com/BurntSushi/ripgrep | 16.0.0 | Unlicense OR MIT | 237 KB crate | Published 2026-11-22 | Official Windows builds | **Keep** (default) |
| fd | Find files by name | https://github.com/sharkdp/fd | 10.5.2 | MIT OR Apache-2.0 | 144 KB crate | Published 2026-11-07 | Official Windows builds | **Keep** (default), `-x`/`-X` refused |
| jaq | JSON queries (jq clone in Rust) | https://github.com/01mf02/jaq | 3.2.0 | MIT | 25 KB crate | Published 2026-11-19 | Windows builds on releases | **Keep** (default) |
| ast-grep | Structural code search and rewrite | https://github.com/ast-grep/ast-grep | 0.51.4 | MIT | 123 KB crate | Published 2026-12-12 | Windows builds on releases | **Keep** (default) |
| difftastic | Syntax-aware diffs, to review agent changes | https://github.com/Wilfred/difftastic | 0.72.0 | MIT | 2.5 MB crate (many grammars) | Published 2026-10-29 | Windows builds on releases | **Keep** (Standard only) |
| rust-mcp-filesystem | Filesystem MCP server, read-only by default | https://github.com/rust-mcp-stack/rust-mcp-filesystem | 0.5.1 | MIT | 1.6 MB crate | Published 2026-12-05 | PowerShell installer and Windows packaging in repo | **Keep, optional.** Read-only; `--allow-write` refused (writes go through the workspace grant) |
| rmcp (MCP Rust SDK) | Library for our own tool gateway, not a tool | https://github.com/modelcontextprotocol/rust-sdk | 3.16.0 | Apache-2.0 | 849 KB crate | Published 2026-12-17 | Library | **Keep for later**: candidate for the broker's MCP gateway (phase S5). Not a dependency yet |
| probe (code search for agents) | Semantic-ish code search, MCP mode | https://github.com/probelabs/probe | crates.io `probe-code` 0.6.0 (2025-07) | Repo `LICENSE`: Apache-2.0; crates.io says MIT | 1.2 MB crate | crates.io copy is stale; current releases ship mostly through npm | Unclear | **Skip for now**: licence metadata disagrees and the maintained distribution needs Node |
| Lightpanda | Headless browser for agents (Zig, V8) | https://github.com/lightpanda-io/browser | `1.1.0-dev` (`build.zig.zon`) | **AGPL-3.0** (`LICENSE`) | Small (upstream claim) | Active | **Windows only through WSL2** (README) | **Skip**: AGPL and no native Windows build |
| Playwright MCP / headless Chrome | Full Chromium automation | https://github.com/microsoft/playwright-mcp | not checked | Apache-2.0 (Playwright); Chromium BSD | Large: Node plus a Chromium download | Active | Yes | **Fallback only**, not default: heavy, and `AGENTS.md` asks to avoid unnecessary Chromium |
| Python tools (markitdown, browser-use, …) | Various | — | — | — | — | — | — | **Skip**: project rule, no Python runtime |

## Obscura in detail

Checked from its own repository (treated as claims, not verified on Windows):

- Rust workspace, Apache-2.0, crates include `obscura-cdp`, `obscura-mcp` and `obscura-ssrf`.
- The CLI's bind address "Defaults to 127.0.0.1 (loopback only) for safety"
  (`crates/obscura-cli/src/main.rs`). Its Docker example uses a CDP token
  (`OBSCURA_CDP_TOKEN`) and warns that publishing the port exposes it on every interface.
- It blocks fetches to private/internal addresses by default; `--allow-private-network` turns
  that off.
- It describes itself as "Lightweight, stealthy" and has a global `--stealth` flag (fingerprint
  and, in `-stealth` builds, TLS impersonation). That is dual-use (evading bot detection) and not
  needed for development work. The default Windows archive and the scoop package have no stealth
  transport, but the flag still changes the fingerprint, so it is refused anyway.
- Its `SECURITY.md` says it "runs real, untrusted JavaScript from arbitrary web pages through
  V8", with a private disclosure process.

How the sandbox runs it:

1. The owner installs the **non-stealth** Windows archive under
   `D:\LyfeOS\sandbox\tools\obscura\v0.2.4\`; the broker records its SHA-256.
2. Only the Standard profile may list it, and only with `net.outbound = allowlist` (for
   example `docs.rs`, `*.github.com`). `Profile::validate` refuses it in Strict or with the
   network off.
3. The broker starts it as `obscura --proxy http://127.0.0.1:<egress proxy> mcp`, inside the
   session's Job Object, under the sandbox account. `--stealth`, `--allow-private-network`,
   `--host`, `--http`, `--identity`, `--v8-flags`, `--platform` and any agent-supplied `--proxy`
   are refused (`tools::build_args`). Upstream, `mcp --proxy` wins over the global flag and a
   saved `--identity` can turn stealth on, which is why both are refused. The broker must also start
   it with a clean environment (not implemented yet: `JobLauncher` inherits the caller's
   environment), because `OBSCURA_PROXY` and `OBSCURA_ALLOW_PRIVATE_NETWORK=1`
   would do the same as the flags (checked in `crates/obscura-cli/src/main.rs`).
4. The egress proxy enforces the allow-list and refuses private and loopback addresses even
   when an allowed name resolves to one (DNS rebinding), on top of Obscura's own SSRF block.
5. The audit log records `tool_started` / `tool_refused` and every `egress_refused`; page
   contents are never logged.
6. CPU, memory and process caps are the session's; the emergency stop kills it with the rest.

## How tools are exposed to an agent

```
 agent (in session) ──stdio──▶ tool process (same account, same Job Object)
        │                                │
        │                                └─ network tools: --proxy 127.0.0.1:<p>
        ▼                                                   │
  broker request pipe                                      ▼
  "request grant: tool obscura"            egress proxy (broker account)
        │                                   allow-list + private-IP refusal
        ▼                                                   │
  owner consent prompt (WinSta0)                            ▼
                                                        internet
```

- **Policy.** A profile lists tool ids; adding one mid-session is a `GrantRequest::Tool`,
  shown to the owner, logged, and refused outright for network tools in Strict.
- **Arguments.** Each catalogue entry lists flags that are always refused (`forbidden_args`).
- **Integrity.** Pin check before every start; a changed binary is refused and logged.
- **Network.** Network tools get the proxy injected first; the agent cannot override it.
- **Audit.** Tool start/refusal and egress refusals are hash-chained like every other event.

## Open points

- Verify Obscura's Windows archive (presence, size, signature) and measure its memory on the
  owner's PC (OWNER-TESTS T1–T3).
- Give `LaunchRequest` an explicit environment so tool processes never inherit the broker's.
- Decide later whether the broker exposes all tools through one MCP gateway built on `rmcp`
  (one place to log and rate-limit calls) or lets agents start tools directly.
- `rust-mcp-filesystem` "MCP Roots" support lets a client change allowed directories; it is
  off by default upstream and must stay off.
