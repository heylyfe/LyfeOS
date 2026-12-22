# Tern versus LyfeOS architecture

**Status:** research and recommendation only

**Snapshot:** 2026-12-22T17:54:41Z

**Companion evidence:** [TERN_RESEARCH.md](TERN_RESEARCH.md)

**Delivery plan:** [TERN_INTEGRATION_ROADMAP.md](TERN_INTEGRATION_ROADMAP.md)

Labels used below: **[Verified]** source-checked fact; **[Interpretation]** architectural consequence; **[Recommendation]** proposed direction; **[Open]** unresolved question. LyfeOS implementation claims pin `vibe/main` at [`7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df`](https://github.com/heylyfe/LyfeOS/tree/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df), unless another revision is named. Tern claims pin [`5469cf783ef37901c43b1e089309afcd369fa484`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484).

## 1. Decision in one page

**[Recommendation] Choose option D: a hybrid architecture, implemented by extending the existing Workspaces `Project` adapter model rather than creating a Development Workspace or importing Tern.**

- **Workspaces** remains the explicit coordinator for monitor layouts and project activation. It should reference app-owned session IDs, not become the owner of terminals, editor buffers, files, Git, agents, or panels.
- **Terminal** remains the profile/project/session launcher for Windows Terminal, conhost, WezTerm, and Alacritty. Do not build an embedded emulator without a demonstrated unmet requirement.
- **Notepad** remains editor, Markdown, vault, and task-text owner. **Explorer** remains file operations/storage owner. **Packages** remains package owner. **Brave/`browser-setup`** remains browser direction. **Argus/Monitor** and **Resource Engine** remain telemetry/resource owners.
- **Sandbox** remains the process permission/resource owner. Coding agents run as independent processes attached to a Project; ACP is an optional adapter, not a new orchestration layer.
- **JARVIS** remains local model/resource governor and independent policy/confirmation broker. It must not become a universal coding-agent runtime or approve its own actions.
- Add a **versioned project-session descriptor** and, only where existing traits/CLIs are insufficient, **authenticated per-user IPC** as coordination infrastructure. Each app keeps authoritative state and lifecycle.
- **Defer a Surface-like panel protocol** until the shared UI framework is selected and a concrete panel need is measured. If justified, design a new LyfeOS contract; do not adopt TSP's pty framing, ConPTY dependencies, daemon, CSS engine, or renderer.

**[Interpretation]** This captures Tern's useful persistent-project ideas while preserving LyfeOS's standalone-app, minimal-resource, supported-API, and least-privilege contracts. It avoids both extremes: a monolithic IDE and a collection of apps with no shared project identity.

## 2. Current LyfeOS baseline

### 2.1 Branch and readiness context

**[Verified]** Owner-document `main` at [`d763fa2`](https://github.com/heylyfe/LyfeOS/tree/d763fa2404cab2233431017c0d5bc91ebe3263ee) contains the roadmap and design contracts but not the full application tree. [`docs/VIBE-MAIN.md`](https://github.com/heylyfe/LyfeOS/blob/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df/docs/VIBE-MAIN.md) identifies `vibe/main` as the aggregate of `main` plus feature/draft work. The implementation comparison therefore uses `vibe/main`, not the sparse local `main` tree.

**[Verified]** The branches also differ on JARVIS timing: `main`'s [ROADMAP](https://github.com/heylyfe/LyfeOS/blob/d763fa2404cab2233431017c0d5bc91ebe3263ee/ROADMAP.md) defers it; `vibe/main` and wiki decision 0005 record the owner's later activation. This report treats JARVIS as an active prototype on `vibe/main`, while preserving the older document as historical context.

**[Verified]** No shared UI framework is selected. [`docs/design/UI-FRAMEWORK-EVALUATION.md`](https://github.com/heylyfe/LyfeOS/blob/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df/docs/design/UI-FRAMEWORK-EVALUATION.md) shortlists WinUI 3, WPF, and egui for benchmarks, makes Slint license-conditional, uses Win32/Direct2D as baseline, and defers iced for accessibility. `crates/design-tokens` and native Win32/GDI helpers exist, but they are not a final application framework.

### 2.2 Existing owners and actual state

| LyfeOS area | Verified current state | Architectural consequence |
|---|---|---|
| **Workspaces** | [`apps/workspaces/src/workspace.rs`](https://github.com/heylyfe/LyfeOS/blob/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df/apps/workspaces/src/workspace.rs) models named multi-monitor layouts, stable monitor device paths, and exe/class/title rules. [`project.rs`](https://github.com/heylyfe/LyfeOS/blob/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df/apps/workspaces/src/project.rs) already defines `Project` and `TerminalSessions`, `AudioPresets`, `FolderOpener`, and `DesktopAgent` adapters. Activation order is layout → terminal → folders → audio → agent, with independent failures and game-safe pause. Undo is in memory; HWNDs do not survive restart. | This is the correct extension point. It is a layout/context-switch engine, not yet a persistent development environment. |
| **Workspaces UI** | Open [PR #146](https://github.com/heylyfe/LyfeOS/pull/146), head [`98ae83a`](https://github.com/heylyfe/LyfeOS/tree/98ae83a747a89263f48201e96449df2fd64d209e), adds a Win32 setup-card window, create/rename/TOML edit/delete, capture, undo, per-window results, and atomic per-user TOML under `%LOCALAPPDATA%\LyfeOS\Workspaces`. Real Windows interaction, movement, accessibility, and performance remain unverified. | Do not assume the UI PR is merged or physically validated. Project-session work should preserve its setup/store model. |
| **Terminal** | [`apps/terminal/README.md`](https://github.com/heylyfe/LyfeOS/blob/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df/apps/terminal/README.md) and [`docs/terminal/DESIGN.md`](https://github.com/heylyfe/LyfeOS/blob/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df/docs/terminal/DESIGN.md) define a C++17 configuration/launcher, explicitly not an emulator or shell. Hosts are Windows Terminal, conhost, WezTerm, Alacritty. [`model.h`](https://github.com/heylyfe/LyfeOS/blob/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df/apps/terminal/include/terminal/model.h) already has projects, sessions, and layouts up to eight panes. No persistent PTY manager exists. | Reuse project/session IDs and host capabilities. A Tern-style daemon would be a new category of infrastructure, not a small feature. |
| **Terminal agent runner** | [`agent.h`](https://github.com/heylyfe/LyfeOS/blob/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df/apps/terminal/include/terminal/agent.h) and the Win32 runner use direct argv/`CreateProcessW`, never a shell; execution is disabled by default and requires fresh confirmation per call. Defaults include 60-second timeout, 65,536-byte stdout and 16,384-byte stderr caps, kill-on-close Job Object, and Ctrl+C cancellation. Prompt cap is 12,000 bytes; output selection cap 200 lines; suggestions are copy-only. Providers listed are Claude Code, Codex, Gemini CLI, aider, local LFM, and local JARVIS; OpenCode is not listed. | This is the existing execution/policy baseline any ACP adapter must preserve. Tern's shell-based ACP host tools are not reusable unchanged. |
| **Notepad** | [`apps/notepad/src/editor.rs`](https://github.com/heylyfe/LyfeOS/blob/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df/apps/notepad/src/editor.rs) and [`session.rs`](https://github.com/heylyfe/LyfeOS/blob/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df/apps/notepad/src/session.rs) implement tabs, cursors, find/replace, atomic saves, autosave, session restore, syntax highlighting, Markdown vault, wikilinks, graph, and a Tasks page. Session format is version 1; script autosave switches to full text above 10,000 commands; external length/mtime changes prevent unsafe script replay. [`docs/notepad/DESIGN.md`](https://github.com/heylyfe/LyfeOS/blob/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df/docs/notepad/DESIGN.md) records the headless-core/thin-frontend boundary and unrun Windows UI. | Do not import Tern's editor or task system. A board would only be another view of the same Markdown tasks if the owner wants Kanban visualization. |
| **Explorer / Search / Storage** | [`apps/explorer/README.md`](https://github.com/heylyfe/LyfeOS/blob/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df/apps/explorer/README.md) assigns tabs, file operations, previews, and storage UI to Explorer. [`apps/search/STORAGE_ADAPTER.md`](https://github.com/heylyfe/LyfeOS/blob/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df/apps/search/STORAGE_ADAPTER.md) defines read-only `LYFE-STORAGE-FEED 1` so Search need not parse Explorer's internal cache or build a second index. Search also uses documented Everything `WM_COPYDATA`. | Project file context should reference Explorer folders and Search capabilities, not reproduce file indexing or safe file operations in Workspaces. |
| **Sandbox** | [`apps/sandbox/src/policy.rs`](https://github.com/heylyfe/LyfeOS/blob/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df/apps/sandbox/src/policy.rs) models Standard/Strict policy, filesystem/network/GPU grants, tool rules, and caps. Standard defaults are CPU 50%, memory 4096 MiB, 256 processes, no network byte cap; Strict is 25%, 2048 MiB, 128 processes, network `Some(0)`. Gaming CPU is 10%/5%, with a 2 MiB/s network cap. **Implementation is much narrower:** [`docs/sandbox/ARCHITECTURE.md`](https://github.com/heylyfe/LyfeOS/blob/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df/docs/sandbox/ARCHITECTURE.md) says only the current-user Job Object portion exists on Windows. Open [PR #145](https://github.com/heylyfe/LyfeOS/pull/145), head [`2ed5fe3`](https://github.com/heylyfe/LyfeOS/tree/2ed5fe3a97c674f9da878984364ada784a60911a), explicitly states Strict currently changes budgets, not isolation. | Reuse Sandbox as the single process policy owner, but do not call current Job Objects security isolation. Agent integration is blocked for untrusted workloads until account/file/network/input/process-tree protections are real and tested. |
| **JARVIS** | [`docs/jarvis/ARCHITECTURE.md`](https://github.com/heylyfe/LyfeOS/blob/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df/docs/jarvis/ARCHITECTURE.md) defines deterministic router → optional model proposal → strict JSON/typed validation → independent policy → confirmation → typed execution → verification. No shell tool is registered; destructive actions are denied; Full Access is forced off at startup. The turn engine executes at most one typed tool per model intent, not an autonomous coding loop. Local inference uses isolated `llama-server` over authenticated loopback. Current prototype defaults are 4 GiB resident budget in normal/heavy/gaming and VRAM 6/4/2 GiB; pressure/standby are zero. These are policy defaults, not measured hardware capacity. | JARVIS already has the correct independent policy boundary. Do not create another agent policy engine or turn it into an ACP orchestrator. Older ~1 GB handoff targets are not the current prototype defaults. |
| **Packages** | [`apps/packages/README.md`](https://github.com/heylyfe/LyfeOS/blob/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df/apps/packages/README.md) assigns WinGet inventory/install/update and exact consent to Packages, using structured direct arguments and no shell. | Tern's on-demand agent/adapter installation must go through Packages and consent, not a hidden npm installer in Workspaces. |
| **Browser** | Wiki decision 0008 and `vibe/main` owner decisions select published Brave plus [`apps/browser-setup`](https://github.com/heylyfe/LyfeOS/tree/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df/apps/browser-setup), because a browser is too much to build/maintain. | Reject Tern browser blocks and WebView2 as a Workspace foundation. |
| **Monitor / Argus** | Owner documents require Argus branding/layout and AGPL obligations. Actual Monitor code is not merged in the reviewed `vibe/main` tree; JARVIS documents describe ports/adapters rather than a universal live telemetry bus. | Do not substitute Tern's task manager/profiler or create a second resource telemetry system. |
| **Resource Engine** | Existing resource policy and JARVIS adapter own adaptive contention/model residency decisions. | Workspace/agent work must consume Resource Engine state, not duplicate CPU/RAM/VRAM policy. |
| **Settings** | Shared per-user settings/providers exist; design tokens are shared, but the final UI framework is undecided. | Project-specific instructions and settings need schema ownership and precedence rules; they must not become an unvalidated side channel. |

## 3. Overlap and integration matrix

Every candidate below lists the existing owner, Tern counterpart, required change, dependencies, conflicts, benefit, and disposition. “Adopt” means adapt a concept, not necessarily copy source.

| Candidate | Existing LyfeOS component | Relevant Tern component | Required architectural change | Dependencies | Potential conflicts | Expected benefit | Disposition |
|---|---|---|---|---|---|---|---|
| Shared project identity | Workspaces `Project` and adapters | Daemon sessions/tabs/blocks | Add a versioned project-session descriptor referencing existing app IDs; define activation/restore reports and stale-ID behavior | Workspaces store; app adapter contracts; atomic per-user storage | Duplicate project models; unknown-field incompatibility because current serde models deny unknown fields; false persistence claims | One context switch restores a coherent project rather than isolated windows | **Adopt first** |
| Multiple terminal sessions | Terminal projects/sessions/layouts and external hosts | `lib/term`, PTY/ConPTY, daemon | Map descriptor to existing Terminal project/layout IDs; document that launch is not live-process restore | Windows Terminal/conhost/WezTerm/Alacritty; Terminal adapter | New emulator/daemon duplicates host role; ConPTY undocumented flags and threads | Reliable multi-session project launch with low new infrastructure | **Adopt mapping; reject emulator by default** |
| Live terminal attach/detach | No current persistent PTY owner | Daemon-owned screens and attach snapshots | First prove host support; only if absent, write a separate requirements/security/performance design | Host APIs, ConPTY, process-tree ownership, accessibility | Large new trusted service and terminal emulator; Windows compatibility | Continuing shells across window close | **Open; gate on demonstrated need** |
| Integrated editor | Notepad headless core and frontend trait | File blocks, editor, LSP | Add Notepad adapter for file/session IDs and project restore; expose LSP only through a separately approved Notepad capability | Notepad session format; selected UI framework; language-server process policy | Two editors, two undo/autosave/conflict models, resident LSPs | Project files reopen with less manual setup | **Extend Notepad; do not import Tern editor** |
| File management | Explorer, Search, Storage | Files pane, search, previews | Reference Explorer folders; use existing Search/Preview contracts | Explorer adapters; `LYFE-STORAGE-FEED 1`; Preview worker boundary | Duplicate indexing, unsafe file operations, second preview parser | Project root and documentation are easy to reach | **Use existing owners** |
| Markdown and tasks | Notepad Markdown/vault/Tasks page | Markdown surfaces and `lib/board` | If Kanban is wanted, add a view over the same Markdown checkboxes with conflict-safe write-back | Notepad parser/index; file watcher; atomic writes | Two task databases or competing checkbox semantics; board parser rewrites user prose | Optional Kanban without a new service | **Defer unless owner needs board view; never duplicate tasks** |
| Git status/diff | No dedicated LyfeOS Git client found in reviewed tree; Terminal can run Git CLI | `lib/git`, Git blocks, GitHub/review/AI features | Start with read-only repository root/status/diff adapter; leave mutations to confirmed Git CLI/existing tools | Git CLI; Explorer/Notepad adapters; credential policy | Large Git client, credential handling, destructive undo, duplicate GitHub integration | Useful project context without leaving the Workspace | **Small read-only adapter only; defer full client** |
| Browser | Brave + `browser-setup` | Browser blocks, `lib/webview`, WebView2 | None; open project documentation in Brave | Existing browser setup | Duplicate browser engine/processes/profile/permissions | No unique benefit sufficient to justify duplication | **Reject** |
| Package/agent installation | Packages WinGet/consent | ACP npm adapter installation and managed tools | Route any required installation through Packages with exact consent | Packages; WinGet/npm policy; SBOM | Hidden dependency installation and supply-chain risk | Reproducible approved tool setup | **Use Packages; no silent installer** |
| Coding-agent processes | Terminal agent runner + Sandbox policy | ACP client and agent catalog | Associate external agent process/session IDs with Project; launch direct argv under Sandbox | Sandbox isolation; Terminal runner; agent-specific session resume | Second orchestrator; shell execution; unconfined host tools; process-tree leaks | Uniform project context across agent CLIs | **Adopt process association; optional ACP later** |
| Local models | JARVIS `ModelManager`, Resource Engine adapter | External omp/OpenAI-compatible/Ollama endpoints | No Tern inference import; expose only approved typed JARVIS capabilities | Authenticated loopback; Resource Engine budgets | Duplicate model residency, VRAM governance, and policy | Local assistance under existing resource limits | **Keep JARVIS/Resource Engine** |
| Agent permissions | JARVIS independent policy + Sandbox | ACP `HostTools`, plugin capabilities | Default-deny typed host tools; independent confirmation and audit; map every request to Sandbox/JARVIS policy | Canonical path scope; direct argv; cancellation; emergency stop | Tern defaults to served fs/terminal and uses a shell; prompt injection | Uniform least-privilege behavior | **Required before any agent integration** |
| Structured app panels | No general panel protocol; fragmented app-specific contracts | TSP documents/frames/regions | First select UI framework and prove need; then specify small authenticated LyfeOS panel contract | Named-pipe IPC; schema/versioning; UI Automation; rendering benchmarks | Second UI stack, arbitrary CSS/HTML, unbounded documents, inaccessible custom widgets | Native app panels inside a Workspace without each app owning chrome | **Defer; do not adopt TSP unchanged** |
| Extensions/plugins | No general LyfeOS plugin runtime | Luau host/window VMs and capabilities | No default runtime. If needed later, design signed default-deny extensions using existing policy | Package signing; Sandbox; capability broker; versioned API | Broad trusted APIs, JIT, per-window VMs, persistent host, supply chain | Extensibility | **Avoid for now** |
| SQLite/data tables | No core Workspace database requirement | `lib/db`, SQLite/Parquet/CSV blocks | Independent app only after a concrete requirement | Rusqlite/Arrow/Parquet/onig and file parsers | Large dependency and untrusted-file attack surface | Specialized data inspection | **Defer/reject as Workspace foundation** |
| Notebooks | No core Workspace Python requirement | `lib/notebook` custom Python kernel | Independent opt-in tool only if owner relaxes no-Python constraint | Python interpreter, kernel process, rich-output parsers | Violates current Sandbox non-goal; arbitrary code execution | Notebook editing/execution | **Reject for core Workspaces** |
| Remote sessions | No general LyfeOS remote session service in reviewed contracts | SSH/UDP/relay, STUN/NAT-PMP/PCP/UPnP, screen control | Separate threat model and owner approval; loopback/LAN-only default | Authentication, network policy, screen/input permission | Public exposure, credential/session hijacking, input injection | Remote access | **Do not adopt or expose** |
| Shared rendering | Design tokens + undecided UI framework | `stencil-ui`, `stencil-gfx`, Direct3D 11 | Complete existing UI benchmark/selection first | Accessibility, mixed DPI, GPU/RAM measurements, license audit | Second retained CSS/GPU stack; violates solid static minimal design | Consistent rendering only if independently selected | **Do not add Tern stack** |
| Telemetry/task manager | Argus/Monitor + Resource Engine | Tern process list/profiler/screen blocks | Consume existing telemetry contracts | Monitor implementation and Resource Engine | Duplicate polling and inaccurate resource accounting | Project resource visibility | **Use existing owners** |

## 4. Workspace architecture options

The options are evaluated against the actual `Project` adapter model, not against a blank slate.

| Option | Description | Benefits | Costs/risks | Verdict |
|---|---|---|---|---|
| **A. Integrate directly into existing Workspace system** | Workspaces owns terminal sessions, editor, Git, files, agents, tasks, and panels | One coherent object and UI; potentially simple user experience | Workspaces becomes a monolithic IDE and duplicates Terminal/Notepad/Explorer/Sandbox/JARVIS; large trusted persistent service; violates standalone-app direction | **Reject as stated.** Direct ownership is wrong; direct coordination is right. |
| **B. Dedicated LyfeOS Development Workspace** | A separate development product contains the Tern-like environment while normal Workspaces remains layout-only | Clear scope; avoids changing current layout engine | Creates a second workspace/project model and another IDE; users must choose between overlapping systems; duplicates existing apps | **Reject.** No evidence justifies a separate product category. |
| **C. Independent applications over a shared protocol** | Every capability remains independent and communicates through a universal bus/panel protocol | Strong ownership boundaries and replaceability | A universal protocol is itself major infrastructure; current contracts are fragmented; high risk of designing a bus before proving messages; does not by itself provide project persistence | **Partially adopt.** Independent apps are correct; universal protocol first is premature. |
| **D. Hybrid** | Extend Workspaces coordination and app adapters; add only proven shared infrastructure; defer universal panels | Reuses current `Project`; preserves app ownership; incremental value; small initial contracts; optional ACP/panel later | Requires disciplined identity/versioning and avoidance of a slow drift toward a universal bus | **Recommend.** |

### 4.1 Why D fits the current code

**[Verified]** `Project` already depends on none of the apps it coordinates; integrations are traits, activation steps report independently, and game-safe pause prevents focus-stealing activation. This is precisely the boundary needed for a persistent project environment.

**[Verified]** Current `Project` fields are `name`, `workspace`, optional `terminal_session`, optional `audio_preset`, `folders`, and optional `agent_task`. Serialization uses `deny_unknown_fields`. Adding unrecognized fields without a migration would make older readers reject new files.

**[Recommendation]** Initially add a separate versioned **project-session sidecar** that references an existing `Project` by stable ID/name and stores only references to app-owned state. Do not silently change the current `Project` TOML contract. If the owner later wants one file, design an explicit schema migration/version bump across Workspaces and PR #146 rather than relying on unknown-field tolerance.

### 4.2 Recommended logical architecture

```text
Explicit user action: activate Project
                |
                v
       Workspaces coordinator
       - existing monitor layout/rules
       - existing Project definition
       - versioned project-session references
       - per-adapter dry-run/result/stale-ID reporting
                |
        authenticated per-user IPC
       (typed, bounded, versioned)
                |
   +------------+------------+------------+-------------+
   |            |            |            |             |
Terminal     Notepad      Explorer     Sandbox       JARVIS
sessions     files/tasks  folders      process       typed policy,
and layouts  and sessions search       policy        local models
   |            |            |            |             |
   +------------+------------+------------+-------------+
                |
       app-owned authoritative state
       external agents as independent processes
       Brave, Packages, Argus, Resource Engine
```

**[Recommendation]** The descriptor should contain references, not copied buffers, terminal scrollback, credentials, access tokens, or a second file index. Example shape only—not an implemented format:

```text
LYFE-WORKSPACE-SESSION 1
project: lyfeos
workspace: Development
terminal: { project: lyfeos, layout: dev }
notepad: { session: worktree-a, files: [README.md, docs/ARCHITECTURE.md] }
explorer: { folders: [D:\Source\LyfeOS] }
sandbox: { profile: standard-dev }
agents: [ { provider: codex, session: external-session-id } ]
persistence: { terminal: launched-not-attached, notepad: app-owned, agents: provider-owned }
```

Actual field names, path canonicalization, ID generation, and serialization remain design work. The descriptor must record **what kind of restore each app actually provides** so the UI never says “restored” when it only launched a new process.

## 5. Surface Protocol versus LyfeOS integration needs

### 5.1 What TSP would solve

**[Verified]** TSP provides a program-driven semantic UI tree, stable IDs, incremental operations, native rendering, input events, backpressure, snapshots, scoped CSS, blobs, and multiple surface modes. It could reduce custom chrome for apps that want to expose interactive content inside a host.

### 5.2 What LyfeOS already has

| Existing contract | Verified status | Reuse implication |
|---|---|---|
| `LYFE-STORAGE-FEED 1` | Versioned read-only Storage → Search feed; malformed/stale data falls back; bounded lines/content | A good example of a narrow versioned contract with no duplicate index. |
| `PREVIEW-IPC/1` | [`docs/preview/EXPLORER_IPC.md`](https://github.com/heylyfe/LyfeOS/blob/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df/docs/preview/EXPLORER_IPC.md) describes a target named pipe `\\.\pipe\ExplorerPreview-<session>` with ACL; production pipe/ACL is not implemented. Current adapter is bounded JSON-lines stdio. | Do not claim a production authenticated pipe already exists. Preview's disposable-worker boundary is a useful security model. |
| `JARVIS-VOICE-CONTRACT 1` | [`docs/jarvis/VOICE-CONTRACT.md`](https://github.com/heylyfe/LyfeOS/blob/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df/docs/jarvis/VOICE-CONTRACT.md) starts with in-process Rust traits and requires authenticated per-user IPC at a later process boundary, rejecting remote callers | Voice stdio is not a general authenticated Core IPC bus. |
| Resource Engine → JARVIS | Adapter maps `DirectiveV1` to public model/resource APIs with fake-replay tests; no general authenticated external-worker instrumentation | Reuse typed resource directives rather than create a second resource protocol. |
| Everything | Search uses documented `WM_COPYDATA` | Application-specific Windows IPC remains appropriate where it already exists. |
| Echo | Loopback control uses a token file under `%USERPROFILE%\.freefall\control-8765.json` | A specific local integration, not a universal LyfeOS authentication framework. |
| Terminal/Notepad/Workspaces | Public Rust/C++ models and traits plus CLI/adapters | Prefer these typed boundaries before inventing a universal message bus. |

**[Verified]** There is no general LyfeOS application-plugin protocol or authenticated general JARVIS Core IPC in the reviewed tree.

### 5.3 Reuse assessment

| TSP concept | Generalize? | Reason |
|---|---|---|
| APC/OSC 877 framing | **No** | Requires pty/ConPTY behavior irrelevant to most LyfeOS apps. |
| Grid-row anchor and inline/flow/screen modes | **No, not initially** | Terminal-scrollback semantics are too specific. A future panel host can define its own dock/panel lifetime. |
| Semantic node tree | **Conditionally** | Useful only if the selected UI framework can map a small accessible vocabulary without a parallel layout engine. |
| Stable IDs and atomic incremental patches | **Yes** | Prevents full-state resend and preserves focus/selection when designed correctly. |
| Credits/acknowledgements | **Yes, adapted** | Provides backpressure; named-pipe request leases or sequence acknowledgements can achieve it without terminal credits. |
| Visibility suspend/resume | **Yes** | Required by LyfeOS design; must cover rendering and expensive producer work. |
| `settle` and retention budgets | **Yes** | Bounds memory and allows old content eviction; define explicit persistence instead of implicit history. |
| Snapshot replay | **Conditionally** | Useful for live views, but app-owned documents should remain authoritative; do not snapshot secrets or arbitrary process state. |
| Surface-scoped CSS | **No by default** | Conflicts with shared design tokens and static solid-surface direction; use typed style variants/tokens. |
| Fixed node/attribute allowlists | **Yes** | Reduces active-content risk; pair with strict schema and accessible names/roles. |
| Luau plugin execution | **No** | Not required for structured data/panel messages and conflicts with least privilege. |
| Tern daemon/renderer/SDK | **No by default** | Each imports substantial infrastructure and maintenance. |

**[Recommendation]** First implement only the project-session messages needed by existing adapters. A panel contract should be a later separately reviewed specification with threat model, accessibility plan, version tests, fuzzing, and performance gates. It should not be justified solely because TSP exists.

## 6. Unified agent environment

### 6.1 Provider comparison

| Provider | Tern verified support | LyfeOS current support | Recommended route |
|---|---|---|---|
| Claude Code | Built-in ACP via npm adapter, fallback `0.118.1` | Terminal provider entry; disabled by default and confirmed per call | Independent process associated with Project; optional ACP adapter after validation |
| Codex | Built-in ACP via npm adapter, fallback `2.13.0` | Terminal provider entry | Same |
| OpenCode | **Not built in**; custom command only if installed version speaks ACP | Not listed in current Terminal providers | Add provider configuration only after installed-version/ACP verification; do not claim current support |
| Other ACP agents | Custom program/argv/env | No universal ACP client | Optional typed ACP adapter; Packages handles installation |
| Local models | External endpoints exist, but no comparable unified local inference/resource manager | JARVIS local `llama-server`, ModelManager, Resource Engine | Keep JARVIS; expose bounded typed capabilities, not arbitrary model tool execution |
| JARVIS | Not a Tern built-in agent | Active prototype with independent policy/confirmation | Remains policy/model governor, not another coding CLI orchestrated by Tern |

### 6.2 Process, persistence, permission, and isolation requirements

**[Recommendation]** A unified environment should mean **one project association and consistent policy**, not one agent process model forced onto every provider.

- **Processes:** direct argv, no shell string; explicit cwd/environment; no credentials in descriptor; Package-approved executables; independent provider processes.
- ** attachment:** store provider plus provider-generated session ID and Project ID. Resume only when the provider confirms support; otherwise report “new session,” not “restored.”
- **Persistence:** provider owns chat history/model state; Terminal owns launch configuration; Notepad owns buffers; Workspaces owns references. No Workspaces daemon should hold agent stdio indefinitely just to preserve a session.
- **Permissions:** Sandbox owns OS/process restrictions; JARVIS independently validates typed requests and confirmation. Agent output and repository instructions are untrusted data, never permission grants.
- **Host tools:** default refused. If needed, expose narrow read/search/diff operations first. Writes, launches, network, and destructive operations require separate policy and confirmation.
- **Cancellation:** cooperative cancellation plus verified process-tree cleanup. A direct-child exit is not proof that descendants died; cleanup failure remains visible and blocks unsafe reuse.
- **Resource isolation:** consume Resource Engine budgets and gaming/pressure state. Job Objects alone are not a security boundary; current Sandbox Strict UI says so explicitly.
- **Audit/emergency stop:** metadata-only bounded logs with redaction, visible provider/session/project IDs, and one stop path that reports any survivor or unknown process.

**[Interpretation]** ACP can reduce provider-specific JSON-RPC code, but it does not solve process isolation, permissions, persistence, or prompt injection. Those remain LyfeOS responsibilities.

## 7. Ownership recommendation

### 7.1 What should become part of Workspaces

**[Recommendation]**

- Existing monitor layouts, rules, capture, apply, undo, and game-safe behavior.
- Existing `Project` activation and adapter pattern.
- A versioned project-session reference descriptor and honest per-app restore status.
- Dry-run/preview, stale/missing app/session detection, independent failure reports, and explicit user consent for launching agents or changing files.
- Project-specific **references** to documentation, instructions, tasks, repository root, terminal layout, Notepad session, Sandbox profile, and agent session IDs.
- Optional later: a small host for approved native panels, only after UI/protocol gates.

### 7.2 What should remain independent applications

**[Recommendation]**

- Terminal emulation and shell processes in the selected external terminal hosts.
- Editor buffers, undo, autosave, Markdown/vault/tasks in Notepad.
- File operations, storage analysis/indexing, search, previews in Explorer/Search/Storage/Preview.
- Git credentials and mutations in Git CLI/existing approved tools; Packages for software installation.
- Browser profiles and web content in Brave.
- Telemetry in Argus/Monitor; adaptive resource policy in Resource Engine.
- Agent provider history and model-specific state in the provider; local inference in JARVIS.
- SQLite, notebooks, canvas, remote screen control, and other specialized tools as independent opt-in apps if ever required.

### 7.3 What should integrate with JARVIS

**[Recommendation]**

- Typed project-context queries such as “which files are open?” only through authenticated, bounded, read-only adapters.
- Independent validation/policy/confirmation for any JARVIS-proposed file, launch, settings, or network action.
- Local model residency and Resource Engine directives.
- Bounded project instructions supplied as **untrusted context**, with explicit user selection and no ability to grant tools or approve actions.
- Audit and emergency stop.

JARVIS should **not** receive a universal shell, become the owner of every coding-agent process, automatically execute a multi-step coding loop, or treat Workspace/agent output as trusted instructions.

## 8. Windows, performance, and security comparison

### 8.1 Rendering and dependencies

**[Verified]** Tern has a Direct3D 11 backend and WebView2 integration, so “Windows unsupported” would be false. The issue is fit: LyfeOS has not selected its shared UI framework, and Tern would add a retained CSS/layout/text/GPU stack with custom rendering and accessibility behavior.

**[Verified]** LyfeOS design rules require solid surfaces, no unnecessary glass/blur/live shaders/constant animation, keyboard/screen-reader/DPI/contrast/reduced-motion support, hidden-rendering suspension, and no unnecessary Chromium/Electron or persistent services ([`AGENTS.md`](https://github.com/heylyfe/LyfeOS/blob/7bfbfc6d7d3b108377bab4aa5b13f8de9703c7df/AGENTS.md)).

**[Recommendation]** Do not introduce Tern's renderer, WebView2, or bundled ConPTY. Reuse native hosts and the eventual shared UI choice. Any panel prototype must compare against the current app, not only against Electron.

### 8.2 Required target-hardware measurements

**[Recommendation]** On the documented Ryzen 5 9600X, RX 9060 XT 16 GB, 16 GB DDR5 target, measure current LyfeOS first, then any prototype under identical workloads:

- cold and warm start to first frame and interactive readiness;
- idle private/working-set/commit and total process-tree memory, including GPU/dedicated/shared VRAM where available;
- CPU and GPU at idle, hidden, occluded, active output, and Resource Engine gaming/pressure states;
- many terminal panes, large scrollback, large documents, many panels, and several agents;
- suspend/resume/reboot/crash recovery and monitor/DPI changes;
- frame-time distribution, input latency, power where measurable, and variance across repeated runs.

**[Open]** No such comparative Windows measurements exist in this research. Tern's checked-in Linux/macOS numbers cannot fill that gap.

### 8.3 Security differences that block direct reuse

| Area | Tern behavior | LyfeOS requirement/conflict |
|---|---|---|
| ConPTY | Bundled console components and undocumented flags `0x2`/`0x4` | Supported documented APIs only; avoid custom console stack |
| ACP host tools | Served by default; terminal commands through PowerShell | Direct argv/no-shell, default-deny, independent confirmation |
| Ordinary plugins | Broad user authority; Luau sandbox is robustness, not security | Least privilege, explicit consent, signed/default-deny extensions |
| Persistent daemon | Per-user authoritative sessions and snapshots | On-demand services; clear lifecycle, IPC ACL, snapshot secrecy, and emergency stop required |
| Remote | Relay/STUN/NAT traversal/screen control options | No public exposure or broad listeners; separate owner-approved threat model |
| Sandbox | TSP/plugin/VM/window boundaries are not equivalent to OS isolation | Sandbox must provide real account/file/network/input/process controls; Job Objects alone insufficient |

## 9. Licensing and project-contract comparison

**[Verified]** Tern root/SDK MIT licensing permits selective source reuse with notices, but LyfeOS [`docs/THIRD_PARTY.md`](https://github.com/heylyfe/LyfeOS/blob/d763fa2404cab2233431017c0d5bc91ebe3263ee/docs/THIRD_PARTY.md) requires exact upstream URL, commit, license, dependencies, security, redistribution obligations, notices, and SBOM. Tern's full notices include MPL-2.0 and other third-party terms; component-specific review is mandatory.

**[Verified]** LyfeOS also has its own upstream obligations: Monitor retains Argus branding/layout and AGPL requirements; Preview records MPL obligations for unmodified `resvg`/`usvg`; other apps have their own notices. Importing Tern code would add another attribution and license graph, not replace these.

**[Recommendation]** Borrow architecture independently. Do not copy Tern source into Workspaces, Terminal, Notepad, or JARVIS merely because the root license is MIT. If a small component is later imported, record the exact files, copyright/notice, activated dependencies, source-offer obligations, and distribution method before merging.

## 10. Ranked architectural opportunities

Ranking considers user value, implementation complexity, performance impact, architectural risk, and dependencies. It is a priority order, not permission to implement.

| Rank | Opportunity | Value | Complexity | Performance impact | Architectural risk | Dependencies | Decision |
|---:|---|---|---|---|---|---|---|
| 1 | Versioned project-session references and adapter reports | Very high | Low-medium | Very low | Low-medium | Workspaces store; existing app IDs | **Start here** |
| 2 | Terminal/Notepad/Explorer project restore through existing owners | High | Medium | Low | Low-medium | App adapters; honest persistence matrix | **Next** |
| 3 | Authenticated bounded per-user IPC for required adapters | High | Medium-high | Low if on demand | Medium | Named-pipe ACL, schemas, cancellation, audit | **Foundational only where needed** |
| 4 | Project-associated external agent processes | High | Medium-high | Medium | High until Sandbox isolation is real | Terminal, Sandbox, provider resume, Resource Engine | **Gate on security** |
| 5 | Optional ACP adapter | Medium | High | Medium | High | Provider ACP support, direct-argv host tools, JARVIS/Sandbox policy | **Prototype only after 1–4** |
| 6 | Read-only Git status/diff context | Medium | Medium | Low-medium | Medium | Git CLI, canonical repository identity, credential redaction | **Small adapter only** |
| 7 | Markdown Kanban view over Notepad tasks | Medium | Medium | Low | Medium | Notepad parser/watcher/atomic writes | **Only if owner wants it** |
| 8 | Live terminal attach/detach | High if required | Very high | High | Very high | ConPTY/host support, daemon, accessibility, process security | **Open requirement; avoid by default** |
| 9 | LyfeOS semantic panel protocol | Medium-unknown | Very high | Medium-high | Very high | UI framework, IPC, accessibility, schema/fuzzing, rendering | **Defer pending measured need** |
| 10 | Tern editor/Git/browser/SQLite/Jupyter/plugin/renderer imports | Low relative to duplication | Very high | High | Very high | Large dependency and license trees | **Reject by default** |

## 11. Risks, non-goals, and unanswered questions

### Non-goals for any Tern-inspired work

**[Recommendation]**

- No replacement terminal emulator, editor, browser, package manager, resource engine, task database, or agent sandbox.
- No modification of `ROADMAP.md`, silent merging to `main`, OS image work, services, kernel drivers, injection, anti-cheat bypass, or public remote exposure.
- No automatic agent execution, hidden package installation, arbitrary CSS/HTML/script panels, or credentials in project descriptors.
- No claim of persistence, isolation, accessibility, performance, or Windows compatibility without physical evidence.

### Questions that can change the architecture

1. **[Open]** Do external terminal hosts meet the required live-session behavior? If yes, no embedded terminal work is justified.
2. **[Open]** Which app-owned session formats are stable enough to reference, and which need versioned public contracts first?
3. **[Open]** Is a sidecar descriptor acceptable to the owner, or should a schema-v2 `Project` migration be designed immediately?
4. **[Open]** What exact cross-app IPC messages are necessary? Avoid building a universal bus before this list exists.
5. **[Open]** Can Sandbox implement and verify genuine isolation and descendant cleanup on Windows?
6. **[Open]** Which agent providers and versions actually support ACP and safe direct-argv host tools on Windows?
7. **[Open]** Does the owner want a Kanban view given Notepad's existing Tasks page?
8. **[Open]** Which UI framework will be selected, and is there a real panel use case that native app windows cannot satisfy?
9. **[Open]** What measured resource budget is acceptable for project coordination on the target PC?
10. **[Open]** Is any source reuse valuable enough to justify its component-specific license and maintenance audit?

---

**Architectural conclusion:** Tern can inform a more persistent LyfeOS Workspace, but the winning change is not “embed Tern.” It is a small, honest coordination layer over the capable applications LyfeOS already owns. The highest-value work is project identity and restoration; the highest-risk work is live process ownership, universal panels, and agent authority. Keep the first, gate the second, and defer the third.
