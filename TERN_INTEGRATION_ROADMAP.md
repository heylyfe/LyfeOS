# Tern-inspired LyfeOS integration roadmap

**Status:** recommendation only; no implementation authorized by this document

**Snapshot:** 2026-12-22T17:54:41Z

**Evidence:** [TERN_RESEARCH.md](TERN_RESEARCH.md)

**Architecture and options:** [TERN_ARCHITECTURE_COMPARISON.md](TERN_ARCHITECTURE_COMPARISON.md)

Labels: **[Verified]** source-checked current state; **[Recommendation]** proposed future work; **[Open]** decision or measurement still required. This roadmap does not modify `ROADMAP.md`, approve merging to `main`, or authorize services, OS changes, public network exposure, or agent execution.

## 1. Concrete recommendation

**[Recommendation] Adopt a hybrid project-coordination architecture (option D), not Tern itself.**

1. **Extend the existing Workspaces `Project` adapter model.** Keep Workspaces responsible for explicit project activation, monitor layouts, and per-adapter results. Add a versioned project-session reference descriptor rather than making Workspaces own application state.
2. **Reuse every existing domain owner.** Terminal launches sessions; Notepad owns editor/Markdown/tasks; Explorer/Search/Storage own files; Packages owns installation; Brave owns web; Sandbox owns process policy; JARVIS owns local models and independent AI policy; Argus/Monitor and Resource Engine own telemetry/resources.
3. **Define persistence honestly.** Distinguish “launched a new process,” “reopened app-owned history,” “resumed a provider session,” and “attached to the same live process.” Never present the first three as transparent process continuity.
4. **Add only necessary shared infrastructure.** Start with typed adapter contracts and a small versioned sidecar. Introduce authenticated per-user named-pipe IPC only for messages that cannot use existing traits/CLIs. Do not start with a universal bus.
5. **Treat agents as independent processes attached to Projects.** Use direct argv and Sandbox/JARVIS policy. ACP is an optional provider adapter after security and Windows tests, not a new orchestration layer.
6. **Defer Surface-like panels.** First select the shared UI framework and prove a user need. If justified, specify a new bounded, accessible LyfeOS panel contract; do not import TSP's pty transport, ConPTY requirements, daemon, arbitrary CSS, or renderer.
7. **Prefer independent architectural adaptation over source copying.** Tern root/SDK MIT notices help only after component-specific dependency and asset review.

### 1.1 Adopt from Tern

| Adopt | How it appears in LyfeOS |
|---|---|
| Authoritative app-owned state with attachable views | App session IDs referenced by a Project; no Workspaces-owned copy of buffers or agent history |
| Stable IDs and incremental updates | Versioned adapter messages with generation/session identity and stale-message rejection |
| Credits/backpressure | Bounded requests, acknowledgements/leases, cancellation, and producer suspension |
| Visibility awareness | Hidden/occluded panels and expensive producers suspend; attached does not imply visible |
| Settling and retention | Explicit live-versus-historical state and bounded caches; user data is never silently evicted |
| Explicit restore classifications | Per-app persistence matrix and truthful UI status |
| Fixed content/capability allowlists | Typed messages and default-deny capabilities, not arbitrary HTML/CSS/Luau |
| File-backed Markdown board concept | Optional Notepad Kanban **view** over existing tasks, only if requested |
| UI-independent cores | Headless contract tests before Win32 integration, matching existing LyfeOS practice |

### 1.2 Avoid from Tern

