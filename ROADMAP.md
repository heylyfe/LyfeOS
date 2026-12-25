# Roadmap
**The task list for agents is [docs/TASKS.md](docs/TASKS.md):** what is left, with a "done when" and a prompt for each task.

LyfeOS is a modular Windows desktop ecosystem, not only Explorer, Search, Monitor, Storage and JARVIS. Every app must be independently useful before deeper shell integration, and together they must feel like one cohesive experience. Phases are planning priorities, not proof that a feature is implemented. This file is the authority for phase assignments.

## Owner decisions
- Goals, in order (2026-12-20): 1) replace every built-in Windows app, better and lighter, with per-user apps on top of unmodified Windows; 2) later, the whole OS image.
- One app for each tool, not several squeezed into one window (2026-12-21).
- Installing and uninstalling must be smooth: one installer where the user picks apps, a removal that cleans up what LyfeOS made, and never deletes the user's own files (2026-12-20).
- Not planned (2026-12-22): Camera and Voice Recorder. The screen recorder is not needed for now.
- Remote desktop (2026-12-22): use Parsec, don't build one.
- Browser (2026-12-22): Brave as published, plus our Browser setup tool. No fork and no browser of our own.
- Mail (2026-12-22): our own light hub for Gmail, Yahoo, iCloud and Outlook/Hotmail, with an All inboxes view.
- Weather (2026-12-22): our own light app, one city typed in by hand.
- Assistants (2026-12-21): JARVIS is the general assistant, Echo is the screen assistant. JARVIS can hand screen tasks to Echo.

Upstreams are unverified candidates; audit before adoption. Each app requires a spec, differentiators, non-goals, dependencies, milestones, tests and measured performance budgets.
| Phase | App | Scope and candidate |
|---|---|---|
| P0 | Shared UI | Native stack prototypes, tokens, components, accessibility, light/dark |
| P1 | Explorer | Our own Win32 code, with a storage engine adapted from RustyFiles' design (MIT); tabs, dual panes, safe file operations, previews |
| P1 | Monitor | Argus; process trees, history, accurate low-overhead metrics |
| P1 | Settings | Unified preferences, reversible supported settings |
| P2 | Search | Our own code, optionally querying an already-running Everything; files/apps/actions |
| P2 | Launcher | Optional search-first hotkey overlay; apps, files, today items, quick actions, Workspaces and JARVIS entry points |
| P2 | Preview | QuickLook; safe format previews |
| P2 | Packages | UniGetUI/WinGet; trusted install/update |
| P2 | Storage | WinDirStat; disk accounting, consent before cleanup |
| P2 | Audio | EarTrumpet; per-app mixer, device hotplug |
| P2 | Archive | 7-Zip; safe extraction, integrity |
| P2 | Clipboard | Local history, sensitive exclusions |
| P2 | Screenshot | Fast local capture, instant clipboard, optional annotation |
| P2 | Media | Local playlist/images/slideshow and Media Foundation playback; video resume, no bundled codecs |
| P2 | Workspaces | FancyZones; multi-monitor layouts |
| P2 | Control Centre | One small window for volume, microphone, Wi-Fi, Bluetooth, Game mode, screenshot, performance mode and theme |
| P2 | Helper | One optional tray icon that holds the hotkeys of the other apps |
| P2 | Notepad | Text editor with a built-in notes vault |
| P2 | Calculator, Clock, Notes, Calendar | Four separate apps |
| P2 | Sketch | Painting app, replaces Paint |
| P2 | Mail | Every inbox in one window |
| P2 | Weather | Light forecast app; needs a spec |
| P2 | Backgrounds (in Settings) | Desktop and lock screen pictures, and the flower at the first sign-in |
| P2 | Browser setup | Installs Brave and switches its extras off, with undo |
| P3 | AI | Unsloth/Strata preferred, llama.cpp fallback, AMD benchmarks |
| P3 | JARVIS, Dictation | General voice assistant; offline hold-to-talk typing |
| P3 | Echo | Screen assistant, in Rust, off by default |
| P3 | Vault MCP | Lets AI apps read the notes vault |
| Agent panel for Tern | `apps/tern-agents` | P3 (active by owner decision) | Sidebar panel in Tern: what each agent is doing, its web pages and changed files, Message, Stop, Watch, Resume, pixel pets and a pet maker; never run on Windows |
| P3 | Sandbox | T3 Code separate input/session, iGPU preference verified, resource caps |
| P3 | Network | Supported diagnostics APIs |
| P3 | Terminal | Windows Terminal; profiles/project sessions |
| P3 | Automation | Explicit triggers, dry run, audit, stop |
| P4 | Recovery | Repair and verified rollback |
| P4 | Updates | Signed staged releases and rollback |
| P4 | Resource engine | Adaptive contention management, no gaming overlays |
| P5 | Session | One background process per user that connects the apps: system events, settings news, restart after a crash (active by owner decision, 2026-12-23) |
| P5 | Setup | Modular install/uninstall and optional shell integration |

