# Apps and roadmap phases

Status: seeded from ROADMAP.md at d763fa2, re-checked against `vibe/main` at b9d5e7a. ROADMAP.md is authoritative; this page is a summary.

- [verified] P0 is Shared UI: native stack prototypes, tokens, components, accessibility, light and dark themes.
- [verified] P1 apps: Explorer (Arke candidate), Monitor (Argus candidate) and Settings.
- [verified] P2 apps: Search, Preview, Packages, Storage, Audio, Archive, Clipboard and Workspaces. ROADMAP.md on `vibe/main` adds Launcher, Screenshot and Media.
- [verified] P3 apps: AI, Sandbox, Network, Terminal and Automation.
- [verified] P4: Recovery, Updates and a Resource engine. P5: Setup.
- [verified] Gates: P0 approved shared UI and architecture; P1 standalone apps tested; P2 productivity suite; P3 advanced tools; P4 reliability and efficiency; P5 integration. OS image last.
- [verified] AGENTS.md says to start P0 only and that later phases need approval. The owner has since had later phases built on `vibe/main`; see [LyfeOS](lyfeos.md).
- [verified] Explorer must keep Windows-style relative date groups: Today, Yesterday, Earlier this week, and so on. ROADMAP.md marks this as a P1 acceptance requirement.
- [verified] V1 priorities dated 2026-12-19 in ROADMAP.md: shared UI palette and static surfaces; Explorer Home, tabs and Storage Changes; Search V1 with a read-only storage feed; Monitor sampling and tray telemetry; JARVIS deferred until Explorer, Monitor and Search are finished. The JARVIS deferral was overridden on 2026-12-20; see [decision 0005](../decisions/0005-jarvis-deferred.md).
- [verified] Upstream candidates per app are listed in docs/RUST_CANDIDATES.md and summarised in [upstream candidates](../research/upstream-candidates.md).
- [verified] Explorer candidate: both were audited. `docs/explorer/EXPLORER_CANDIDATE_REPORT.md` on `vibe/main` records RustyFiles (MIT) as design reference only and Arke (AGPL-3.0) as not imported. `apps/explorer` is its own Win32 code; its only dependency, `apps/storage`, adapts RustyFiles' design under MIT and carries the notice (`apps/storage/NOTICE.md`).
- [open] ROADMAP.md still names Arke as the Explorer candidate. The owner may want that row updated.
- [open] Search phase conflict: ROADMAP.md lists Search as P2 in the phase table, but the V1 list includes Search V1 acceptance items, and the code table on `vibe/main` lists Search and Storage as P1. The owner must confirm the phase.
- [verified] Search candidate: `apps/search/THIRD_PARTY.md` on `vibe/main` says Search contains no third-party code. Flux Launcher was a UX reference only and Anything (GPL-3.0) was not reused. Search talks to an already-running Everything if there is one.
- [open] ROADMAP.md names Flow Launcher/Everything for Search while docs/RUST_CANDIDATES.md lists Flux Launcher and Anything. The code uses none of them as a base; the owner has not said whether to update the row.
- [verified] `apps/search/STORAGE_ADAPTER.md` exists on `feature/search` and on `vibe/main`, not on `main`.
