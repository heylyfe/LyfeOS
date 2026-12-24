# ASCII artwork and startup workstream

Status: planned on `main`. `vibe/main` has the Bloom startup in Setup, and Bloom, Dream or Cat once at the first sign-in.

- [owner] Use [Grainrad](https://grainrad.com/) to make ASCII art (chat, 2026-12-22). It is a web tool, not a dependency.
- [verified] Grainrad has no terms or licence page; its About page only says the tool is free (checked 2026-12-22).
- [verified] One set of four ASCII pictures for empty windows (Mail, Preview, Media, Launcher) lives in `crates/design-tokens/art`. Each loops while its window is in front. Our own drawings, turned into text with Grainrad.
- [verified] ROADMAP.md, P0: prototype a shared ASCII artwork library and standalone terminal-inspired startup concepts (Bloom, Dream, Cat). Measure CPU, GPU, RAM and accessibility.
- [verified] ROADMAP.md, P5: evaluate supported Windows sign-in integration. Preserve native authentication, collect no credentials, add no artificial delays and weaken no security.
- [verified] AGENTS.md: never collect credentials in decorative UI, never replace secure authentication with a mock terminal, and never delay startup for artwork.
- [verified] docs/DESIGN.md: cap decorative animation at 24 FPS, allow immediate skip and reduced motion, and stop rendering on dismissal.
- [owner] The Bloom rose also plays once as the first startup of the OS, and its still is a lock screen picture (chat, 2026-12-23).
- [verified] `apps/backgrounds` holds it and Settings (`settings.exe --flower`) plays it. Setup asks for it after the first install, through a RunOnce value for this user, which Windows deletes before running it. It starts after the normal Windows sign-in and never touches it. Not run on Windows.
- [verified] `design_tokens::ui::startup` holds Dream (a cobalt moon over clouds) and Cat (eyes in the dark, then a ginger cat). Their drawings are original (`crates/design-tokens/art/startup.js`) and were turned into letters with Grainrad; the setting `appearance.startup` chooses one. A `startup-cat.txt` beside the photos of Settings replaces the ginger cat with a kitten in the grass (`startup/kitten.rs`); that file stays out of Git, its photo has no known licence. Run in Wine only.