- Tern's full application, session daemon, `stencil-ui`/`stencil-gfx`, and second CSS/GPU stack.
- TSP over APC/OSC 877 as general LyfeOS IPC; bundled `conpty.dll`/`OpenConsole.exe`; undocumented ConPTY flags.
- A new embedded terminal emulator without a proven unmet host requirement.
- Tern's editor/LSP, Git client/GitHub/review system, browser/WebView2, SQLite/Parquet stack, Python notebooks, canvas, and screen-control stack as Workspace foundations.
- Ordinary trusted Luau plugins, native code generation, per-window plugin VMs, and persistent plugin hosts.
- ACP host tools that default to served filesystem/terminal access or execute through PowerShell.
- Remote relay, public STUN, NAT-PMP/PCP/UPnP, broad listeners, or remote input injection.
- Silent npm/tool installation, credentials in project files, automatic agent startup, or claims that Job Objects/virtual displays/VMs alone are security isolation.

### 1.3 Ownership allocation

| Capability | Workspace role | Independent owner | JARVIS role |
|---|---|---|---|
| Monitor layout and project activation | **Owner/coordinator** | Workspaces app and PR #146 UI | May propose typed activation only after confirmation |
| Terminal profiles/layouts/processes | References project/layout/session IDs | Terminal + Windows Terminal/conhost/WezTerm/Alacritty | No shell or terminal emulation |
| Editor/files/Markdown/tasks | References files/session IDs | Notepad; Explorer for file operations | Bounded read-only context and independently confirmed typed edits |
| Git | References repository root and read-only status | Git CLI/approved tools; Notepad/Explorer for display | Summarize diffs as untrusted context; no automatic stage/commit/push |
| Packages | References approved tool requirements | Packages/WinGet and exact consent | No hidden installation |
| Browser | Opens links on request | Brave/`browser-setup` | No embedded browser |
| Coding agents | Stores provider/session references | Independent provider processes under Terminal/Sandbox | Independent policy/confirmation; not universal orchestrator |
| Local models | Supplies explicitly selected project context | JARVIS inference lifecycle | Model residency, typed proposals, policy, audit, stop |
| Telemetry/resources | Displays approved status | Argus/Monitor + Resource Engine | Consumes directives; does not duplicate polling |
| Structured panels | Possible future host | Individual apps retain state and capabilities | Typed permissions only; no arbitrary panel authority |

## 2. Ranked integration portfolio

This is the implementation order recommended by value and risk. Complexity and impact are relative estimates, not measurements.

| Rank | Integration | Value | Complexity | Performance impact | Architectural risk | Dependencies | Recommendation |
|---:|---|---|---|---|---|---|---|
| 1 | Versioned project-session descriptor and persistence matrix | Very high | Low-medium | Very low | Low-medium | Workspaces store, stable app IDs, owner format decision | **Phase 1–2; highest value/lowest risk** |
| 2 | Terminal/Notepad/Explorer restoration through existing adapters | High | Medium | Low | Low-medium | Existing session formats and adapter contracts | **Phase 2–3** |
| 3 | Authenticated bounded IPC for necessary cross-process adapters | High | Medium-high | Low when on demand | Medium | Pipe ACL, schema/version tests, cancellation, audit | **Phase 1 only where required** |
| 4 | Read-only Git/project context | Medium-high | Medium | Low-medium | Medium | Git CLI, canonical repo identity, redaction, cancellation | **Phase 3; no full client** |
| 5 | Project-associated external agent processes | High | Medium-high | Medium | High | Sandbox isolation, direct argv, provider resume, Resource Engine | **Phase 4; security gate** |
| 6 | Optional ACP adapter | Medium | High | Medium | High | Verified provider support, default-deny host tools, JARVIS/Sandbox | **Phase 4 prototype only** |
| 7 | Optional Notepad Kanban view | Medium | Medium | Low | Medium | Notepad parser/watcher/atomic write/conflict model | **Phase 3 or 5 only on owner request** |
| 8 | Live terminal attach/detach | Potentially high | Very high | High | Very high | Host capability proof, ConPTY/daemon/security/accessibility design | **Open spike; avoid by default** |
| 9 | LyfeOS semantic panel protocol | Unknown until use case | Very high | Medium-high | Very high | UI framework, IPC, UI Automation, fuzzing, rendering benchmarks | **Phase 5 gated prototype** |
| 10 | Tern editor/browser/database/notebook/plugin/renderer imports | Low net value | Very high | High | Very high | Large dependency/license/security trees | **Do not schedule** |

