# LyfeOS

Status: seeded from `main` at d763fa2, re-checked against `vibe/main` at b9d5e7a.

- [verified] `main` has no application code. At d763fa2 it tracks 11 files, all documentation or agent rules (`git ls-tree -r d763fa2`).
- [verified] `vibe/main` has the application code: 41 directories under `apps/` and 4 under `crates/` at b9d5e7a. Its ROADMAP.md table "Code on the vibe/main branch" gives the state of each app. They are prototypes: docs/VIBE-MAIN.md says physical testing on the owner's PC is still needed.
- [owner] `vibe/main` was created at the owner's request (chat, 2026-12-20) to combine the draft PRs. Agents may not merge or push to `main`.
- [owner] The owner has had apps from P1 to P5 built since 2026-12-20, so work is no longer limited to P0. ROADMAP.md on `vibe/main` keeps the limit that later-phase code is "not approval to ship it ahead of P0/P1".
- [owner] AGENTS.md on `vibe/main` now says phases are priorities, not limits. `main` still has the old "Start P0 only" line. See [decision 0007](../decisions/0007-owner-answers-2026-12-22.md).
- [verified] A Windows 11 enhancement suite. README.md describes it as "Windows 11 enhancement suite; standalone apps first."
- [verified] Apps are built standalone before any OS integration. AGENTS.md: "Build standalone Windows 11 apps before OS integration."
- [verified] Functional names only, no codenames or "Lyfe" prefixes. AGENTS.md and README.md say so. ROADMAP.md is an exception: it keeps the Argus branding for Monitor until its functionality is mature.
- [verified] Improve audited upstream projects; never merely rebrand them. AGENTS.md.
- [verified] No OS modifications yet. README.md and docs/ARCHITECTURE.md. See [decision 0002](../decisions/0002-no-os-changes-yet.md).
- [verified] Palette: the twelve-colour pastel palette is approved. docs/DESIGN.md on `vibe/main` lists it with hex values as "owner-approved 2026-12-19", which agrees with the ROADMAP.md V1 list. The five-colour "Proposed" wording survives only in the older docs/DESIGN.md on `main`.
- [owner] Base colours: the ROADMAP.md values govern (Sky #A6C9F5, Paper #F5F5F2, Ink #17171B). Explorer still uses its own values. See [decision 0007](../decisions/0007-owner-answers-2026-12-22.md).
- [verified] Agent work follows AGENTS.md: claim a scoped issue, use a feature branch, no force pushes, no unrelated edits, and report real commands and results.
- [open] Which shared UI framework will be used. See [architecture](architecture.md).
