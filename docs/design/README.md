# LyfeOS design system

Framework-neutral design tokens and guidelines for the LyfeOS shared UI (P0).
The canonical token source is [`crates/design-tokens/design-tokens.json`](../../crates/design-tokens/design-tokens.json);
the [`design-tokens`](../../crates/design-tokens) Rust crate reads that same file and enforces
accessibility invariants in tests. No UI framework is chosen or implied.

See [ui-guidelines.md](ui-guidelines.md) for the shared app look (fonts, spacing, focus, empty states) and the app audit, [tokens.md](tokens.md) for the full token reference and [syntax-colours.md](syntax-colours.md) for code and terminal colours.

## Principles

- **80% functional, 15% artistic, 5% whimsical.** Art and whimsy never block or delay a task.
- **Japanese-inspired.** Gothic sans for functional UI, Mincho serif reserved for artistic accents,
  generous line height, restrained asymmetry. Whimsical, not childish; cats rare and optional.
- **Solid surfaces only.** No glass, blur, backdrop filters, transparency stacks, live shaders or
  perpetual animation. Decorative animation is capped at 24 FPS with precomputed frames.
- **Accessible by default.** Keyboard and screen-reader support, DPI scaling, WCAG AA contrast in
  light and dark themes, WCAG AAA in the high-contrast theme, and full reduced-motion behavior.
  Contrast requirements are enforced by `cargo test` in the tokens crate, not by review alone.

## Package layout

| Path | Purpose |
|---|---|
| `crates/design-tokens/design-tokens.json` | Canonical tokens: palette, themes, typography, spacing, radii, motion, contrast pairs |
| `crates/design-tokens/src/` | Rust reader: alias resolution, color math, contrast-pair loading |
| `crates/design-tokens/tests/` | WCAG AA/AAA enforcement and token invariant tests |
| `docs/design/tokens.md` | Human-readable token reference |

## Consuming the tokens

Any framework can read the JSON directly. Color values are hex strings; theme colors alias palette
entries with `{pointer.to.token}` syntax (for example `{palette.cobalt}`). The Rust crate resolves
these aliases and exposes the same data typed:

```rust
use design_tokens::TokenSet;

let tokens = TokenSet::embedded();
let cobalt = tokens.palette_color("cobalt")?;
let dark_accent = tokens.theme_color("dark", "accent")?;
let ratio = cobalt.contrast_ratio(&dark_accent);
```

## Accessibility commitments

- Body and muted text meet WCAG AA (4.5:1) on every declared surface in every theme.
- Focus indicators meet WCAG non-text contrast (3:1) against adjacent backgrounds.
- The high-contrast theme meets WCAG AAA (7:1) for all declared pairs.
- Ink text is the only approved text color on pastel highlight surfaces and on Rose.
- Cobalt is a link/button color on light surfaces; on dark surfaces links use Sky instead,
  because Cobalt on Ink is only 2.7:1.
- Reduced motion zeroes all durations, disables decorative animation, and keeps essential state
  changes instant or opacity-only. Startup artwork is immediately skippable and never delays sign-in.

## Verification

```sh
cd crates/design-tokens
cargo test
```

The suite checks every declared contrast pair against its minimum ratio, pins the approved palette
hex values, validates that all aliases resolve, and guards the spacing grid, radii, type scale and
reduced-motion rules against drift.
