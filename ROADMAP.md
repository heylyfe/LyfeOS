# Roadmap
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
Gates: P0 approved shared UI and architecture; P1 standalone apps tested; P2 productivity suite; P3 advanced tools; P4 reliability/efficiency; P5 integration. OS image last, legitimate user-provided media only.
Benchmarks: stock vs changes on Ryzen 5 9600X, RX 9060 XT 16GB, 16GB DDR5; repeat identical workloads, FPS/1% lows/frame times/CPU/GPU/RAM/disk/power/stability, report variance. No guarantee of zero regressions or anti-cheat compatibility without physical testing.

## Desktop workflows — design review #8

The supplied FlowOS demo is a visual reference. Use our original solid surfaces, icons and artwork. Keep Windows Start, taskbar, Snap and notifications available. Only P0 design work is in scope now.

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
