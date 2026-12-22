# Tern technical research

**Status:** research only; no application code or roadmap changes

**Research snapshot:** 2026-12-22T17:54:41Z

**Primary question:** which Tern ideas could make LyfeOS Workspaces persistent and capable without turning LyfeOS into a second, monolithic IDE?

## 1. Scope, revisions, and evidence rules

This report distinguishes four kinds of statement:

- **[Verified]** — checked against the pinned source, manifest, license, protocol implementation, or checked-in benchmark artifact. “Verified” does not mean executed on Windows.
- **[Interpretation]** — an architectural consequence drawn from those facts.
- **[Recommendation]** — a proposed LyfeOS decision, not an existing LyfeOS capability.
- **[Open]** — a question that the inspected evidence does not answer.

### Reviewed revisions

| Subject | Revision | Why it matters |
|---|---|---|
| Tern | [`5469cf783ef37901c43b1e089309afcd369fa484`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484), `ci: separated sdk publishes by registry`, 2026-12-22 | All Tern source and license claims below pin this tree. |
| LyfeOS owner-document `main` | [`d763fa2404cab2233431017c0d5bc91ebe3263ee`](https://github.com/heylyfe/LyfeOS/tree/d763fa2404cab2233431017c0d5bc91ebe3263ee) | Roadmap, design, architecture, and third-party policy. This branch is intentionally much smaller than the implementation aggregate. |
| LyfeOS implementation aggregate `vibe/main` | [`7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df`](https://github.com/heylyfe/LyfeOS/tree/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df) | Actual Workspaces, Terminal, Notepad, Sandbox, JARVIS, shared UI, and integration contracts. |
| Workspaces PR #146 | [`98ae83a747a89263f48201e96449df2fd64d209e`](https://github.com/heylyfe/LyfeOS/tree/98ae83a747a89263f48201e96449df2fd64d209e), open against `vibe/main` | Current setup-card window; not merged at the snapshot. |
| Sandbox PR #145 | [`2ed5fe3a97c674f9da878984364ada784a60911a`](https://github.com/heylyfe/LyfeOS/tree/2ed5fe3a97c674f9da878984364ada784a60911a), open against `vibe/main` | Current Sandbox window; not merged at the snapshot. |

[`docs/VIBE-MAIN.md`](https://github.com/heylyfe/LyfeOS/blob/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df/docs/VIBE-MAIN.md) says `vibe/main` combines `main` with draft PRs and feature branches while `main` remains untouched. Claims about implementation therefore cite `vibe/main`; claims about the older owner roadmap cite `main`. In particular, local `main` still defers JARVIS, while `vibe/main` records the owner's later decision that phases are priorities, not limits, and that the JARVIS prototype is active. These are different branch states, not a contradiction to hide.

### What was and was not executed

**[Verified]** The Tern and LyfeOS trees, source, manifests, protocol documents, PR metadata, and checked-in benchmark results were inspected. No Tern or LyfeOS application was built or run for this research; no benchmark, physical Windows test, Narrator test, multi-monitor test, anti-cheat test, remote listener, relay, STUN query, UPnP request, or agent process was started. Performance numbers below are attributed to their original artifacts, not reproduced here.

## 2. Executive findings

1. **[Verified] Tern is much more than a terminal emulator.** It combines a session daemon, terminal core, retained CSS UI toolkit, GPU compositor, native surface renderer, Luau plugin system, ACP client, editor/LSP, Git, browser, database, notebook, board, remote access, and screen sharing.
2. **[Verified] Its persistence is real but narrower than “all work survives.”** A running daemon preserves panes when windows close. After a daemon restart, arbitrary builds, servers, and scripts are not resumed; recognized programs may be relaunched, other panes become login shells, restored TSP views become closed/read-only history, and screen surfaces do not return.
3. **[Verified] TSP is a terminal/pty protocol, not a general application IPC bus.** Its transport, screen anchoring, ConPTY workarounds, credits, snapshots, and renderer are deliberately connected.
4. **[Interpretation] The valuable reusable ideas are stable node IDs, atomic incremental frames, backpressure, visibility awareness, settling/retention, capability-scoped content, and explicit persistence boundaries.** Adopting the wire protocol unchanged would import the wrong infrastructure into LyfeOS.
5. **[Verified] Tern already has Windows implementations:** ConPTY, Direct3D 11, WebView2, named pipes, AccessKit/UI Automation, and reduced-motion/contrast preferences. **[Open]** Their actual behavior and cost on LyfeOS's Ryzen 5 9600X / RX 9060 XT 16 GB / 16 GB DDR5 target were not measured.
6. **[Verified] Tern's own UI benchmarks do not establish that the full application is lightweight on Windows.** They are warm-start, unthrottled StencilKit workload comparisons on Linux and macOS, with substantial noise and no full daemon/plugin/terminal workload.
7. **[Verified] Tern and its SDKs are MIT-licensed, but the distribution contains separately licensed dependencies and assets, including MPL-2.0 components.** Root MIT permission is not a blanket clearance for every file or dependency.
8. **[Recommendation] Do not import Tern wholesale.** Use it as evidence for a small project-session contract and, only if a measured need appears, a new LyfeOS-owned panel protocol. Keep Terminal, Notepad, Explorer, Sandbox, JARVIS, Packages, Brave, Argus/Monitor, and Resource Engine as the owners of their existing domains. The detailed comparison and roadmap are in [TERN_ARCHITECTURE_COMPARISON.md](TERN_ARCHITECTURE_COMPARISON.md) and [TERN_INTEGRATION_ROADMAP.md](TERN_INTEGRATION_ROADMAP.md).

## 3. Application architecture

### 3.1 Crate and process map

**[Verified]** The root [`Cargo.toml`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/Cargo.toml) defines a large Rust workspace with `lib/*`, `app/*`, and `sdk/rust`. The important boundaries are:

| Area | Implementation | Verified role |
|---|---|---|
| Desktop application | [`app/tern`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/app/tern) | Windows, session daemon, blocks, settings, CLI, restore/state, remote and feature integration. |
| Terminal core | [`lib/term`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/lib/term) | UI-independent terminal model, PTY/ConPTY, VT parsing, grid/scrollback, TSP documents and screen routing. |
| Terminal drawing | [`lib/termview`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/lib/termview) | Terminal-grid rendering, separate from terminal state. |
| Native TSP renderer | [`app/tern-surface`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/app/tern-surface) | Turns TSP documents into retained `stencil-ui` elements and behavior. |
| UI stack | [`lib/ui`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/lib/ui), [`lib/layout`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/lib/layout), [`lib/css`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/lib/css), [`lib/text`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/lib/text) | Retained document tree, CSS cascade, layout, painting, text, input, animation, and accessibility. |
| Graphics | [`lib/gfx`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/lib/gfx) | GPU renderer/compositor; Metal, Direct3D 11, Vulkan, OpenGL, and WebGPU backends are present in the source/manifests. |
| Platform | [`lib/platform`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/lib/platform) | Native windows and platform services, including Win32, WebView2, and AccessKit's Windows UI Automation adapter. |
| Plugins | [`app/tern-plugins`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/app/tern-plugins) | Luau packages, host/window VMs, capabilities, plugin blocks, resource budgets. |
| ACP | [`lib/acp`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/lib/acp) | UI-free Agent Client Protocol client, agent catalog/install/launch, JSON-RPC and host tools. |
| SDKs | [`sdk`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/sdk) | Rust, Python, Go, and TypeScript TSP implementations plus Luau examples. |
| Other engines | [`lib/git`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/lib/git), [`lib/board`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/lib/board), [`lib/db`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/lib/db), [`lib/notebook`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/lib/notebook), [`lib/webview`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/lib/webview) | UI-free or platform-adjacent engines for their respective surfaces. |

**[Verified]** [`docs/src/concepts/architecture.md`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/docs/src/concepts/architecture.md) and the daemon implementation describe a per-user session daemon that owns authoritative panes/screens. Windows attach and mirror them. Sessions contain tabs; tabs contain blocks/panes arranged in splits. The daemon is reached by a Unix socket on Unix and a named pipe on Windows.

**[Interpretation]** This is a client/daemon architecture with authoritative host state, not merely a GUI attached to child shells. That enables window detach/re-attach and multi-view mirroring, but also creates a persistent per-user service, snapshot format, synchronization domain, lifecycle policy, and security boundary that LyfeOS would have to own if copied.

### 3.2 Persistence and restore: exact behavior

The strongest evidence is [`app/tern/src/daemon/state.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/app/tern/src/daemon/state.rs), especially its module documentation, `Store`, `seed`, `relaunch`, `typed_reopen`, and `restartable` logic, plus [`lib/term/src/screen/surface.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/lib/term/src/screen/surface.rs) and [`docs/src/protocol/operations.md`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/docs/src/protocol/operations.md).

**[Verified]**

- Closing a window does not end the daemon's programs. A later window receives snapshots of the authoritative screens and surfaces.
- State is saved under the user's state directory (`%LOCALAPPDATA%\Tern` on Windows), with a manifest and incremental compressed per-pane shards. Output saves are throttled; the documented constants include a 10-second output-save interval, 2 MiB compressed scrollback per pane, and a 64 MiB total save cap.
- After a daemon restart, saved panes start afresh in their last directory and size with saved screen/scrollback as history. A shell at its prompt becomes a new login shell; its old partial prompt is not carried into the new process.
- Programs can report a resume command through OSC 7577. Recognized agent sessions can be resumed through their own session handles. Recognized interactive programs such as terminal editors, monitors, and pagers may be run again.
- Arbitrary builds, dev servers, and user scripts are **not** generally rerun. Other panes return as login shells, sometimes with a recognized command typed at the first prompt.
- Restored inline/flow TSP surfaces and command blocks return closed and read-only in scrollback. Screen surfaces do not return. Plugin blocks restart from their last saved state on a blank screen.
- TSP view-only state such as folds, control flips, and scroll positions is not included in snapshots; applications must mirror important view state into document props if they need it.
- Unix has an in-place daemon-upgrade path that can preserve PTYs. [`docs/src/concepts/support-matrix.md`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/docs/src/concepts/support-matrix.md) explicitly says this upgrade path is Unix-only.

**[Interpretation]** Tern offers **process continuity while the daemon lives**, **historical recovery after it dies**, and **selective application-level resume**. It does not offer transparent checkpoint/restore of arbitrary Windows process trees. LyfeOS should describe its persistence with the same precision rather than promising that a reboot restores every running tool.

## 4. Surface Protocol (TSP)

### 4.1 Purpose and transport

**[Verified]** TSP lets a program inside a terminal pane expose structured native UI to Tern. The normative documentation is under [`docs/src/protocol`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/docs/src/protocol), and the implementation is split across [`lib/term/src/surface`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/lib/term/src/surface), [`lib/term/src/screen/surface.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/lib/term/src/screen/surface.rs), [`app/tern-surface`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/app/tern-surface), and [`sdk`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/sdk).

Program output uses an Application Program Command (APC) string:

```text
ESC _ tsp;<verb>[;key=value]*;<body> ESC \
```

Terminal input to the program uses the same APC framing on Unix. On Windows, ConPTY discards APC on terminal-to-program input, so Tern reframes those messages as OSC 877:

```text
ESC ] 877 ; tsp ; <verb> [; <key>=<value>]* ; <body> ESC \
```

**[Verified]** Program-to-terminal APC requires Tern's bundled `conpty.dll` and `OpenConsole.exe`; inbox conhost re-renders output and drops APC. See [`docs/src/protocol/transport.md`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/docs/src/protocol/transport.md) and [`lib/term/src/pty/conpty.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/lib/term/src/pty/conpty.rs).

**[Interpretation]** In-band transport has real advantages: ordering with terminal output, SSH compatibility, and daemon replay without a second channel. It also means a general LyfeOS adoption would inherit terminal emulation and Windows console behavior even for applications that have nothing to do with terminals.

### 4.2 Documents, surfaces, and updates

**[Verified]** A document is a semantic tree:

```json
{"id":"node-id","k":"kind","p":{"property":"value"},"c":[{"id":"child","k":"text","p":{"text":"Hello"}}]}
```

- IDs are application-assigned, non-empty, unique within a surface, and intended to remain stable.
- Regions are `main`, `dock`, and `layer`.
- Surface modes are `inline`, `screen`, and `flow`; the implementation also has internal command `Block` behavior.
- Program-to-terminal verbs are `q` (query), `o` (open), `f` (frame), `b` (blob), obsolete/ignored `t`, `s` (stylesheet), and `x` (close). Terminal-to-program verbs are `r` (reply) and `e` (event).
- Frame operations are `add`, `set`, `text`, `splice`, `move`, `del`, `settle`, `focus`, `reveal`, `scroll`, `suspend`, and `resume`.
- Frames carry a surface ID, sequence number, and operation array. They are drawn between frames; individual bad ops can be rejected while later ops still apply.
- Inline/flow surfaces are anchored to terminal grid rows. This is why surface lifetime and scrollback eviction are part of the terminal screen implementation.

Sources: [`documents.md`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/docs/src/protocol/documents.md), [`surfaces.md`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/docs/src/protocol/surfaces.md), [`operations.md`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/docs/src/protocol/operations.md), and [`screen/surface.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/lib/term/src/screen/surface.rs).

**[Verified]** There is no separate central application registry for ordinary TSP programs. A program identifies itself and negotiates capabilities with `hello`, then exposes a surface by sending `o` with an application-chosen surface ID, mode, and options. The terminal routes subsequent frames/events by pane and surface ID; plugin packages use the separate manifest/lifecycle system described below.

**[Verified]** The Rust SDK's [`wire.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/sdk/rust/src/wire.rs) defines 77 node kinds. [`reconcile.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/sdk/rust/src/reconcile.rs) implements derived stable IDs, diffing, and shared-subtree reuse. [`session.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/sdk/rust/src/session.rs) implements the synchronous handshake, event routing, and credit-based flow control.

**[Verified]** The four TSP SDK packages are version `1.0.2` and MIT-licensed:

| SDK | Runtime/dependency evidence |
|---|---|
| [`sdk/rust/Cargo.toml`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/sdk/rust/Cargo.toml) | `base64`, `serde`, `serde_json`, `sha2`, `thiserror`, `tracing`; `libc` on Unix and `windows-sys` on Windows |
| [`sdk/python/pyproject.toml`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/sdk/python/pyproject.toml) | Python `>=3.11`; no runtime dependencies; pytest is a development dependency |
| [`sdk/typescript/package.json`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/sdk/typescript/package.json) | Node `>=22`; TypeScript/Bun tooling is development-only in the manifest |
| [`sdk/go/tern/go.mod`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/sdk/go/tern/go.mod) | Go `1.26.0`; `golang.org/x/sys`, `x/term`, and indirect `x/text` |

These SDKs reduce TSP client implementation work, but using one still means targeting Tern's terminal/host behavior rather than a general LyfeOS IPC contract.

### 4.3 Negotiation, events, and backpressure

**[Verified]** `hello` negotiates protocol version `1`, supported kinds and features, APC chunk size, credits, columns, cell size, dark mode, reduced motion, and time format. Unknown verbs and unknown JSON fields are ignored; incompatible changes require a version bump.

**[Verified]** The default is two unacknowledged frames. A drawn frame produces an `ack` covering frames through its sequence number. Senders coalesce pending operations while waiting. Hidden panes that still have an attached window acknowledge frames as they are applied; a fully detached session produces no acknowledgements until a window attaches. A `visible` event tells the program when to pause expensive work.

`settle` marks a subtree unlikely to change soon. It lets the sender drop cached descriptions and lets Tern flatten/evict retained state. Snapshot replay rewrites age-based timers. These are useful ideas independent of APC framing.

### 4.4 Limits and resource controls

**[Verified]** The following are implementation defaults/limits, not LyfeOS recommendations:

| Control | Value | Source |
|---|---:|---|
| Normal APC chunk body | 65,536 bytes (`APC_LIMIT`) | [`sdk/rust/src/wire.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/sdk/rust/src/wire.rs), [`lib/term/src/surface/wire.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/lib/term/src/surface/wire.rs) |
| Maximum single APC string accepted by Tern's parser | 262,144 bytes; longer is abandoned | [`docs/src/protocol/transport.md`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/docs/src/protocol/transport.md) |
| Joined frame / other message | 400,000,000 bytes / 24 MiB | same transport document and `wire.rs` |
| Decoded blob | 16 MiB | `MAX_BLOB` in `sdk/rust/src/wire.rs` and `lib/term/src/surface/mod.rs` |
| Default document budget | 64 MiB per pane | `SURFACE_BUDGET`; retention in `docs/src/protocol/operations.md` |
| Nodes / depth per surface | 200,000 / 64 | [`lib/term/src/surface/doc.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/lib/term/src/surface/doc.rs) |
| CSS per surface | 256 KiB | `MAX_SHEETS` in `lib/term/src/surface/mod.rs` |
| Blob memory per screen / disk cache | 256 MiB / 1 GiB | `lib/term/src/surface/mod.rs`, blob cache implementation and protocol limits |
| Default unacknowledged frames | 2 | `CREDITS` in terminal and SDK source |

**[Interpretation]** These limits show deliberate engineering against unbounded output, but they also demonstrate the retention complexity of the model. A LyfeOS protocol should choose much smaller initial limits based on actual panel workloads rather than copy these maxima.

### 4.5 Content and interaction security

**[Verified]**

- TSP has no scripts and no raw HTML. `el` uses fixed tags and an attribute allowlist; raw HTML in Markdown is displayed as text.
- Program CSS is scoped to its surface. `url()` and `position: fixed` are rejected, `@font-face` is ignored, and `@import` is reported.
- Links require an explicit user gesture; `file://` links are path-limited and do not execute commands.
- Events refer to application-created IDs and user-chosen values. Typed text normally remains pty input, with specific opt-in edit/send exceptions.

These are useful constraints, but **[Interpretation]** they are not a complete security boundary. The host still parses complex documents/CSS, renders images, handles input/IME, and mediates links. A LyfeOS implementation would need schema validation, canonical path/URL policy, accessible-name validation, rate/size limits, audit, and explicit permission checks for every privileged action.

### 4.6 Windows-specific cost and constraints

**[Verified]**

- [`lib/term/src/pty/conpty.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/lib/term/src/pty/conpty.rs) loads `conpty.dll` by name, executable directory first, otherwise using the system implementation.
- The same file uses `PSEUDOCONSOLE_INHERIT_CURSOR | 0x2 | 0x4`; comments identify `0x2` and `0x4` as undocumented flags. This conflicts with LyfeOS's supported-API-only rule.
- [`lib/term/src/pty.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/lib/term/src/pty.rs), [`reader.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/lib/term/src/pty/reader.rs), and [`windows.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/lib/term/src/pty/windows.rs) state that ConPTY pipes cannot be polled. Each Windows terminal therefore has a reader thread and writer thread for its lifetime, plus exit waiting. Unix can return a quiet terminal to a shared poller and avoid a reader thread while idle.

**[Recommendation]** Do not adopt TSP unchanged as LyfeOS's general application protocol. It would require a terminal emulator or a compatible host, custom ConPTY components, document retention, a native renderer, and Windows-specific thread/process costs. Borrow the state/update ideas over authenticated per-user IPC instead.

### 4.7 Could LyfeOS independently implement a similar protocol?

**[Verified]** The root and SDK licenses are MIT, so source reuse is legally possible with notices. The protocol documentation is detailed enough to study. No patent grant, trademark license, or promise of stable interoperability beyond the documented versioning was found in the inspected license files.

**[Interpretation]** Independently implementing similar ideas does not require copying Tern's code. Clean-room architectural adaptation should avoid copying source, documentation text, SDK code, assets, and distinctive expression. If any are copied, preserve the MIT copyright/permission notice and audit that component's dependencies. “Clean room” does not erase obligations for other third-party code that is separately imported.

**[Recommendation]** If a panel protocol is later justified, specify a new `LyfeOS Panel Contract` with:

- versioned typed messages over an authenticated per-user named pipe, not pty escape sequences;
- a small accessible widget vocabulary mapped to the selected LyfeOS UI framework;
- stable IDs, generation numbers, atomic incremental patches, and explicit snapshot/reset messages;
- bounded messages/documents, credits or request leases, cancellation, visibility suspension, and stale-session rejection;
- no arbitrary CSS, HTML, script, native module loading, or implicit file/process/network capability;
- per-action permissions and audit, explicit persistence classification, and UI Automation metadata.

That is a recommendation for future infrastructure, not an existing LyfeOS feature.

## 5. Plugin and extension SDK

### 5.1 Runtime structure

**[Verified]** Plugins have host and window halves in separate Luau VMs:

- one host worker thread per plugin in the daemon/host;
- one window VM per plugin per window on the UI thread;
- 256 MiB memory limit per VM;
- ordinary call budgets of 2 seconds on a host worker and 50 ms on the UI thread;
- separate 4 ms chrome formatter/`available` budget and 50 ms daemon spawn/reopen filter wait per plugin;
- at most 64 valid packages per host;
- folder changes batched over 300 ms, with fallback polling every 2 seconds;
- desktop release builds may use Luau native code generation.

Sources: [`app/tern-plugins/src/vm.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/app/tern-plugins/src/vm.rs), [`docs/src/concepts/runtime.md`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/docs/src/concepts/runtime.md), [`docs/src/concepts/lifecycle.md`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/docs/src/concepts/lifecycle.md), and [`docs/src/reference/limits.md`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/docs/src/reference/limits.md).

### 5.2 Trust and capabilities

**[Verified]** [`docs/src/concepts/security.md`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/docs/src/concepts/security.md) is unusually explicit:

- the Luau sandbox is for robustness, **not a security boundary**;
- ordinary privileged plugin APIs can reach user files, processes, network, environment, and shell input;
- ordinary `plugin.toml` has no permission list and no pre-execution prompt for those APIs;
- no package signing or review requirement was found;
- restricted UI bundles are different: they receive only declared capabilities approved by the user, and declaration alone grants nothing.

**[Interpretation]** Memory and time limits protect the host from some runaway plugins; they do not make a malicious plugin safe. Native code generation, process creation, broad host APIs, and per-window VMs add cost and attack surface.

**[Recommendation]** Do not import Tern's ordinary plugin runtime. If LyfeOS later needs extensions, start with signed/versioned packages, a manifest permission list, default-deny capabilities, per-action confirmation for sensitive operations, process isolation where required, and no always-on plugin host. Reuse LyfeOS Sandbox and JARVIS policy rather than creating a second permission system.

## 6. Terminal engine and persistent sessions

**[Verified]** `lib/term` contains the VT parser, grid/scrollback, screen and surface model, local/remote terminal support, and platform PTY implementations. `lib/termview` handles grid drawing. This separation is architecturally useful: terminal state can be tested without a GPU or window.

**[Verified]** The daemon, not each window, owns live screens in the normal session architecture. TSP documents live in the same screen model as grid content, which explains both snapshot replay and restore limitations.

**[Interpretation]** A UI-independent terminal core is a good design pattern. It is not a reason for LyfeOS to write another emulator: LyfeOS Terminal deliberately launches Windows Terminal, conhost, WezTerm, or Alacritty and already owns profiles/projects/layouts without owning a PTY.

**[Recommendation]** Reuse the existing host adapters. Only reconsider an embedded engine if a documented requirement—such as actual attach/detach to live ConPTY sessions—cannot be met through those hosts and justifies its security, accessibility, compatibility, and maintenance cost.

## 7. Agent integration and ACP

### 7.1 Protocol implementation

**[Verified]** [`lib/acp`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/lib/acp) is a UI-free ACP client using JSON-RPC, one JSON object per line over child stdin/stdout. The normal flow is `initialize`, then `session/new`, `session/load`, or `session/resume`, followed by `session/prompt`, streamed updates, and permission requests.

The workspace pins [`agent-client-protocol-schema =1.13.0`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/Cargo.toml) with unstable fork, plan, and subagent features enabled. Depending on those unstable features increases coupling to a specific schema version.

### 7.2 Built-in agent catalog

**[Verified]** [`lib/acp/src/catalog.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/lib/acp/src/catalog.rs) contains:

| Agent | Launch mechanism visible in source |
|---|---|
| Claude Code | npm `@agentclientprotocol/claude-agent-acp`, fallback pin `0.118.1` |
| Codex | npm `@agentclientprotocol/codex-acp`, fallback pin `2.13.0` |
| GitHub Copilot | native `--acp` |
| Antigravity | native `acp` |
| Mistral Vibe | native `vibe-acp` |
| Custom agents | user-provided program, argv, and environment |

npm adapters require `node` or `bun`. **OpenCode is not a built-in catalog entry.** Visible OpenCode references are legacy metadata/icons/program recognition; it may be configured as a custom ACP command only if the installed OpenCode version actually supports ACP. Local models are not a unified Tern inference manager. External `omp` and custom OpenAI-compatible/Ollama endpoints appear in inline-AI/prediction code, which is not evidence of local model residency or resource governance.

### 7.3 Host tools and security mismatch

**[Verified]** `HostTools` defaults to `Served`, allowing agent `fs/*` and `terminal/*` requests; it can be set to `Refused`. [`lib/acp/src/host.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/lib/acp/src/host.rs) executes terminal requests through a shell—`pwsh` or Windows PowerShell on Windows. File writes replace absolute paths directly.

**[Interpretation]** This conflicts with LyfeOS Terminal's direct-argv/no-shell boundary and with least-privilege agent policy. Copying `lib/acp` unchanged would bypass the existing LyfeOS confirmation and execution design.

**[Verified]** For agents unable to list sessions, Tern keeps an index capped at 500 records per agent with a per-agent lock file.

**[Recommendation]** Treat ACP as an optional adapter, not a new orchestration layer. Agents should remain independent processes launched with direct argv through Terminal/Sandbox, associated with a Workspace Project. Any ACP host-tool bridge must default to refused, use scoped direct-argv operations, independent policy/confirmation, bounded output, cancellation, process-tree cleanup, and audit. JARVIS should remain the local model/resource governor and independent policy broker, not become a universal coding-agent runtime.

## 8. Files, editor, Git, browser, and structured surfaces

### 8.1 Files, editor, Markdown, and LSP

**[Verified]** [`docs/src/guide/files.md`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/docs/src/guide/files.md) and the file/editor implementation provide a file tree, previews, file blocks, search/replace, autosave, unsaved-text recovery, Markdown editing and wikilinks, JSON Lines outlines, and language-server integration. LSP servers are discovered on the host; Tern does not download them itself. Idle servers remain for 60 seconds by default, configurable up to an hour.

**[Interpretation]** These features overlap almost directly with LyfeOS Notepad and Explorer. Notepad already has tabs, cursors, find/replace, atomic saves, autosave/session restore, syntax highlighting, Markdown vault, wikilinks, and graph. Importing Tern's editor would create a duplicate editor and another text/layout stack.

### 8.2 Git

**[Verified]** [`lib/git/src/lib.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/lib/git/src/lib.rs) and [`run.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/lib/git/src/run.rs) use in-process gitoxide for repository reads/diffs and UTF-8 line-staging patch application. Network transport and credentials deliberately go through the Git CLI; missing credentials fail rather than hang. [`docs/src/guide/git.md`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/docs/src/guide/git.md) also describes staging, committing, reviews, GitHub blocks through the authenticated GitHub CLI, and optional AI help through external `omp`.

**[Interpretation]** The hybrid in-process/CLI design is interesting, but a full Git client is a large independent product. LyfeOS should first expose repository root/status/diff through a small read-only project adapter and leave mutations to the user's Git CLI/IDE with confirmation. Do not import Tern's GitHub, review, auto-fetch, AI-staging, and undo systems by default.

### 8.3 Browser and webview

**[Verified]** [`lib/webview`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/lib/webview) integrates system browser engines with `stencil-ui`. On Windows, [`lib/platform/src/win/webview.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/lib/platform/src/win/webview.rs) uses WebView2 controllers in child HWNDs and requires an installed evergreen WebView2 runtime. Browser blocks support profiles, automation, extensions on some platforms, and remote forwarding with platform-specific restrictions.

**[Interpretation]** WebView2 is not Chromium/Electron bundled by Tern, but it is still a complete browser engine with its own processes, memory, GPU, network, and security behavior. LyfeOS already has a published Brave plus `apps/browser-setup` direction. A Tern-like embedded browser would duplicate that decision.

### 8.4 Markdown task boards

**[Verified]** [`lib/board/src/lib.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/lib/board/src/lib.rs) parses Markdown task files into lanes/cards, preserves unrecognized prose byte-for-byte, supports edits/history/write-back, done-lane behavior, tags/due dates/subtasks, and CRLF/final-newline preservation. The board is the Markdown file, not a separate database.

**[Verified]** LyfeOS Notepad already has Markdown tasks and a Tasks page that lists unticked vault checkboxes and opens the corresponding note/line; ticking occurs in the note itself. See [`docs/notepad/DESIGN.md`](https://github.com/heylyfe/LyfeOS/blob/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df/docs/notepad/DESIGN.md) and [`apps/notepad/README.md`](https://github.com/heylyfe/LyfeOS/blob/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df/apps/notepad/README.md).

**[Interpretation]** A project-local `TODO.md` can be shown as a board without creating a new task service, but LyfeOS does not need another task list. Only an owner-requested Kanban visualization over the same Notepad/Markdown tasks is worth evaluating, with one conflict/write-back policy. Do not create a second task database, task model, or persistent board daemon.

### 8.5 SQLite and data tables

**[Verified]** [`lib/db/src/lib.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/lib/db/src/lib.rs) and its manifest implement SQLite schema/query/edit/import/export on a worker thread, plus CSV/Parquet and other data formats as tables. Native dependencies include `rusqlite`, Arrow/Parquet, `onig`, Rayon, compression, and related stacks.

**[Interpretation]** This is substantial specialized functionality with significant dependency and security cost. It is not a foundational Workspace capability. Defer unless a concrete LyfeOS application needs it; then prefer an independent tool or a narrow read-only adapter.

### 8.6 Jupyter-style notebooks

**[Verified]** [`lib/notebook/src/lib.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/lib/notebook/src/lib.rs) implements nbformat 4, outputs, ANSI/HTML parsing, exports, Python discovery, and a custom stdlib-only Python kernel over pipes. It does **not** require IPython/ipykernel for its built-in kernel, but it does require a Python interpreter to execute cells. [`kernel/process.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/lib/notebook/src/kernel/process.rs) starts the selected `python` with piped stdin/stdout/stderr and embeds the kernel's Python package files.

**[Interpretation]** “Jupyter-style without IPython” does not mean “without Python.” This conflicts with LyfeOS Sandbox's current “No Python runtime” non-goal and would expand the process/security surface. Do not make notebooks part of core Workspaces.

### 8.7 Canvas, screen sharing, and remote sessions

**[Verified]** Tern also implements canvas/whiteboard, task-manager/profiling, live screen viewing/control, and picture-in-picture blocks. Remote setup can use SSH, UDP port 8376, or Stencil's relay. [`docs/src/guide/remote.md`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/docs/src/guide/remote.md) says `tern remote serve --user` can query public STUN servers about every five minutes and can use NAT-PMP, PCP, or UPnP unless disabled. Host keys are described as Ed448 plus ML-DSA-44; legacy Ed25519 keys are refused from January 7, 2027.

**[Recommendation]** Do not adopt or test this exposure for LyfeOS. Remote display/control, relay traversal, and screen injection are separate high-risk products, not Workspace foundations. Any future remote support should be explicit, authenticated, per-user, loopback/LAN-only by default, with no public relay, STUN, NAT port mapping, or broad listener.

## 9. Rendering, accessibility, and resource behavior

### 9.1 Rendering and hidden windows

**[Verified]** `stencil-ui` is a retained CSS/document system and `stencil-gfx` is a custom GPU renderer/compositor. The Direct3D 11 backend uses DXGI/DirectComposition and handles presentation, occlusion, device removal, and frame pacing in [`lib/gfx/src/gpu/d3d11`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/lib/gfx/src/gpu/d3d11).

**[Verified]** Windows stops requested frames while a window is minimized in [`lib/platform/src/win/window.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/lib/platform/src/win/window.rs). The cross-platform frame code has explicit occluded/visible handling, but its `on_screen` function returns `true` on non-macOS/iOS hosts because those hosts stop frames themselves. DXGI occlusion handling exists at the presentation layer.

**[Interpretation]** There is evidence of minimized/occluded frame control, not proof that every hidden tab, covered window, plugin timer, terminal process, or webview suspends all work. LyfeOS's stronger requirement—suspend hidden rendering and avoid persistent activity—must be tested per workload rather than inferred.

### 9.2 Accessibility and user preferences

**[Verified]** [`lib/platform/src/win/a11y.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/lib/platform/src/win/a11y.rs) implements a UI Automation provider using AccessKit's Windows adapter, activated by UI Automation/MSAA clients. [`lib/ui/src/a11y`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484/lib/ui/src/a11y) builds full/incremental accessibility trees and actions. [`lib/ui/src/frame.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/lib/ui/src/frame.rs) includes dark mode, reduced motion, increased contrast, and differentiate-without-color preferences; reduced transparency is feature-gated.

**[Open]** Source presence does not establish Narrator quality, keyboard completeness, IME behavior, high-contrast correctness, mixed-DPI behavior, or accessibility of every custom TSP kind. Those require physical Windows tests.

### 9.3 Performance evidence and its limits

**[Verified]** The [README](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/README.md) claims that, in its terminal-engine benchmark with no window open, Tern had higher throughput than Ghostty on six of eight streams, lower peak memory on all eight, while Ghostty used less total CPU on six. [`tools/tern/vt-bench.ts`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/tools/tern/vt-bench.ts) shows the method: cached identical inputs, raw median process wall time, separate startup diagnostics, default 32 MiB inputs, five runs plus two warmups, 120x80, 200,000 scrollback rows, 64 KiB reads, and hyperfine CPU/RSS sampling. Parser semantics differ, so parser ratios are diagnostic only. The raw resulting `target/vt-bench` data is not checked into the reviewed tree, and this research did not reproduce the run.

**[Verified]** Checked-in StencilKit UI results include:

| Artifact | StencilKit example | Comparison and limitations |
|---|---|---|
| [`2026-12-19-xeon-nvidia-unthrottled.md`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/bench/perf/results/2026-12-19-xeon-nvidia-unthrottled.md) | 273 ms to first frame, 123 MiB idle PSS, 44.3 MiB footprint | Rune was 201 ms/97.8 MiB; GPUI footprint 37.2 MiB. Xeon w9-3495X + RTX 5070, Linux, warm/unthrottled. |
| [`2026-12-19-studio-macos-unthrottled.md`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/bench/perf/results/2026-12-19-studio-macos-unthrottled.md) | 264 ms to first frame, 73.2 MiB idle physical footprint, 30.3 MiB footprint | Rune 216 ms/43.1 MiB; GPUI footprint 11.2 MiB. M4 Max, macOS, warm/unthrottled. |

[`bench/perf/README.md`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/bench/perf/README.md) records that Linux had 21/78 noisy runs and macOS 69/78; some StencilKit measurements came from different/dirty working trees and high background load. Linux used no compositor/window manager, scale 1, and PSS excludes VRAM. macOS memory semantics differ. Neither measures Windows, HiDPI/mixed DPI, AMD RX 9060 XT, LyfeOS, or a full Tern daemon/plugin/terminal/agent workload.

**[Interpretation]** These results are useful upstream engineering evidence but cannot support a claim that Tern is lightweight on the LyfeOS target. They also do not compare against LyfeOS's existing native applications.

### 9.4 Expected cost drivers if imported

**[Interpretation]** The principal costs are architectural, not speculative benchmark numbers:

- persistent daemon and snapshot writer;
- terminal parser/grid/scrollback and per-Windows-terminal reader/writer threads;
- retained UI documents, CSS/layout/text caches, accessibility trees, and GPU resources;
- one host plugin worker plus one window VM per plugin per window, each with a 256 MiB cap;
- language servers, Git workers, database/notebook runtimes, WebView2 processes, and remote services when enabled;
- blob/document retention up to the configured limits.

**[Recommendation]** Measure any prototype against current LyfeOS apps on idle RAM/CPU/GPU, cold/warm startup, hidden/occluded behavior, terminal output bursts, many panels, plugin/agent counts, suspend/resume, and gaming/Resource Engine pressure states. Reject the prototype if it needs a resident service or second renderer merely to coordinate existing apps.

## 10. Security and permission model

**[Verified]** Tern has several distinct boundaries rather than one universal sandbox:

1. **TSP content restrictions** limit active content, CSS, links, and events, but the program already runs as the user inside a pty.
2. **Plugin Luau VMs** limit memory/time and confine `require`, but ordinary plugins are trusted with broad host capabilities.
3. **Restricted UI capabilities** are declared and user-approved per bundle; declaration alone is insufficient.
4. **ACP host tools** can be served or refused; when served, file and shell operations occur with the user's authority.
5. **Remote access** has its own host keys, login, access configuration, and network exposure.
6. **Screen control** is constrained by OS integrity and permission behavior; it is not a general security isolation mechanism.

**[Interpretation]** None of these alone satisfies LyfeOS's AI requirement for separate input, independent permission boundaries, logs, resource caps, emergency stop, and genuine isolation. A Job Object, virtual display, separate window, or Luau VM is not a security boundary by itself.

**[Recommendation]** LyfeOS should keep Sandbox as process permission/resource owner and JARVIS Core's independent policy/confirmation path as the AI action broker. Tern concepts may inform capability descriptions and consent UX, but must not bypass those owners.

## 11. Windows compatibility assessment

| Requirement | Tern evidence | LyfeOS assessment |
|---|---|---|
| Native Windows UI | Win32 platform, Direct3D 11, DXGI/DirectComposition, AccessKit UI Automation | Technically present; adopting it means a second retained CSS/GPU stack alongside LyfeOS's undecided shared UI framework. |
| Terminal processes | ConPTY implementation and bundled `conpty.dll`/`OpenConsole.exe` for TSP | Undocumented flags `0x2`/`0x4` and custom console binaries conflict with LyfeOS policy; per-terminal threads add cost. |
| Browser | WebView2 with evergreen runtime detection | No bundled Chromium/Electron, but still a browser engine and duplicate of Brave direction. |
| Accessibility | AccessKit provider and preference handling | Promising foundation, unverified with Narrator/IME/high contrast/mixed DPI on target. |
| Rendering behavior | Frame pacing, minimized-frame stop, DXGI occlusion handling | Must verify all hidden tabs/windows/webviews/plugins, not just top-level minimized windows. |
| Packaging | Custom Rust dependency tree, ConPTY components, WebView2 runtime, fonts/icons/grammars | Large SBOM/notice/servicing burden; no evidence of compatibility with LyfeOS Setup or target hardware. |
| Security | Supported APIs in many areas, but undocumented ConPTY flags and broad trusted plugins | Not acceptable as a default LyfeOS foundation without substantial redesign. |
| Resource use | Custom GPU renderer and persistent daemon/plugin model | Conflicts with minimal-resource and on-demand-service priorities unless a prototype proves exceptional value. |

**[Recommendation]** Windows support in Tern is real source code, not a reason to import it. LyfeOS should preserve its Windows-first native direction and existing host applications rather than adopt Tern's rendering and console infrastructure.

## 12. Licensing and reuse

### 12.1 Exact root terms

**[Verified]** [`LICENSE`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/LICENSE) and [`sdk/LICENSE`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/sdk/LICENSE) are the MIT License:

> Copyright (c) 2026 Stencil Labs, Inc.

MIT permits use, copying, modification, merging, publication, distribution, sublicensing, and commercial sale, provided the copyright and permission notices are included in copies or substantial portions. The software is provided without warranty.

### 12.2 Ideas versus code

| Reuse form | Obligation/constraint |
|---|---|
| Study architecture and independently implement similar concepts | **[Interpretation]** Borrowing unprotectable architectural ideas alone does not create the same source-notice obligation as copying code. Avoid copying expressive documentation, source, assets, or SDK implementation; review specific legal questions with qualified counsel if needed. |
| Copy or adapt Tern Rust source | Include the Stencil Labs MIT copyright and permission notice in copied/substantial portions and distributed materials as applicable; preserve file-level notices. |
| Copy SDK code | Same MIT obligation; also audit the SDK package's own dependencies. |
| Copy documentation, fonts, icons, grammars, themes, ported code, or other assets | Root MIT does not necessarily govern them. Inspect each asset's own license and attribution requirements. |
| Incorporate dependencies | Audit the exact activated dependency tree and binary distribution, not just Tern's root license. Generate component-specific SBOM/notices. |
| Use the name/logo | **[Open]** No trademark permission was established by the MIT license inspection; do not imply Stencil endorsement or reuse branding without separate review. |

### 12.3 Dependency evidence

**[Verified]** [`THIRD-PARTY-NOTICES.txt`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/THIRD-PARTY-NOTICES.txt) is approximately 2.19 MB and says it is manually maintained. It covers shipped Rust crates, the Rust standard library, fonts/icons/grammars/themes, ported code, ConPTY, and platform packages. It records MPL-2.0 entries including:

- `cssparser 0.36.0` and `0.38.0`, `cssparser-macros 0.6.1` and `0.7.1`;
- `selectors 0.37.0`, `uluru 3.1.0`, `dtoa-short 0.3.5`;
- `symphonia 0.6.1` family and `symphonia-opus 0.1.3`.

The file also contains GPL/LGPL and Netscape/Mozilla license texts in tracked third-party material, including Kotlin/GWT-related notices. Their presence in the full distribution notice file does **not** prove that every Tern crate or proposed reusable component activates those terms. Equally, the root MIT license does not prove the whole tree is permissively licensed.

**[Verified]** Some potentially interesting components have simpler direct manifests: `lib/board` depends only on internal crates plus `stencil-diff` and `xutf`; the Rust TSP SDK uses `base64`, `serde`, `serde_json`, `sha2`, `thiserror`, `tracing`, and platform libraries. This does not eliminate transitive/source/asset review.

**[Recommendation]** Prefer independent architectural adaptation over source import. If a component is later copied, produce a component-specific dependency graph, license/SBOM review, source-available offers where required, and attribution package before distribution. MPL-2.0 is file-level copyleft with specific source/notice obligations; GPL/LGPL/AGPL and proprietary/runtime terms require separate analysis. This report is engineering research, not legal advice.

## 13. Fit summary: what is worth learning from Tern

| Tern capability | Value to LyfeOS | Disposition |
|---|---|---|
| Daemon-owned live sessions and attach snapshots | High conceptual value | Do not copy daemon; define honest per-app session restore and optional host-supported attach. |
| Stable semantic documents and incremental frames | High | Borrow ideas for a future small panel contract after UI framework selection. |
| Credits, visibility events, settle/retention | High | Borrow backpressure, suspension, and bounded-retention concepts now in adapter design. |
| APC/OSC 877 transport and ConPTY integration | Low for general LyfeOS | Avoid; too terminal-specific and Windows-costly. |
| `stencil-ui`/`stencil-gfx` | Low as an additional stack | Avoid unless LyfeOS's own UI evaluation independently selects a comparable stack. |
| ACP client/catalog | Medium | Optional adapter only after direct-argv, policy, and Windows process tests. |
| Markdown file-backed board | Medium/high | Potential Notepad view adapter; no new task service. |
| Editor/LSP, Git, browser, SQLite, notebooks | Mixed feature value, high duplication/cost | Keep existing owners; defer or reject imports. |
| Ordinary Luau plugins | Low/negative under current requirements | Avoid; restricted capabilities are the only useful reference point. |
| Remote relay/STUN/UPnP/screen control | Negative for current scope | Do not adopt or expose. |
| MIT root/SDK license | Helpful for selective reuse | Component-level notices and dependency audit still mandatory. |

## 14. Unanswered questions requiring prototypes or owner decisions

1. **[Open]** Can Windows Terminal, WezTerm, or Alacritty provide the exact live-session attach/detach behavior LyfeOS needs, or is a new ConPTY owner genuinely unavoidable?
2. **[Open]** What persistence does each existing LyfeOS app already survive across exit, crash, reboot, and monitor topology changes? A cross-app matrix must be measured before designing a shared descriptor.
3. **[Open]** Which shared UI framework will LyfeOS select, and can it expose accessible embedded panels without a second rendering stack?
4. **[Open]** Is there a measured user need for third-party structured panels sufficient to justify a new protocol and its security/maintenance cost?
5. **[Open]** Which installed versions of Claude Code, OpenCode, Codex, and other agents support ACP on Windows, and what permissions do their adapters request?
6. **[Open]** Can Sandbox provide genuine file/network/input/account isolation and reliable process-tree cleanup? Current Job Object budgets alone are insufficient for untrusted agents.
7. **[Open]** What are current LyfeOS and Tern idle/startup/CPU/GPU/memory costs on the owner's exact Windows hardware and workloads?
8. **[Open]** Which exact Tern component, if any, justifies source reuse, and what does its activated dependency/notice audit show?
9. **[Open]** Should project instructions and agent context live in repository files, Notepad's vault, a Workspace descriptor, or a combination? This must not become a second untrusted instruction channel that bypasses JARVIS policy.
10. **[Open]** Are board, SQLite, notebook, canvas, or remote-screen features actual owner requirements, or merely interesting Tern capabilities? They should not enter the roadmap without a concrete use case.

---

**Bottom line:** Tern is a strong source of interaction and persistence patterns, but a poor default foundation for LyfeOS. Its most valuable lesson is how to make structured application state incremental, bounded, visible-aware, and honestly restorable. Its least suitable lesson is how much infrastructure a single application must own to provide all of those experiences itself.
