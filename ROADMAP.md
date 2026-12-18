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

## ASCII and startup workstream
P0: prototype shared ASCII artwork library and standalone terminal-inspired startup visual concepts (Bloom, Dream, Cat). Measure CPU/GPU/RAM and accessibility. P5: evaluate supported Windows startup/sign-in integration; preserve native authentication, no credential collection, no artificial delays, no security weakening. Integration contingent on compatibility and rollback tests; fallback to optional post-login presentation.

## Explorer — mandatory date grouping
Preserve familiar Windows Explorer relative-date groups: Today, Yesterday, Earlier this week, Last week, Earlier this month, Last month, Older. Downloads defaults to date grouping. Support collapsible groups, optional file counts and aggregate sizes, persistent per-folder preferences, grouping by modified/created date, type, size or name, independent sorting and no grouping. Respect locale, local calendar boundaries and time zone; test midnight/week/month rollover, daylight saving, empty groups and large folders. Grouping must not trigger recursive disk scans or block browsing. Treat as P1 acceptance requirement regardless of upstream choice.
