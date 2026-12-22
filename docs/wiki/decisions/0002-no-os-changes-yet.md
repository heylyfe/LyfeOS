# Decision 0002: no OS changes yet

Status: current, as stated by owner documents.

- [verified] README.md: "Start with P0 issues; no OS modifications yet."
- [verified] docs/ARCHITECTURE.md: "No OS changes yet."
- [verified] AGENTS.md: build standalone apps before OS integration. ROADMAP.md places OS integration at P5, with the OS image last.
- [verified] `apps/setup` on `vibe/main` is a P5 prototype. Its design allows only per-user registry keys (HKCU), with no elevation, services or shell replacement (`docs/setup/DESIGN.md`).
- Consequence: no installer, shell integration, registry edits or system services belong in P0 work.
