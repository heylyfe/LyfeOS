# LyfeOS

Status: seeded from repo at d763fa2.

- [verified] Implemented: none. At d763fa2 the repo tracks 22 files, all documentation or agent rules. No application code exists yet.
- [verified] A Windows 11 enhancement suite. README.md describes it as "Windows 11 enhancement suite; standalone apps first."
- [verified] Apps are built standalone before any OS integration. AGENTS.md: "Build standalone Windows 11 apps before OS integration."
- [verified] Functional names only, no codenames or "Lyfe" prefixes. AGENTS.md and README.md say so. ROADMAP.md is an exception: it keeps the Argus branding for Monitor until its functionality is mature.
- [verified] Improve audited upstream projects; never merely rebrand them. AGENTS.md.
- [verified] No OS modifications yet. README.md and docs/ARCHITECTURE.md. See [decision 0002](../decisions/0002-no-os-changes-yet.md).
- [verified] Design direction: docs/DESIGN.md lists a five-colour cobalt/sky/paper/lilac/ink palette as "Proposed".
- [verified] ROADMAP.md (V1 list, dated 2026-12-19) calls an "expanded pastel palette" with twelve named colours "approved".
- [open] These two documents disagree on palette status. The owner must say which one governs.
- [verified] Agent work follows AGENTS.md: claim a scoped issue, use a feature branch, no force pushes, no unrelated edits, and report real commands and results.
- [open] Which application stack will be used. ARCHITECTURE.md asks to compare native C#/WinUI/WPF and Rust prototypes first.