Later backlog: peripherals, battery. Notifications exist as a shared library. Only build genuine improvements.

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
P0: prototype shared ASCII artwork library (original character compositions, dithering, experimental typography, theme-aware artwork, cached static compositions, optional short animations) and standalone terminal-inspired startup visual concepts: Bloom (pink blooming rose on black), Dream (cobalt celestial artwork), Cat (detailed feline artwork). Make new art with [Grainrad](https://grainrad.com/) (owner preference, 2026-12-22), from original or licensed images only. Commit the static result; it is a tool, not a dependency. No terms of use were found on its page, so check them before shipping its output. Show genuine system status only, precompute frames, cap decorative animation at 24 FPS, support immediate skipping, respect reduced motion, stop rendering when dismissed, never delay sign-in. Measure CPU/GPU/RAM and accessibility. P5: evaluate supported Windows startup/sign-in integration; preserve native authentication, no credential collection, no artificial delays, no security weakening. Integration contingent on compatibility and rollback tests; fallback to optional post-login presentation.

## Explorer — mandatory date grouping
Preserve familiar Windows Explorer relative-date groups: Today, Yesterday, Earlier this week, Last week, Earlier this month, Last month, Older. Downloads defaults to date grouping. Support collapsible groups, optional file counts and aggregate sizes, persistent per-folder preferences, grouping by modified/created date, type, size or name, independent sorting and no grouping. Respect locale, local calendar boundaries and time zone; test midnight/week/month rollover, daylight saving, empty groups and large folders. Grouping must not trigger recursive disk scans or block browsing. Treat as P1 acceptance requirement regardless of upstream choice.

## Workstreams
Scope below comes from the roadmap; anything marked "needs a spec" must be specified before implementation.

### Settings (P1)
First-class app for unified preferences and reversible supported settings, not a set of config files or a page inside another app. Centralised LyfeOS preferences, consistent app settings, theme and appearance, light/dark, supported system configuration, validation before applying, persistence, clear explanation of what each setting changes, safe handling of unsupported settings, and showing the actual result of a change.
Control Centre (quick controls and system states, from FlowOS research) is distinct from Settings (detailed persistent configuration). They are two apps: `apps/control-centre` and `apps/settings`.
Safety: reversible wherever possible; never silently modify Windows security settings; do not weaken Defender, Secure Boot, TPM, Windows Update or anti-cheat compatibility; no aggressive debloating or unsupported registry tweaks; ask before privileged or destructive changes.

### Launcher (P2)
Optional, reversible search-first overlay with a configurable hotkey, fuzzy results, local recent items, today events/alarms, and an app grid. It opens Windows apps, Setup-installed LyfeOS apps, files, and Workspaces/JARVIS entry points without replacing the shell or taskbar. The headless core uses Search and today sources only through traits and Setup's stable `launch.exe` convention; a thin Win32 overlay owns focus and activation. Solid surfaces, original icons, no admin, cloud, telemetry or autostart. Specification, verification limits and rollback: [docs/launcher/DESIGN.md](docs/launcher/DESIGN.md) and [docs/launcher/OWNER-TEST.md](docs/launcher/OWNER-TEST.md).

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

### Screenshot (P2)
Local-only region, monitor, active-window and desktop capture with DIB-first clipboard paste, delayed PNG, optional auto-save and minimal annotation. Bounded in-memory history re-copies prior captures; offline OCR copies text through the installed Windows recognizer. Opt-in annotation includes arrow, box, blur-out, and pen; a separate hotkey saves collision-safe Notepad vault attachments and copies their Markdown links. Use documented per-user Windows APIs only; no recorder, cloud, telemetry, injection, hooks, protection bypass or admin requirement. The specification, performance evidence limits and owner acceptance steps live in [docs/screenshot/DESIGN.md](docs/screenshot/DESIGN.md) and [docs/screenshot/OWNER-TEST.md](docs/screenshot/OWNER-TEST.md).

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

## Desktop workflows — design review #8 (PR #9, 2026-12-17)

The supplied FlowOS demo is a visual reference. Use our original solid surfaces, icons and artwork. Keep Windows Start, taskbar, Snap and notifications available. Later phases may be prototyped too (owner decision 2026-12-22).

### P0 • Prototype the transitions first

Build one keyboard-operable sample with fixture data. Open a compact panel, toggle the theme, switch to app search, launch a mock item and return focus to the opener on Escape. Show pending, unavailable, failed and restored states. Reuse the same action labels and accessible names in Settings and Search. Each action needs an owner, current value, availability reason and supported fallback.

- Test keyboard-only operation, Narrator announcements, high contrast, reduced motion and moving between 100% and 200% DPI. Keep focus visible and prevent clipping.
- Compare cold open, input-to-paint p95, peak working set and idle CPU against an empty native window. Record hardware and sample count. Require zero recurring render callbacks during 60 seconds hidden. Set numeric budgets from the baseline before approval.

### Later phases • Acceptance scenarios for existing apps

| Owner | User experience | Verify before shipping |
|---|---|---|
| P1 Settings | One compact control panel for theme, volume, output and shortcuts to network, brightness and quiet hours. Offer System, Light and Dark plus paired original wallpapers with a keep-current option. | Reflect external changes. Fall back to Windows settings for unavailable controls. Disconnect an audio device while open and preserve the wallpaper across theme changes. |
| P2 Search | Open to pins, type to filter or show all apps in a grid or list. Mark running apps and offer focus or launch. Keep recent items optional and local. | Resolve duplicate names by source, handle removed shortcuts and return to the previous query after closing details. |
| P2 Packages | From an empty search result, explicitly search trusted catalogs. Show publisher, source, runtime, download size when known and permission prompts. Track install progress through to Open. | Test offline, cancellation, failed installs and retry. Separate native, web and configured WSL entries. Never silently substitute a web app or install a runtime. |
| P2 Workspaces | Offer side-by-side pairing from the app switcher, saved layouts and an optional compact pinned strip with running indicators. | Restore pairs after a monitor disconnect without losing windows off-screen. Respect minimum sizes and native Snap. |
| P4 Resource engine | One-click Gaming mode with a visible active indicator and Restore. Pause our own indexing, previews and decorative work. Keep system notifications under Windows control. | Restore previous activity on exit or crash recovery. Respect manual changes. Compare three or more matched runs per mode with the benchmark above. Publish regressions too. |
| P5 Setup | Offer a minimal selection or individual modules, show dependencies, disk cost and changes before applying, then progress, repair and per-module removal. Make the strip and shell entry points opt-in. | Cancel midway, simulate low disk space and uninstall. Preserve unrelated files, user settings and a working stock desktop. |

### Evidence limits

The clip demonstrates a gaming toggle around 3:05, catalog around 3:50, desktop controls around 4:20–5:00 and setup around 5:05. Its FPS comparisons, tiny memory requirement, cross-platform app claims and promised anti-cheat support are unverified. Test a lower-spec second machine when available. Do not lower Windows requirements, promise arbitrary Android or Mac binaries, or build a second notification service.

## Expanded competitive research — FlowOS 26.12
Sources: https://flowos.veloticstudios.com/ ; https://veloticstudios.com/blog/flowos/what-is-flowos/ ; https://flowos.veloticstudios.com/apps ; https://flowos.veloticstudios.com/terms . Vendor claims, not independently measured. Closed source: independently implement functionality, no copied assets or proprietary code.

### P0 design fixtures / P4 implementation: profile engine
Normal: balanced, normal background work. Gaming: opt-in game detection, supported performance policy, defer our own nonessential work, preserve refresh rate. Energy Saver: efficiency policy, reduced animations, optional supported 60 Hz mode, offer at 20% battery. Minimal: no decorative animation, pause optional indexing and integrations, preserve essential functionality. AI Compute: optional resource caps for agents, prioritize selected inference workload without starving desktop. All modes use solid surfaces. Show actual changes and tradeoffs before applying; manual override wins. Journal prior values and restore on exit, crash or reboot; avoid overwriting external changes. Never disable security, paging, required maintenance or force memory residency. Test overlapping games, sleep/resume, AC transitions, unsupported display modes, thermal throttling and crashes. Compare frame times, 1% lows, energy, memory, and responsiveness against stock Windows; no guaranteed gains.

### P1 controls / P2 packages and workspaces
Quick controls: Wi-Fi, Bluetooth, audio device and per-app volume, brightness where supported, theme, quiet mode, profile picker, screenshot and native virtual desktop shortcuts. Show unavailable states and native settings fallback. Packages: curated essentials, batch selection, search, installed inventory, updates, version pinning where supported, publisher/source/runtime/size, explicit install confirmation, logs and cancellation. Audit WinGet, Store and Scoop adapters; WSL optional and separately labelled. Never silently install runtimes or substitute packages. Export/import a reproducible package manifest without secrets. Optional dock/top bar or familiar taskbar layout; preserve native shell and shortcuts. Add local opt-in recent files, screenshot/clipboard integration and startup controls to existing app scopes.

### P4/P5 reliability and onboarding
Signed suite updates with staged rollout and tested rollback; do not interfere with Windows security updates. Driver diagnostics and official vendor links, no automatic unsigned drivers. First-run wizard with module selection, storage estimate, permissions, repair/uninstall and optional settings import. Offline core apps; opt-in redacted diagnostics. Evaluate Rust native UI alongside existing P0 candidates; measure cold/warm startup, private working set, idle CPU and hidden rendering. Vendor compatibility tests often only establish launch, not full workflows; test actual tasks. FlowOS is Linux-based, so its memory and FPS claims are not comparable to a Windows enhancement suite. No cross-platform compatibility promises, OS image work until gates approved.

## Current V1 acceptance and integration priorities (2026-12-19)
- Shared UI: approved expanded pastel palette (Sakura, Lavender, Sky, Mint, Peach, Butter, Periwinkle, Paper, Cobalt, Ink, Slate, Rose); accessible contrast, static surfaces, no continuous rendering. Explorer Home with real pinned folders, drives and opt-in recent files; modern tabs, breadcrumbs and native icons.
- Explorer includes Storage (P2 Storage row is a capability, not a separate required app). Require safe copy/move/undo identity validation, partial-operation journaling, cancellation and shutdown regression tests. Storage Changes compares consecutive successful complete scans of matching scope, configurable 500 MB default, additions/deletions/growth/shrinkage, stable identity moves/renames where available, hardlink-aware logical/allocated accounting, bounded history, no false deletions from partial/inaccessible scans, no automatic cleanup or resident monitor.
- Search V1: empty-query recent searches and frequently used apps, native icons, adaptive grouped results, local bounded clearable history, idle working-set target <10 MB. No calculator/conversions. Complete live Explorer integration through versioned read-only LYFE-STORAGE-FEED 1 exporter matching apps/search/STORAGE_ADAPTER.md on feature/search; permissions, cancellation, freshness, fallback and end-to-end tests. Freeze other Search features pending owner testing.
- Monitor: retain Argus branding/layout until functionality is mature; 1/2/3/5s sampling default 2s, tray telemetry, manual gaming/idle profiles and optional conservative automatic detection, read-only latest-sample API, optimized release and comparable benchmarks. Preserve AGPL obligations.
- JARVIS: active by owner decision (2026-12-20), overriding the earlier gate that deferred it until Explorer, Monitor and Search were finished. Work is in draft PRs: #13 Core (safe text-to-tool prototype), #14 Voice (modular offline voice subsystem), #15 CI (Windows Rust build and test) and #16 integration of Core and Voice end to end; all four are combined on the `vibe/main` branch. Draft PRs are prototypes, not proof of a finished feature; physical testing on the owner's PC is still required. See docs/JARVIS-HANDOFF-v3.md, `apps/jarvis` and `docs/jarvis/`. No changes to installed Unsloth or its llama.cpp; any experimental backend must be isolated and separately approved. GPL code stays out of the main binary and runs only in separate worker processes.
- All agent work and delegated testing must be headless or genuinely isolated; never steal focus, show windows on owner's desktop, inject mouse/keyboard input or change display settings. Defer physical verification or request permission. No arbitrary worker time limits. Complete independent scope, await builds/workers, test/package/push feature branches without merging; document real blockers. Existing incremental storage caps D:2GB/C:250MB per task except Argus D:15GB/C:5GB; verify free space and stop before exceeding. No elevation, installed app/OS changes or destructive actions without approval.

## Code on the vibe/main branch (2026-12-22)
`vibe/main` is main plus every open PR except #76 (superseded by #78), and most feature branches (from `feature/monitor-argus-launcher` only notes and launcher scripts; the Monitor app is on the owner's PC), so the whole ecosystem builds and tests together. It is a staging branch, not a release, and main is unchanged. Contents, merge order and CI results: [docs/VIBE-MAIN.md](docs/VIBE-MAIN.md). Phases stay priorities: code existing for a later phase is not approval to ship it ahead of P0/P1, and nothing here is verified on the owner's PC yet.

| App or crate | Path | Phase | State on vibe/main |
|---|---|---|---|
| Design tokens | `crates/design-tokens` | P0 | JSON + Rust tokens, WCAG-checked themes |
| UI framework evaluation | `docs/design/UI-FRAMEWORK-EVALUATION.md` | P0 | Evaluation only; no stack chosen yet |
| Explorer, Search, Storage | `apps/explorer`, `apps/search`, `apps/storage` | P1 (Explorer), P2 (Search, Storage) | Working Windows prototypes with tests |
| Launcher | `apps/launcher`, `docs/launcher` | P2 | Optional hotkey overlay with headless core, local recents, app grid, today events/alarms through `TodayProvider`, quick actions (calculator, Clock timer and Notes note, `shot`, ask JARVIS with Yes/No confirmation), and thin Win32 UI; Linux tests pass, MSVC compile-check only, nothing run on Windows |
| Settings | `apps/settings`, `docs/settings/SPEC.md` | P1 | Typed, reversible settings core with safety policy, theme and Clipboard providers, per-user config file, reset to default; 55 per-user Windows settings from one fixed list, all with undo; Windows tracking off and extras such as Copilot removed after a yes in Setup; no Windows security settings; window in `apps/settings/app`, tried in Wine only |
| Archive | `apps/archive` | P2 | Safe extraction, zip creation and integrity checks, with a window |
| Preview | `apps/preview` | P2 | Bounded, non-executing previews with an optional window; find and copy text in PDFs. Its sandbox no longer needs administrator rights, but has not run on Windows yet, see `docs/preview/WINDOWS_SANDBOX.md` |
| Audio | `apps/audio`, `docs/audio/DESIGN.md` | P2 | Mixer core: per-app volume/mute, output devices, favourite-output cycling, per-app presets, meeting mode, fake backend for tests. Supported APIs only by default (default-output changes hand off to Windows Settings); the undocumented `IPolicyConfig` switch is opt-in. Windows backend checked in CI only |
| Workspaces | `apps/workspaces`, `docs/workspaces/DESIGN.md` | P2 | Multi-monitor layout core (grid and custom zones), named TOML workspaces, apply on explicit action only with verified per-window results, undo, capture of the current layout, off-screen window rescue, projects, opt-in switch on monitor change; setup-card window in `apps/workspaces/app` that also starts closed apps, folders, files and web pages, shows a result for each with retry, keeps a "where I left off" line in the project's note, opens by name from Launcher and JARVIS, and follows Claude Code and Codex chats (Chats, Working, Settled, "needs you" cards) through the agents' own hooks, parks windows, keeps one in view, and takes a hotkey for each setup through Helper; Setup component included; fake backend tests and tried in Wine, never run on Windows, no Windows hooks or injection |
| Syntax highlighting | `crates/syntax-highlight`, `docs/design/syntax-colours.md` | P0 | Dependency-free highlighter (Rust, JSON, TOML, shell, PowerShell, Markdown) and token colour scopes shared by Terminal and code/log views |
| Notifications | `apps/notifications`, `docs/notifications/DESIGN.md` | Later backlog | Shared library for LyfeOS apps' notices: settings, de-duplication, rate limits, quiet hours, gaming/full-screen suppression, capped history and a Windows toast backend (uses Windows notifications, not a second notification service) |
| Daily apps | `apps/daily-core`, `apps/calculator`, `apps/clock`, `apps/notes`, `apps/calendar`, `docs/daily/DESIGN.md` | P2 | Four independent per-user apps over one headless core: Standard/Scientific calculator and offline unit conversions, persistent clock tools and world clocks, plain-Markdown sticky notes, and plain-file calendar agendas with recurrence, time zones, ICS import/export, and Notifications reminders; Launcher quick actions remain available. Linux tests and MSVC compile-checks only; nothing run on Windows |
| Clipboard | `apps/clipboard` | P2 | Local history with sensitive-data exclusions, popup, pins, shared theming; saving everything that is copied is opt-in |
| Packages | `docs/packages/`, `apps/packages` | P2 | Spec, research, WinGet source adapter, refresh cache, update checks with dry-run plans, read-only performance benchmark (`apps/packages-bench`); window that saves and restores a list of this PC's apps |
| Resource Engine | `docs/resource-engine/DESIGN.md`, `apps/resource-engine`, `apps/resource-engine-bench`, `apps/resource-engine-jarvis` | P4 | Design, deterministic policy core (replay tests) and a bench that records Windows signals and replays them (directives never executed), and an adapter that gates JARVIS model residency |
| Automation | `apps/automation`, `docs/automation/DESIGN.md` | P3 | Window with a macro recorder (record, name, save, play, stop) and file routines (`apps/automation/app`), also played by JARVIS after a yes; never run on Windows. Core plus isolated worker processes and safe built-in actions; shareable dry-run recipe libraries with optional Ed25519 signatures; six idea cores on fakes; optional network-quality trigger (PR #49, fake-tested); approved, finite plans only, no autonomous execution |
| Sandbox | `apps/sandbox`, `docs/sandbox/` | P3 | Architecture, threat model, prior art, owner test list, and a core crate (policy model, launcher trait, audit log, Job Object backend) |
| Terminal | `apps/terminal`, `docs/terminal/DESIGN.md` | P3 | C++17 core and offline config validator for profiles and project sessions that plans Windows Terminal/conhost launches without passing user arguments through a shell; startup and agent helper cores; WezTerm/Alacritty hosts and a command palette; alternatives research in `docs/terminal/ALTERNATIVES.md`; Linux tests, MSVC build in CI |
| Network | `apps/network`, `docs/network/DESIGN.md` | P3 | Read-only diagnostics core (adapters, connectivity, DNS probe, counters), latency/timeout graphs, per-app usage reconciliation; gaming ping monitor (good/unstable/bad on fakes, no live game result) with an optional Resource Engine adapter; "Why is it slow?" window |
| Recovery | `apps/recovery`, `docs/recovery/` | P4 | Verified repair and rollback core for Settings changes and Updater releases; read-only scan and plan, confirmed execution; window for snapshots of LyfeOS app data |
| Setup | `apps/setup`, `docs/setup/` | P5 | Per-user modular install/uninstall core: signed catalogue, dependency closure, hash-confirmed dry-run plans, journalled install with full rollback and crash recovery, opt-in reversible HKCU shell integration, reuses the Updater for signatures and layout; fake host for tests; Windows backend compile-checked only |
| Updates | `apps/updater`, `docs/updates/DESIGN.md` | P4 | Signed (Ed25519) app-only updater core with verified rollback, Windows swap backend and signing runbooks; no keys or releases in Git |
| JARVIS Core, Voice, bridge, pill, host | `apps/jarvis`, `services/voice*`, `apps/jarvis-voice-bridge`, `apps/jarvis-pill`, `apps/jarvis-host` | P3 (active by owner decision) | Prototypes, including prompt-cache reuse and constrained intent decoding for faster turns (PR #46); opt-in per-user host with no autostart, confirmed Notepad/Snipping Tool voice commands and a conflict-checked push-to-talk hotkey; GPL eSpeak stays in a separate worker process; Windows, global-hotkey, app-launch and real-mic verification remain pending |
| Control Centre | `apps/control-centre` | P2 | Volume, per-app volume and quick buttons in one window; nothing stays running after closing |
| Session | `apps/session`, `docs/session/DESIGN.md` | P5 (active by owner decision) | Named pipe for this user only, events for settings, display, power, lock and app stops, restart after a crash; Helper and Launcher use it; tried in Wine, never run on Windows |
| Helper | `apps/helper` | P2 | Tray icon and hotkeys for the other apps; starts with Windows only if ticked in Setup |
| Notepad | `apps/notepad`, `docs/notepad/DESIGN.md` | P2 | Text editor with a Markdown notes vault (wikilinks, graph, inbox) and a board for a TODO.md; local only |
| Review | `apps/review`, `docs/review/DESIGN.md` | P2 | Shows what an agent changed in a Git folder: not committed or the whole branch, tick files off, comment on a line, copy the comments; reads only and never runs a program named by the folder; opens from a chat in Workspaces; tests and tried in Wine with a stand-in for Git, never run on Windows |
| Screenshot | `apps/screenshot`, `docs/screenshot/DESIGN.md` | P2 | Capture, history, offline text recognition, opt-in annotation, pinning, colour picker |
| Media | `apps/media`, `docs/media/DESIGN.md` | P2 | Image viewer with quick edit, audio and video playback, music library, subtitles |
| Sketch | `apps/sketch` | P2 | Painting app, phase A: layers, brushes, OpenRaster files |
| Mail | `apps/mail` | P2 | Reads and searches Gmail, Yahoo, iCloud and other IMAP inboxes together. Missing: Outlook/Hotmail sign-in, writing and replying. Never tried with a real mailbox |
| Weather | `apps/weather` | P2 | Now, the next 24 hours and 7 days for one city, from Open-Meteo (free, no account). Nothing runs in the background. Never run on Windows |
| Widgets | `apps/widgets` | P2 (active by owner decision) | Clock, weather, month, PC load and a cat on the desktop, behind every window, and your own from small text files; an optional floating bar with the same widgets and your open apps, which can put the Windows taskbar away and brings it back; quiet during games with Session; tried in Wine, the bar also on GitHub's Windows, never on a real PC |
| Backgrounds | `apps/backgrounds` | P2 | A library behind the Wallpaper page of Settings: ten photos and the three startup pictures (Bloom, Dream, Cat) for the desktop and the lock screen, with your own put back in one click. Plays the chosen one once, full screen, at the first sign-in after the first install. The photos are not in Git. Never run on Windows |
| Browser setup | `apps/browser-setup` | P2 | Installs Brave through WinGet and sets official Brave policies, with full undo. Saving needs one administrator approval because the policies are machine-wide |
| Echo | `apps/desktop-agent`, `docs/desktop-agent/PLAN.md` | P3 | Screen assistant ported from Echo (MIT) to Rust; acting on the screen is off by default and needs consent for each session |
| Vault MCP | `apps/vault-mcp` | P3 | Local MCP server over the notes vault; read-only by default |
| Shared settings crates | `crates/clipboard-config`, `crates/screenshot-config` | P2 | Settings types shared by the apps and Settings |
| Dictation | `apps/dictation` | P3 (active by owner decision) | Offline hold-to-talk prototype reusing Voice capture, with its own speech worker (Cohere Transcribe 2 on transcribe.cpp, CPU by default, Vulkan opt-in); explicit English/French choice, no translation or media retention, UIA password/focus guards, and Unicode-only insertion; Linux fake/process tests and MSVC compile checks only, with Windows, real-mic, accessibility, gaming and owner-RAM verification pending |

