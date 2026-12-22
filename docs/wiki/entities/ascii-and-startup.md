# ASCII artwork and startup workstream

Status: planned on `main`. `vibe/main` has the Bloom startup in Setup.

- [owner] Use [Grainrad](https://grainrad.com/) to make ASCII art (chat, 2026-12-22). It is a web tool, not a dependency.
- [open] No terms of use were found on the Grainrad page. Check them before shipping art made with it.
- [verified] ROADMAP.md, P0: prototype a shared ASCII artwork library and standalone terminal-inspired startup concepts (Bloom, Dream, Cat). Measure CPU, GPU, RAM and accessibility.
- [verified] ROADMAP.md, P5: evaluate supported Windows sign-in integration. Preserve native authentication, collect no credentials, add no artificial delays and weaken no security.
- [verified] AGENTS.md: never collect credentials in decorative UI, never replace secure authentication with a mock terminal, and never delay startup for artwork.
- [verified] docs/DESIGN.md: cap decorative animation at 24 FPS, allow immediate skip and reduced motion, and stop rendering on dismissal.
