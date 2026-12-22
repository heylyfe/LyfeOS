# Preview UI token provenance

## Source and independent-PR default

The optional egui UI reads `apps/preview/design-tokens.json`, an exact snapshot of the canonical file from **PR #18**, commit **`af1105cef96996c75ed9f2e6cdee05fbd063550f`** on branch `vibe/design-tokens-298350`.

- Source: https://github.com/heylyfe/LyfeOS/blob/af1105cef96996c75ed9f2e6cdee05fbd063550f/crates/design-tokens/design-tokens.json
- SHA-256: **`5c510a57f051a670a9eacaa64087fbf5397f18e25d6b8bf4898ce0a20afd2a36`**
- A test pins that hash and checks the semantic color roles, WCAG contrast, spacing, and type sizes.

PR #18 and PR #23 are independent drafts based on `main`. A path dependency would make PR #23 unbuildable until PR #18 merged, while merging or editing PR #18 would exceed this task's scope. The reviewed snapshot is therefore the default for this increment; it does not change PR #18 or stack the branches. After PR #18 merges, a separate change should replace the snapshot with the shared `design-tokens` crate/path dependency and remove the duplicate JSON. Any intentional token update must change the reviewed hash and contrast tests together.

## Applied values

- System, Light, Dark, and manual High contrast choices use the JSON semantic roles for background, surface, text, muted text, accent, button text, focus ring, and border.
- The 4 px spacing grid, 4 px radius, 12/14/16/20 px type sizes, and solid surfaces come from the same file.
- Light/dark follow the OS when System is selected. High contrast is also available manually. Text/body, muted text, links/accent, button text, and focus roles are tested at the PR #18 AA/AAA thresholds.
- Animation time is zero, there is no decorative content or perpetual repaint loop, and egui memory/window persistence is disabled.
- The initial viewport is 960 × 720 logical pixels with a 420 × 320 minimum. Native DPI and work-area behavior still require physical Windows verification.

## Remaining UI gates

The snapshot supplies color, spacing, radius, and type-size values. The current build uses egui's bundled default font files rather than downloading or installing the canonical Hiragino/Yu Gothic font stack. Their OFL-1.1 and Ubuntu-font-1.0 notices are recorded in `DEPENDENCIES.md`. Exact Windows font fallback, Japanese glyph coverage, screen-reader announcements, keyboard focus, 200% text scaling, high-contrast OS integration, and per-monitor DPI remain owner verification items.

Validation in the Linux sandbox is headless: egui key input, state transitions, token contrast, texture bounds, and fallback rendering are tested without opening a window. No physical screenshot, accessibility, performance, or Windows runtime claim is made.
