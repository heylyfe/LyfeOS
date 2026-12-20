# Roadmap
LyfeOS is a modular Windows desktop ecosystem, not only Explorer, Search, Monitor, Storage and JARVIS. Every app must be independently useful before deeper shell integration, and together they must feel like one cohesive experience. Phases are planning priorities, not proof that a feature is implemented. This file is the authority for phase assignments.

Upstreams are unverified candidates; audit before adoption. Each app requires a spec, differentiators, non-goals, dependencies, milestones, tests and measured performance budgets.
| Phase | App | Scope and candidate |
|---|---|---|
| P0 | Shared UI | Native stack prototypes, tokens, components, accessibility, light/dark |
| P1 | Explorer | Arke; tabs, dual panes, safe file operations, previews |
| P1 | Monitor | Argus; process trees, history, accurate low-overhead metrics |
| P1 | Settings | Unified preferences, reversible supported settings |
| P2 | Search | Flow Launcher/Everything; files/apps/actions |
| P2 | Preview | QuickLook; safe format previews |
| P2 | Packages | UniGetUI/WinGet; trusted install/update |
| P2 | Storage | WinDirStat; disk accounting, consent before cleanup |
| P2 | Audio | EarTrumpet; per-app mixer, device hotplug |
| P2 | Archive | 7-Zip; safe extraction, integrity |
| P2 | Clipboard | Local history, sensitive exclusions |
| P2 | Workspaces | FancyZones; multi-monitor layouts |
| P3 | AI | Unsloth/Strata preferred, llama.cpp fallback, AMD benchmarks |
| P3 | Sandbox | T3 Code separate input/session, iGPU preference verified, resource caps |
| P3 | Network | Supported diagnostics APIs |
| P3 | Terminal | Windows Terminal; profiles/project sessions |
| P3 | Automation | Explicit triggers, dry run, audit, stop |
| P4 | Recovery | Repair and verified rollback |
| P4 | Updates | Signed staged releases and rollback |
| P4 | Resource engine | Adaptive contention management, no gaming overlays |
| P5 | Setup | Modular install/uninstall and optional shell integration |

Later backlog: screenshot, text editor, calculator, image viewer, media player, clock, notifications, peripherals, battery. Only build genuine improvements.

## Phase gates
| Phase | Name | Gate |
|---|---|---|
| P0 | Foundation | Approved shared UI and architecture |
| P1 | Core standalone applications | Standalone apps tested |
| P2 | Productivity suite | Core productivity applications |
| P3 | Advanced tools | AI, Sandbox, Network, Terminal and Automation |
| P4 | Reliability and efficiency | Recovery, Updates and Resource Engine |
| P5 | Integration | Modular setup and optional shell integration |

OS image last, legitimate user-provided Windows installation media only. Exception by owner decision: JARVIS (part of P3 AI) is active now; see "Current V1 acceptance" below.

## Engineering constraints
- Windows compatibility: preserve Windows Defender, Windows Update, Secure Boot, TPM, drivers, Microsoft Store, Xbox/Game Pass and anti-cheat compatibility. No kernel hacks, injection, anti-cheat bypasses, aggressive debloating, RAM cleaners or placebo optimisation utilities.
- Upstream projects are candidates, not automatic dependencies. For each one record exact URL, commit/version, licence, redistribution obligations, notices, dependencies, security, maintenance, performance and the reason to fork, integrate or build independently. Maintain an SBOM and attribution (docs/THIRD_PARTY.md). Reject unclear provenance.
- Installation and permissions: supported APIs and least privilege. Explicit consent for privileged operations, destructive operations, installed application changes, OS changes, large downloads and paid services. Changes must be reversible wherever possible.
- Never put binaries, secrets, models or Windows media in Git.
- Benchmarks: stock vs changes on Ryzen 5 9600X, RX 9060 XT 16GB, 16GB DDR5; repeat identical workloads, FPS/1% lows/frame times/CPU/GPU/RAM/disk/power/stability, report variance. No guarantee of zero regressions or anti-cheat compatibility without physical testing.

