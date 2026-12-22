# Apps and roadmap phases

Status: seeded from ROADMAP.md at d763fa2. ROADMAP.md is authoritative; this page is a summary.

- [verified] P0 is Shared UI: native stack prototypes, tokens, components, accessibility, light and dark themes.
- [verified] P1 apps: Explorer (Arke candidate), Monitor (Argus candidate) and Settings.
- [verified] P2 apps: Search, Preview, Packages, Storage, Audio, Archive, Clipboard and Workspaces.
- [verified] P3 apps: AI, Sandbox, Network, Terminal and Automation.
- [verified] P4: Recovery, Updates and a Resource engine. P5: Setup.
- [verified] Gates: P0 approved shared UI and architecture; P1 standalone apps tested; P2 productivity suite; P3 advanced tools; P4 reliability and efficiency; P5 integration. OS image last.
- [verified] AGENTS.md says to start P0 only and that later phases need approval.
- [verified] Explorer must keep Windows-style relative date groups: Today, Yesterday, Earlier this week, and so on. ROADMAP.md marks this as a P1 acceptance requirement.
- [verified] V1 priorities dated 2026-12-19 in ROADMAP.md: shared UI palette and static surfaces; Explorer Home, tabs and Storage Changes; Search V1 with a read-only storage feed; Monitor sampling and tray telemetry; JARVIS deferred until Explorer, Monitor and Search are finished.
- [verified] Upstream candidates per app are listed in docs/RUST_CANDIDATES.md and summarised in [upstream candidates](../research/upstream-candidates.md).
- [open] Explorer candidate conflict: ROADMAP.md names Arke for P1 Explorer, but docs/RUST_CANDIDATES.md says to check RustyFiles' built-in disk treemap first. Owner must decide.
- [open] Search phase conflict: ROADMAP.md lists Search as P2 in the phase table, but the V1 list includes Search V1 acceptance items.
- [open] Search candidate: ROADMAP.md names Flow Launcher/Everything; docs/RUST_CANDIDATES.md lists Flux Launcher and Anything. Owner must decide.
- [open] ROADMAP.md refers to `apps/search/STORAGE_ADAPTER.md` on `feature/search`. Neither exists on `main` (checked at d763fa2).
- [open] Whether the ROADMAP.md V1 priorities are approved for P0 work. The file says "Current V1 acceptance", but AGENTS.md limits work to P0.
