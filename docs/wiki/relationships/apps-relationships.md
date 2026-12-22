# App relationships

Status: seeded from ROADMAP.md and docs/JARVIS-HANDOFF-v3.md at d763fa2. Both are owner documents; this page only summarises them.

- [verified] Explorer and Storage: Storage is a capability of Explorer, not a separate required app. ROADMAP.md: "Explorer includes Storage."
- [verified] Storage Changes is Explorer's history of disk scans. It keeps bounded history, uses no automatic cleanup and has no resident monitor.
- [verified] Search V1 depends on Explorer. ROADMAP.md requires a versioned, read-only LYFE-STORAGE-FEED exporter that matches `apps/search/STORAGE_ADAPTER.md`.
- [open] That adapter file is not on `main`, so the Search-to-Explorer contract cannot be checked from the repo yet. Not checked: whether `feature/search` exists on origin.
- [open] ROADMAP.md names the feed "LYFE-STORAGE-FEED 1". AGENTS.md forbids "Lyfe" prefixes. The owner should decide whether to rename the feed.
- [verified] Monitor and Argus: ROADMAP.md keeps Argus branding and layout for Monitor until its functionality is mature. Argus is the upstream candidate; Monitor is the app name.
- [verified] JARVIS is planned to connect to Explorer, Search and Monitor through typed APIs. docs/JARVIS-HANDOFF-v3.md says to build those APIs first and to use Monitor telemetry rather than separate polling. None of this exists yet.
- [verified] JARVIS is deferred. docs/JARVIS-HANDOFF-v3.md is dated 2026-12-19 with status "research only; implementation deferred." ROADMAP.md says to start it only after Explorer, Monitor and Search are finished and owner-tested.
- [assumption] JARVIS is a separate assistant, not part of the Explorer, Search or Monitor apps. The handoff calls it "a planned local-first Windows assistant for LyfeOS."
