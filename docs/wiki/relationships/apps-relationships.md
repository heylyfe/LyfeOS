# App relationships

Status: seeded from ROADMAP.md and docs/JARVIS-HANDOFF-v3.md at d763fa2, re-checked against `vibe/main` at b9d5e7a. Both are owner documents; this page only summarises them.

- [verified] Explorer and Storage: Storage is a capability of Explorer, not a separate required app. ROADMAP.md: "Explorer includes Storage."
- [verified] Storage Changes is Explorer's history of disk scans. It keeps bounded history, uses no automatic cleanup and has no resident monitor.
- [verified] Search V1 depends on Explorer. ROADMAP.md requires a versioned, read-only LYFE-STORAGE-FEED exporter that matches `apps/search/STORAGE_ADAPTER.md`.
- [verified] The contract is on `vibe/main` and `feature/search`, not on `main`. On `vibe/main`, `apps/storage/src/feed.rs` writes the feed and `apps/search/src/storage_feed.rs` reads it. The code was read, not run.
- [owner] The feed keeps the name `LYFE-STORAGE-FEED 1` as an internal exception to the no-"Lyfe" rule. It is the file header that both apps check. See [decision 0007](../decisions/0007-owner-answers-2026-12-22.md).
- [verified] The Monitor app is not in the repo. Its Argus fork is on the owner's PC; `docs/monitor` and `tools/monitor` on `vibe/main` hold the audit, fork notes and launcher scripts.
- [verified] Monitor and Argus: ROADMAP.md keeps Argus branding and layout for Monitor until its functionality is mature. Argus is the upstream candidate; Monitor is the app name.
- [verified] JARVIS is planned to connect to Explorer, Search and Monitor through typed APIs. docs/JARVIS-HANDOFF-v3.md says to build those APIs first and to use Monitor telemetry rather than separate polling. On `vibe/main` those connections sit behind adapters (docs/ARCHITECTURE.md).
- [verified] JARVIS is active. The deferral in docs/JARVIS-HANDOFF-v3.md and in ROADMAP.md on `main` was overridden; see [decision 0005](../decisions/0005-jarvis-deferred.md).
- [owner] JARVIS is the general assistant and Echo (`apps/desktop-agent`) is the screen assistant. JARVIS can hand screen tasks to Echo.
- [assumption] JARVIS is a separate assistant, not part of the Explorer, Search or Monitor apps. The handoff calls it "a planned local-first Windows assistant for LyfeOS."