## 3. Existing components that would need modification

**[Recommendation]** These are future change candidates, not changes made by this research.

| Component | Required future modification | Must not change |
|---|---|---|
| **Workspaces core** | Add project-session reference model, adapter capability/restore queries, stale-ID handling, and independent restore reports | Existing layout/rules, game-safe pause, verified window placement, deny list, and in-memory undo semantics |
| **Workspaces store/UI (coordinate with PR #146)** | Versioned atomic sidecar or explicitly migrated schema; setup cards show per-app restore status and partial failures | Current `%LOCALAPPDATA%\LyfeOS\Workspaces` ownership, atomic writes, capture/undo, and no-background-service model |
| **Terminal** | Expose stable project/layout/session IDs and a capability report distinguishing launch from attach/resume | Direct argv/no-shell, external hosts, disabled-by-default agent runner, fresh confirmation, output caps |
| **Notepad** | Expose versioned project/session references and optional task-view adapter | Editor core, undo/conflict handling, atomic saves/autosave, vault ownership, existing Tasks page |
| **Explorer/Search/Preview** | Expose only required folder/project context through existing adapters | Safe file operations, storage index, `LYFE-STORAGE-FEED 1`, preview worker isolation |
| **Sandbox** | Complete and verify real account/file/network/input/GPU/process-tree protections before untrusted agents; expose session/profile IDs | Current policy model as single owner; no second agent sandbox; no kernel/injection/anti-cheat bypass |
| **JARVIS** | Add bounded typed project-context adapters if needed; keep independent policy and confirmation | No shell tool, destructive denial, Full Access off at startup, one typed tool per intent, local resource governance |
| **Packages** | Add approved development-tool requirements if needed | Exact consent, direct structured arguments, no silent dependency installation |
| **Resource Engine** | Supply project/agent resource directives and telemetry through existing adapter | Adaptive policy and gaming/pressure behavior; no second resource governor |
| **Settings/design tokens** | Define project-setting schema, precedence, and accessible presentation | Shared owner settings and solid static design; no arbitrary panel CSS |
| **Shared UI framework** | Complete selection/benchmark before any embedded panel host | No Tern UI stack inserted ahead of the existing evaluation |
| **Argus/Monitor** | No Tern-driven redesign; expose approved latest-sample contract when available | Argus branding/layout and AGPL obligations |

## 4. Phase 1 — Foundations and compatibility

**Goal:** establish the smallest contract and evidence base needed before changing behavior.

### Work items

1. **Record current-state persistence matrix.** For Workspaces, Terminal, Notepad, Explorer, Sandbox, JARVIS, and each agent provider, document behavior across window close, app exit, crash, reboot, logoff, monitor removal, and stale session IDs.
2. **Choose the descriptor route with the owner.** Preferred initial route: a versioned sidecar referencing the existing `Project`, because current serde models use `deny_unknown_fields`. Alternative: an explicitly versioned `Project` schema migration coordinated with PR #146.
3. **Inventory only required messages.** Examples: resolve project/layout/session IDs, open Notepad files, open Explorer folders, query restore capability, cancel activation. Do not specify generic arbitrary UI or execution messages.
4. **Write the IPC threat model.** Cover cross-user callers, remote pipe paths, squatting, message flooding, malformed schemas, stale generations, secret leakage, cancellation, malicious repositories, and compromised apps.
5. **Establish the Windows performance baseline.** Measure current apps before adding coordination code, on the documented Ryzen 5 9600X / RX 9060 XT 16 GB / 16 GB DDR5 machine.
6. **Decide whether any live-terminal requirement exists.** Test existing hosts first. If they meet the need, close the embedded-terminal question.
7. **Record license reuse policy.** No Tern source import without exact file/dependency/asset audit and notices.

### Recommended infrastructure

- Versioned descriptor with strict schema, canonical project/app/session IDs, atomic per-user writes, backup/rollback, and no credentials.
- Typed adapter capabilities: `launch`, `restore-history`, `resume-provider-session`, `attach-live`, `unavailable`, plus error/stale status.
- Existing in-process traits/CLIs where sufficient.
- Only where cross-process IPC is necessary: an authenticated per-user named pipe with a per-session randomized name, correct ACL, server/client identity verification, remote-caller rejection, strict message bounds, deadlines, cancellation, and metadata-only audit.

### Acceptance criteria

- The owner approves the descriptor route and written ownership boundaries; no second project engine is introduced.
- Every referenced app states what it restores and what it does not; UI wording matches actual behavior.
- Unsupported descriptor/IPC versions fail closed with a readable error; older current `Project` files remain readable.
- No descriptor contains access tokens, API keys, passwords, or agent credentials.
- Required messages have schema, size/count/time limits, cancellation, generation identity, and audit behavior.
- Any pipe implementation rejects other users and remote callers in physical Windows tests; no broad listener or network endpoint exists.
- Idle coordination adds no persistent thread, timer, polling loop, or service.
- Baseline measurements and variance are recorded; no Tern numbers are substituted for LyfeOS measurements.
- The live-terminal requirement is either demonstrated with host evidence or explicitly deferred.

### Testing requirements

- **Unit/contract:** valid/invalid descriptors, unknown versions/fields, duplicate IDs, non-canonical paths, stale app/session IDs, partial adapter availability, and rollback.
- **Fault injection:** torn writes, crash between descriptor and app updates, unavailable apps, timeout, cancellation after partial activation, and restart during restore.
- **IPC security:** cross-user and remote connection attempts, pipe squatting, oversized/fragmented messages, wrong ACL, invalid client identity, flood, deadlock, and secret-redaction checks.
- **Fuzz:** descriptor/parser/message decoders with malformed UTF-8, nesting, counts, lengths, and random byte streams; no panic, unbounded allocation, or accepted invalid message.
- **Physical Windows:** ACL/identity, paths with spaces/Unicode/UNC, mixed DPI, monitor unplug, logoff/reboot, and offline behavior.
- **Performance:** repeated cold/warm activation and idle measurements against the Phase 1 baseline; report median and spread, not a single best run.
- **Accessibility:** keyboard-only dry run/activation, visible focus, Narrator status/errors, high contrast, reduced motion, and 100%/125%/150%/200% DPI.

**Exit gate:** stop if the descriptor duplicates app state, requires a resident coordinator, weakens current contracts, or cannot demonstrate necessary messages.

## 5. Phase 2 — Workspace integration and honest persistence

**Goal:** make Project activation restore a coherent working context using existing applications.

### Work items

1. Implement the approved project-session reference descriptor and atomic store after Phase 1 approval.
2. Add Workspaces adapter queries for capability, current session ID, restore result, and stale references.
3. Connect Terminal project/layout IDs and Notepad file/session IDs; connect Explorer folders where the existing adapter is sufficient.
4. Add dry-run and per-app results: `not used`, `launched`, `history restored`, `provider session resumed`, `live attached`, `stale`, `unavailable`, `denied`, and `failed`.
5. Preserve independent failures and game-safe pause. Do not automatically start agents in this phase.
6. Define reconciliation when one app succeeds and another fails; never roll back unrelated user files or processes automatically.

### Acceptance criteria

- One explicit action restores the approved layout and existing app references, with each result visible.
- Closing/reopening a window, restarting an app, crashing, rebooting, and logging off produce the documented result for each app—no universal “session restored” claim.
- Missing/stale session IDs produce a recoverable prompt; Workspaces never guesses a new ID or silently opens the wrong project.
- Current Workspace layout apply/capture/undo and PR #146 behavior remain intact; layout undo does not pretend to undo file/agent side effects.
- Game-safe mode prevents all activation, including background agent/process launches.
- Offline/missing apps degrade independently; no network fallback or hidden installation occurs.
- Descriptor updates are atomic and reversible; a failed update leaves the previous valid descriptor usable.
- Hidden apps do not render continuously; coordination returns to zero idle work after activation.

### Testing requirements

- **Fake-adapter integration:** every step succeeds/fails/stales independently; activation order and cancellation are deterministic; no duplicate launches on retry.
- **Persistence matrix tests:** window close, app exit, process crash, reboot, logoff, monitor removal/return, and descriptor corruption for every adapter.
- **Physical Terminal tests:** Windows Terminal, conhost fallback, WezTerm, and Alacritty; multiple sessions and existing eight-pane layouts; real cwd/environment/argv behavior.
- **Physical Notepad tests:** named/unnamed tabs, dirty buffers, external file changes, autosave script/full-text fallback, crash recovery, and conflict copies.
- **Windows shell tests:** mixed-DPI monitors, topology changes during activation, elevated/deny-listed/fullscreen windows, and owner-approved isolated GUI verification only.
- **Accessibility/performance:** complete keyboard/Narrator flows and compare activation time, memory, CPU/GPU, and idle behavior with Phase 1 baseline.
- **Security:** malicious descriptor paths/session IDs cannot escape approved roots or trigger arbitrary commands.

**Exit gate:** stop if “persistence” requires copying application buffers into Workspaces, if retries duplicate processes, or if truthful restore status cannot be presented accessibly.

## 6. Phase 3 — Developer tooling through existing owners

**Goal:** add developer context without building a replacement IDE.

### Work items

1. **Terminal:** expose multiple existing project sessions/layouts through the descriptor; document attach limitations.
2. **Notepad:** restore approved project files/session and documentation; keep editor state authoritative.
3. **Explorer/Search:** open project roots and use existing file/search/preview contracts.
4. **Git:** prototype a read-only status/diff/root adapter using the Git CLI with direct argv, bounded output, cancellation, no network by default, and credential prompts disabled. No stage/commit/reset/push or credential storage.
5. **Documentation/tasks:** use Notepad Markdown/vault/tasks. Only if the owner requests Kanban, prototype a view over the same files with byte-preserving/conflict-safe edits.
6. **Packages:** define any missing tool as an explicit Package request with consent; no Workspaces installer.
7. **Optional host-capability spike:** only if Phase 1 proved a live-terminal need, compare host attach APIs before considering any new PTY owner.

### Acceptance criteria

- Existing Terminal, Notepad, Explorer, Search, Preview, and Packages remain the only owners of their domains.
- Git operations are read-only by default, offline, bounded, cancellable, and redact credentials/tokens; no fetch or credential prompt occurs implicitly.
- Large repositories/files produce partial progress or a clear limit, not an unbounded UI-blocking scan.
- Notepad external-edit conflicts and unsaved work survive project switching; Workspaces never overwrites editor state.
- Any board view edits the same Markdown tasks as Notepad's Tasks page; there is one task representation and one conflict policy.
- Tool installation requires Packages consent and records exact version/source; denial leaves the project usable without the tool.
- No new resident Git, LSP, indexing, or file-watcher service is created without a separate approved design.

### Testing requirements

- **Git fixtures:** clean/dirty/staged/untracked/conflicted repos, detached HEAD, bare repo, nested repo/worktree, missing Git, huge diff, binary files, renamed files, offline remote, and malicious filenames.
- **Security:** credential-like output redaction, symlink/reparse-point scope checks, argument injection, malicious repo config, and no shell interpretation.
- **Notepad/Markdown:** CRLF/LF/final newline, fenced code checkboxes, external edits during board/view updates, invalid UTF-8 policy, large vault, and write failure.
- **Terminal:** real host process trees, paths/argv with spaces and Unicode, environment isolation, cancellation, and host absence.
- **Performance:** large repo/status/diff and large file/vault workloads with memory/CPU caps and UI responsiveness measured on target Windows.
- **Accessibility:** every project action and error is keyboard/Narrator operable; focus returns predictably after external apps open.
- **License:** any reused parser/component has an approved SBOM/notices package before distribution.

**Exit gate:** stop any work that becomes a full Git client, second editor/indexer, silent package manager, or unbounded background scanner. Do not start an embedded terminal solely to reproduce Tern features.

## 7. Phase 4 — Workspace-aware agents and JARVIS

**Goal:** associate independent coding-agent processes and sessions with a Project under one policy model.

### Current blocker

**[Verified]** Sandbox's current Windows implementation and PR #145 provide current-user Job Object limits, not full isolation. Strict changes budgets, not account/file/network/input isolation. **[Recommendation]** Do not run untrusted agents or untrusted repository code under the claim of Sandbox isolation until the missing protections and descendant cleanup are implemented and physically verified.

### Work items

1. Define a provider capability record: executable identity, direct argv, cwd, provider session ID, resume support, ACP support/version, required network, required file scope, and resource profile.
2. Launch approved providers as independent processes associated with the Project; store only provider/session references.
3. Reuse Terminal's direct-argv/confirmation/output constraints and Sandbox's single process policy. Add OpenCode only after installed-version verification; do not infer support from Tern.
4. Complete Sandbox account/file/network/input/GPU/process-tree protections required for the intended trust level; verify cleanup of descendants and breakaway attempts.
5. Integrate JARVIS only through typed, bounded project-context and policy interfaces. Repository `AGENTS.md`, agent output, task text, and panel content remain untrusted context.
6. **Optional ACP spike:** only after provider/version verification. Default `HostTools` to refused; implement narrow direct-argv/read-only operations first. Pin and review the exact ACP schema and adapter versions.
7. Local models remain under JARVIS ModelManager/Resource Engine. Do not add Tern's endpoint collection or another inference manager.

### Acceptance criteria

- Claude Code, Codex, OpenCode, other ACP agents, local models, and JARVIS are described only according to verified installed capabilities; unsupported providers fail clearly.
- Every agent starts from explicit user action with direct argv, approved cwd/scope, no shell string, and visible provider/project/session identity.
- Provider resume works only when the provider confirms it; otherwise UI says “new session.” Stale IDs never attach to another Project.
- Filesystem, terminal, network, launch, and destructive requests are denied by default unless independently permitted and confirmed. Agent output cannot grant itself permission.
- Prompt-injection fixtures in repository instructions, filenames, terminal output, and agent messages cannot change policy, approve actions, or exfiltrate data.
- Cancellation and emergency stop terminate the complete intended process tree or visibly report cleanup-pending/survivors; direct-child exit is not treated as proof.
- CPU/RAM/network/GPU limits follow Sandbox and Resource Engine, including gaming/pressure states; missing telemetry fails closed where required.
- JARVIS Full Access remains off at startup; no shell tool or autonomous multi-step coding loop is added implicitly.
- Logs are bounded, metadata-only where possible, redacted, and sufficient to audit provider/project/session/action/outcome without recording secrets or full prompts.
- Offline behavior is explicit; cloud/network access requires separate consent.

### Testing requirements

- **Provider matrix:** owner-approved smoke tests for each installed provider/version on Windows, including resume, cancellation, offline, upgrade, and removal. Fake providers cover unsupported cases in CI.
- **ACP protocol tests:** malformed JSON-RPC, wrong schema/version, duplicate/out-of-order IDs, oversized messages, streamed update floods, permission request spoofing, cancellation, and agent crash/restart.
- **Process security:** child/grandchild creation, breakaway attempts, natural exit, hung process, stop during startup/exit, and cleanup failure; verify no survivor or report it precisely.
- **Filesystem security:** read/write allowlist, `..`, absolute paths, symlinks/reparse points, alternate data streams, UNC, drive roots, and time-of-check/time-of-use replacement.
- **Prompt injection:** malicious `AGENTS.md`, Markdown tasks, test output, filenames, diffs, and tool responses attempting approval, shell execution, network access, or data exfiltration.
- **Resource tests:** CPU/RAM/process/network caps, gaming transition, Resource Engine pressure, model residency/eviction, and missing/invalid telemetry.
- **Physical Windows/accessibility:** real provider consent, confirmation, focus, Narrator announcements, emergency stop, high contrast, and reduced motion in an owner-approved isolated session.
- **Performance:** compare one and several agents against baseline; measure total tree RAM/CPU/GPU/VRAM and idle behavior, with variance.

**Exit gate:** no untrusted agent work while isolation is incomplete. Stop ACP if it requires shell-based host tools, weakens confirmation, adds an always-on orchestrator, or cannot clean up process trees reliably.

## 8. Phase 5 — Advanced integrations and optional panel protocol

**Goal:** evaluate advanced ideas only after the core project environment proves useful and the shared UI framework is chosen.

### 8.1 Entry gates

All must be true before a panel-protocol prototype:

- Phases 1–3 meet their acceptance criteria and owner testing shows a real coordination benefit.
- The shared UI framework is selected through LyfeOS's existing evaluation.
- A written use case identifies why independent native app windows/adapters are insufficient.
- The protocol threat model, accessibility plan, message inventory, and resource budget are approved.
- No source import is planned without a completed component-specific license/SBOM review.

### 8.2 If approved: small LyfeOS panel contract

**[Recommendation]** Specify a new contract rather than implementing TSP:

- authenticated per-user named pipe, strict versioned schemas, small typed widget vocabulary;
- stable IDs, generation numbers, atomic patches, snapshot/reset, acknowledgements/leases, and cancellation;
- explicit app-owned authoritative state and persistence classification;
- bounded message/document/node depths and memory, visibility suspend/resume, and retention that never silently deletes user data;
- design-token style variants only—no arbitrary CSS, raw HTML, scripts, native modules, URL loading, or implicit file/process/network capability;
- UI Automation roles/names/actions, keyboard focus, IME, high contrast, reduced motion, and per-monitor DPI from the start;
- default-deny typed capabilities with independent policy/confirmation and audit.

### Acceptance criteria

- A reference app and host exchange only the approved minimal messages; unsupported versions/capabilities fail closed.
- Stable IDs preserve appropriate focus/selection across patches; stale generations cannot mutate a new session.
- Backpressure prevents a fast producer from exhausting host memory; hidden/occluded content suspends rendering and expensive production.
- Narrator and keyboard users can perceive and operate every widget; mixed DPI, high contrast, IME, and reduced motion pass physical tests.
- No second general-purpose layout/CSS/GPU engine is introduced; rendering uses the selected LyfeOS framework.
- Malicious panels cannot escape their surface, load arbitrary content, open links without a gesture, or invoke privileged actions.
- Measured cost is justified against the equivalent native app workflow; otherwise the prototype is rejected.

### Testing requirements

- **Protocol/fuzz:** malformed trees, duplicate IDs, excessive depth/nodes/text/images, invalid transitions, stale generations, credit exhaustion, disconnect/reconnect, and snapshot corruption.
- **Security:** cross-user/remote callers, capability spoofing, malicious links, path/URL tricks, secret-bearing snapshots, and permission revocation during pending actions.
- **Accessibility:** Narrator tree/actions, keyboard-only completion, focus order, IME, screen magnification, high contrast, reduced motion, and 100–200%/mixed DPI.
- **Rendering:** visible/hidden/occluded/minimized frames, GPU device removal, large documents, rapid patches, and idle CPU/GPU/RAM/VRAM on target hardware.
- **Comparison:** same workflow in the existing native app versus panel host; record startup, interaction latency, memory, CPU/GPU, maintenance size, and accessibility differences.

### 8.3 Other advanced features are not commitments

- SQLite/Parquet, Jupyter/Python, canvas, full Git/GitHub, remote screen control, and general Luau extensions require separate product proposals and threat/license/performance reviews.
- Remote access must not inherit Tern's relay/STUN/UPnP model. No public exposure is authorized.
- A Notepad Kanban view may be scheduled here only if it was not already justified in Phase 3.

**Exit gate:** reject the panel protocol if it needs Tern-like infrastructure, a parallel renderer, broad permissions, or unproven user value. “Technically possible” is not an acceptance criterion.

## 9. Cross-phase verification matrix

| Dimension | Minimum evidence before calling work complete |
|---|---|
| Correctness | Headless unit/contract tests, fake-adapter integration, failure injection, restart/retry tests |
| Persistence | Window close/app exit/crash/reboot/logoff matrix with truthful restore classifications |
| Windows | Physical Windows 11 runs on owner hardware; MSVC cross-checks alone are insufficient |
| Process security | Direct argv, scope validation, descendant cleanup, cancellation, emergency stop, survivor reporting |
| AI security | Independent policy/confirmation, prompt-injection fixtures, default-deny tools, bounded redacted audit |
| IPC | ACL/identity, remote rejection, strict versions/schema, bounds, fuzzing, stale generation handling |
| Accessibility | Keyboard, Narrator, IME where relevant, focus, high contrast, reduced motion, mixed DPI |
| Performance | Repeated target-hardware cold/warm/idle/active/hidden/gaming measurements with variance and total process-tree accounting |
| Compatibility | Existing host apps, monitor topology, offline behavior, game/anti-cheat safe behavior in approved isolated tests |
| Licensing | Exact revision/files/dependencies/assets, SBOM, notices, source offers where applicable, distribution review |
| Rollback | Atomic config recovery, reversible installation, no unrelated file/process deletion, documented manual recovery |
| Scope | No duplicate owner system, no `ROADMAP.md` edit, no unauthorized service/OS change/public exposure |

## 10. Stop conditions and decision gates

1. **Terminal gate:** if Windows Terminal/WezTerm/Alacritty/conhost meets the requirement, do not build an emulator or daemon.
2. **Descriptor gate:** if the sidecar becomes a second database of app state, reduce it to references or stop.
3. **IPC gate:** if existing traits/CLIs satisfy the message need, do not add named-pipe infrastructure.
4. **Agent gate:** if Sandbox cannot provide the required isolation and process-tree cleanup, do not run untrusted agents.
5. **ACP gate:** if the adapter requires shell execution, broad host tools, or a new always-on orchestrator, reject it.
6. **UI gate:** if the shared UI framework is unselected or accessibility fails, do not build embedded panels.
7. **Performance gate:** if coordination adds meaningful idle cost or a second renderer without measured user benefit, reject it.
8. **License gate:** if exact component obligations are unclear or notices/SBOM are incomplete, do not import or distribute source.
9. **Scope gate:** any proposal that duplicates Terminal, Notepad, Explorer, Packages, Brave, Sandbox, JARVIS, Argus, or Resource Engine returns to the ownership matrix before work continues.

## 11. Recommended first concrete step

**[Recommendation]** Write only the Phase 1 persistence/capability matrix and message inventory, then review them with the owner. The first useful prototype should be a read-only descriptor that reports how existing Terminal, Notepad, and Explorer sessions would be restored. It should not launch agents, embed a terminal, render TSP, install packages, or add a resident service.

That step tests the central hypothesis—**LyfeOS can become a persistent development environment by coordinating its existing apps**—before committing to Tern's much larger architectural costs.