## Shared UI (P0)
Compare native and lightweight stacks (C#/WinUI, WPF, Rust-based UI, other justified native Windows approaches) on rendering performance, memory, startup time, native Windows integration, accessibility, DPI scaling, developer experience, packaging and long-term maintenance. Choose by measured evidence, not because the rest of the project uses Rust.
Shared design system: design tokens, colours, typography, icons, buttons, menus, dialogs, navigation, cards, input controls, accessibility primitives and themes. Support light and dark mode, keyboard navigation, screen readers, high contrast, reduced motion and different DPI scales.
Visual direction: Japanese-inspired, artistic and whimsical without being childish or cluttered, roughly 80% functional, 15% artistic, 5% whimsical. Cats rare and optional. Base colours: Cobalt #1845F5, Sky #A6C9F5, Paper #F5F5F2, Lilac #C4B5ED, Ink #17171B; expanded palette below. Solid surfaces and original icons; no glass, blur, Frutiger Aero, live shaders or perpetual animation.

## ASCII and startup workstream
P0: prototype shared ASCII artwork library (original character compositions, dithering, experimental typography, theme-aware artwork, cached static compositions, optional short animations) and standalone terminal-inspired startup visual concepts: Bloom (pink blooming rose on black), Dream (cobalt celestial artwork), Cat (detailed feline artwork). Show genuine system status only, precompute frames, cap decorative animation at 24 FPS, support immediate skipping, respect reduced motion, stop rendering when dismissed, never delay sign-in. Measure CPU/GPU/RAM and accessibility. P5: evaluate supported Windows startup/sign-in integration; preserve native authentication, no credential collection, no artificial delays, no security weakening. Integration contingent on compatibility and rollback tests; fallback to optional post-login presentation.

## Explorer — mandatory date grouping
Preserve familiar Windows Explorer relative-date groups: Today, Yesterday, Earlier this week, Last week, Earlier this month, Last month, Older. Downloads defaults to date grouping. Support collapsible groups, optional file counts and aggregate sizes, persistent per-folder preferences, grouping by modified/created date, type, size or name, independent sorting and no grouping. Respect locale, local calendar boundaries and time zone; test midnight/week/month rollover, daylight saving, empty groups and large folders. Grouping must not trigger recursive disk scans or block browsing. Treat as P1 acceptance requirement regardless of upstream choice.

## Workstreams
Scope below comes from the roadmap; anything marked "needs a spec" must be specified before implementation.

### Settings (P1)
First-class app for unified preferences and reversible supported settings, not a set of config files or a page inside another app. Centralised LyfeOS preferences, consistent app settings, theme and appearance, light/dark, supported system configuration, validation before applying, persistence, clear explanation of what each setting changes, safe handling of unsupported settings, and showing the actual result of a change.
Control Centre (quick controls and system states, from FlowOS research) is distinct from Settings (detailed persistent configuration). Whether they are one app or two, and who owns which UI, needs a spec.
Safety: reversible wherever possible; never silently modify Windows security settings; do not weaken Defender, Secure Boot, TPM, Windows Update or anti-cheat compatibility; no aggressive debloating or unsupported registry tweaks; ask before privileged or destructive changes.

### Packages (P2)
UniGetUI/WinGet-inspired package management. Candidate sources: WinGet, Microsoft Store, Scoop, WSL-related package management (candidates for supported integration, not approval to bundle every manager). Discover installed apps, search, install, uninstall, update, batch updates, dependencies, version pinning, verified publishers, metadata, installation errors, development tools and environments.
Trust: show publisher, source, version, dependencies, installation changes and update behaviour; never silently run arbitrary installers. Rollback where the underlying source supports it, never promised where it does not. Development environment setup needs a separate spec.

### Preview (P2)
QuickLook-inspired safe format previews. Common file types; never execute content; isolate or safely parse untrusted files; lightweight; never block Explorer; sensible unsupported-format behaviour; integrates naturally with Explorer.

### Audio (P2)
EarTrumpet-inspired per-app mixer and device hotplug. View app audio streams, per-app volume, switch output devices, handle connect/disconnect and unavailable devices safely, reflect actual Windows audio state. Does not duplicate Monitor (Argus) responsibilities.

### Archive (P2)
7-Zip-inspired safe extraction and integrity checking. Path traversal protection, destination validation, integrity checks, corrupt archive handling, large archive performance, clear extraction errors, safe overwrite behaviour. Never auto-execute extracted files.

### Clipboard (P2)
Local history with sensitive-data exclusions: passwords, authentication tokens and other sensitive content, per-app exclusions, history retention, manual clearing, local storage only, user control. Must not become a background data-collection service.

### Workspaces (P2)
FancyZones-inspired multi-monitor layouts: repeatable window arrangements, workspace-specific layouts, fast switching, app positioning, display topology changes, recovery when monitors disconnect. Separate desktop/work environments and fully isolated graphical sessions are different ideas that need their own design decision; do not conflate them with layouts.

### AI (P3)
Local inference: Unsloth and Strata preferred, llama.cpp fallback; AMD benchmarks required (Radeon, no CUDA). Measured memory, model loading/unloading, resource limits, gaming-conscious operation, no mandatory cloud, no Python runtime. Primary model LFM 3 1.7B. Do not modify the owner's installed Unsloth Desktop or its llama.cpp without explicit approval. JARVIS is part of AI but AI is not synonymous with JARVIS; JARVIS status is under "Current V1 acceptance".

### Sandbox (P3)
Safely run T3 Code and other AI-assisted development workflows away from the primary desktop: independent session or real isolation boundary, separate input, explicit permissions, resource limits (CPU and RAM budgets), audit logs, emergency stop, verified iGPU preference/GPU assignment. A virtual display alone is not isolation; the architecture must state what is actually isolated versus only visually separated. Not a simple UI feature.

### Network (P3)
Diagnostics through supported Windows APIs only: adapter state, connection status, network configuration, diagnostics, supported performance information. No invasive or unsupported network-control features.

### Terminal (P3)
Windows Terminal-inspired profiles and project sessions: consistent configuration, LyfeOS workflow integration, useful launch behaviour, development environment support. Coexists with PowerShell, Command Prompt and other supported environments; no custom shell unless needed. Windows Terminal is a reference, not a required fork. Rendering and shell support need a separate technical spec.

### Automation (P3)
Controlled desktop automation, not an unrestricted engine: user-defined explicit triggers, explicit activation, dry-run preview with a clear description of planned actions, audit trail, cancellation and emergency stop, permission boundaries, safe failure handling. May later integrate with JARVIS but must stay independently understandable and safe.

### Recovery (P4)
Repair and verified rollback: repair operations, recovery after failed app updates, reversal of supported configuration changes, integrity checks, failure reporting. Verify the resulting state rather than assuming a rollback worked. No destructive recovery without explicit confirmation.

### Updates (P4)
Signed, staged releases with rollback: verify signatures, stage before applying, never corrupt a working install, preserve user data, recover from failed updates, report version and status accurately. Never bypass Windows Update or security protections.

### Resource Engine (P4)
Adaptive contention management with no gaming overlays; not a RAM cleaner or FPS booster. Coordinates resource-aware behaviour across LyfeOS apps: CPU contention, RAM pressure, GPU/VRAM pressure, background activity, model residency, monitoring frequency, storage scans, AI workloads. Coordinates with Monitor and AI without duplicating them. No placebo optimisations or unsupported performance claims.

### Setup (P5)
Modular install and uninstall so users install only the apps they want (Explorer, Monitor, Settings, Search, Packages, Storage and other standalone apps). Shell integration optional and reversible; never replace or destabilise the Windows shell as an early step. The OS image is late-stage.

## FlowOS research ideas
Research inputs, not approved requirements: five performance profiles, Control Centre, package discovery, batch updates, dependency visibility, package pinning, verified publishers, development environment setup, rollback, gaming detection, native apps, shortcuts, dock, setup wizard, diagnostics, screenshot, clipboard, offline operation, opt-in diagnostics. Adapt the strongest ideas into better versions in the LyfeOS design; never copy a project wholesale, keep Windows compatibility and make no unsupported FPS or compatibility claims.

## Current V1 acceptance and integration priorities (2026-12-19)
- Shared UI: approved expanded pastel palette (Sakura, Lavender, Sky, Mint, Peach, Butter, Periwinkle, Paper, Cobalt, Ink, Slate, Rose); accessible contrast, static surfaces, no continuous rendering. Explorer Home with real pinned folders, drives and opt-in recent files; modern tabs, breadcrumbs and native icons.
- Explorer includes Storage (P2 Storage row is a capability, not a separate required app). Require safe copy/move/undo identity validation, partial-operation journaling, cancellation and shutdown regression tests. Storage Changes compares consecutive successful complete scans of matching scope, configurable 500 MB default, additions/deletions/growth/shrinkage, stable identity moves/renames where available, hardlink-aware logical/allocated accounting, bounded history, no false deletions from partial/inaccessible scans, no automatic cleanup or resident monitor.
- Search V1: empty-query recent searches and frequently used apps, native icons, adaptive grouped results, local bounded clearable history, idle working-set target <10 MB. No calculator/conversions. Complete live Explorer integration through versioned read-only LYFE-STORAGE-FEED 1 exporter matching apps/search/STORAGE_ADAPTER.md on feature/search; permissions, cancellation, freshness, fallback and end-to-end tests. Freeze other Search features pending owner testing.
- Monitor: retain Argus branding/layout until functionality is mature; 1/2/3/5s sampling default 2s, tray telemetry, manual gaming/idle profiles and optional conservative automatic detection, read-only latest-sample API, optimized release and comparable benchmarks. Preserve AGPL obligations.
- JARVIS: active by owner decision (2026-12-20), overriding the earlier gate that deferred it until Explorer, Monitor and Search were finished. Work is in draft PRs: #13 Core (safe text-to-tool prototype), #14 Voice (modular offline voice subsystem), #15 CI (Windows Rust build and test) and #16 integration of Core and Voice end to end; all four are combined on the `vibe/main` branch. Draft PRs are prototypes, not proof of a finished feature; physical testing on the owner's PC is still required. See docs/JARVIS-HANDOFF-v3.md, `apps/jarvis` and `docs/jarvis/`. No changes to installed Unsloth or its llama.cpp; any experimental backend must be isolated and separately approved. GPL code stays out of the main binary and runs only in separate worker processes.
- All agent work and delegated testing must be headless or genuinely isolated; never steal focus, show windows on owner's desktop, inject mouse/keyboard input or change display settings. Defer physical verification or request permission. No arbitrary worker time limits. Complete independent scope, await builds/workers, test/package/push feature branches without merging; document real blockers. Existing incremental storage caps D:2GB/C:250MB per task except Argus D:15GB/C:5GB; verify free space and stop before exceeding. No elevation, installed app/OS changes or destructive actions without approval.

## Code on the vibe/main branch (2026-12-20)
`vibe/main` is main plus every draft PR and feature branch combined, so the whole ecosystem builds and tests together. It is a staging branch, not a release, and main is unchanged. Contents, merge order and CI results: [docs/VIBE-MAIN.md](docs/VIBE-MAIN.md). Phases stay priorities: code existing for a later phase is not approval to ship it ahead of P0/P1, and nothing here is verified on the owner's PC yet.

| App or crate | Path | Phase | State on vibe/main |
|---|---|---|---|
| Design tokens | `crates/design-tokens` | P0 | JSON + Rust tokens, WCAG-checked themes |
| UI framework evaluation | `docs/design/UI-FRAMEWORK-EVALUATION.md` | P0 | Evaluation only; no stack chosen yet |
| Explorer, Search, Storage | `apps/explorer`, `apps/search`, `apps/storage` | P1 | Working Windows prototypes with tests |
| Settings | `apps/settings`, `docs/settings/SPEC.md` | P1 | Typed, reversible settings core with safety policy, theme and Clipboard providers, per-user config file, reset to default; no registry or Windows security backend yet |
| Archive | `apps/archive` | P2 | Safe extraction and integrity library |
| Preview | `apps/preview` | P2 | Bounded, non-executing preview library |
| Audio | `apps/audio`, `docs/audio/DESIGN.md` | P2 | Mixer core: per-app volume/mute, output devices, favourite-output cycling, per-app presets, meeting mode, fake backend for tests. Supported APIs only by default (default-output changes hand off to Windows Settings); the undocumented `IPolicyConfig` switch is opt-in. Windows backend checked in CI only |
| Workspaces | `apps/workspaces`, `docs/workspaces/DESIGN.md` | P2 | Multi-monitor layout core (grid and custom zones), named TOML workspaces, apply on explicit action only with verified per-window results, undo, capture of the current layout, off-screen window rescue, projects, opt-in switch on monitor change; fake backend for tests; Windows backend checked in CI only, no hooks or injection |
| Clipboard | `apps/clipboard` | P2 | Local history with sensitive-data exclusions, popup, pins, shared theming |
| Packages | `docs/packages/`, `apps/packages` | P2 | Spec, research, WinGet source adapter, refresh cache, update checks with dry-run plans, read-only performance benchmark (`apps/packages-bench`) |
| Resource Engine | `docs/resource-engine/DESIGN.md`, `apps/resource-engine`, `apps/resource-engine-bench`, `apps/resource-engine-jarvis` | P4 | Design, deterministic policy core (replay tests) and a bench that records Windows signals and replays them (directives never executed), and an adapter that gates JARVIS model residency |
| Automation | `apps/automation`, `docs/automation/DESIGN.md` | P3 | Core plus isolated worker processes and safe built-in actions; shareable dry-run recipe libraries with optional Ed25519 signatures; six idea cores on fakes; optional network-quality trigger (PR #49, fake-tested); approved, finite plans only, no autonomous execution |
| Sandbox | `apps/sandbox`, `docs/sandbox/` | P3 | Architecture, threat model, prior art, owner test list, and a core crate (policy model, launcher trait, audit log, Job Object backend) |
| Terminal | `apps/terminal`, `docs/terminal/DESIGN.md` | P3 | C++17 core and offline config validator for profiles and project sessions that plans Windows Terminal/conhost launches without passing user arguments through a shell; startup and agent helper cores; WezTerm/Alacritty hosts and a command palette; alternatives research in `docs/terminal/ALTERNATIVES.md`; Linux tests, MSVC build in CI |
| Network | `apps/network`, `docs/network/DESIGN.md` | P3 | Read-only diagnostics core (adapters, connectivity, DNS probe, counters), latency/timeout graphs, per-app usage reconciliation; gaming ping monitor (good/unstable/bad on fakes, no live game result) with an optional Resource Engine adapter |
| Recovery | `apps/recovery`, `docs/recovery/` | P4 | Verified repair and rollback core for Settings changes and Updater releases; read-only scan and plan, confirmed execution |
| Setup | `apps/setup`, `docs/setup/` | P5 | Per-user modular install/uninstall core: signed catalogue, dependency closure, hash-confirmed dry-run plans, journalled install with full rollback and crash recovery, opt-in reversible HKCU shell integration, reuses the Updater for signatures and layout; fake host for tests; Windows backend compile-checked only |
| Updates | `apps/updater`, `docs/updates/DESIGN.md` | P4 | Signed (Ed25519) app-only updater core with verified rollback, Windows swap backend and signing runbooks; no keys or releases in Git |
| JARVIS Core, Voice, bridge | `apps/jarvis`, `services/voice*`, `apps/jarvis-voice-bridge` | P3 (active by owner decision) | Prototypes, including prompt-cache reuse and constrained intent decoding for faster turns (PR #46); GPL eSpeak stays in a separate worker process |

