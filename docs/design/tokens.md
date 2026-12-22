# Design token reference

Canonical source: [`crates/design-tokens/design-tokens.json`](../../crates/design-tokens/design-tokens.json).
All ratios below are measured with the WCAG contrast formula and enforced by `cargo test`.

## Palette

Core colors are approved in [ROADMAP.md](../ROADMAP.md). Sakura, Lavender, Mint, Peach, Butter,
Periwinkle, Slate and Rose hex values are **proposed** by this package and pinned by tests.

| Name | Hex | Role |
|---|---|---|
| Cobalt | `#1845F5` | Primary accent: links and filled buttons on light surfaces |
| Sky | `#A6C9F5` | Secondary accent: dark-theme links, focus rings, pastel highlight |
| Paper | `#F5F5F2` | Light background; text on dark or cobalt surfaces |
| Lilac | `#C4B5ED` | Pastel highlight surface |
| Ink | `#17171B` | Primary text on light; dark-theme background |
| Sakura | `#F2C4D8` | Pastel highlight surface (proposed) |
| Lavender | `#DCD0F2` | Pastel highlight surface (proposed) |
| Mint | `#C4E8D2` | Pastel highlight surface (proposed) |
| Peach | `#F6D8C0` | Pastel highlight surface (proposed) |
| Butter | `#F2E8B8` | Pastel highlight surface (proposed) |
| Periwinkle | `#C2CDF2` | Pastel highlight surface (proposed) |
| Slate | `#565D6D` | Muted text on light surfaces (proposed) |
| Rose | `#D96C8A` | Decorative accent; ink text only (proposed) |

Pastel highlights always carry Ink text (5.5:1 or better on every highlight, including Rose).
Paper text on Cobalt is 6.0:1. Cobalt on Ink is 2.7:1 and is therefore never used for dark-theme
link text; Sky on Ink is 10.5:1.

## Themes

Each theme defines semantic roles: `background`, `surface`, `text`, `textMuted`, `accent`,
`accentText`, `focusRing`, `border` (plus `surfaceRaised` and `accentStrong` in dark).

| Role | Light | Dark | High contrast |
|---|---|---|---|
| background | Paper `#F5F5F2` | Ink `#17171B` | `#000000` |
| surface | `#FFFFFF` | `#232329` | `#000000` |
| surfaceRaised | — | `#2E2E36` | — |
| text | Ink `#17171B` | Paper `#F5F5F2` | `#FFFFFF` |
| textMuted | Slate `#565D6D` | `#A6ADBD` | Paper `#F5F5F2` |
| accent (links) | Cobalt `#1845F5` | Sky `#A6C9F5` | Sky `#A6C9F5` |
| accentStrong (buttons) | Cobalt `#1845F5` | Cobalt `#1845F5` | Sky `#A6C9F5` |
| accentText | Paper `#F5F5F2` | Paper `#F5F5F2` | Ink `#17171B` |
| focusRing | Cobalt `#1845F5` | Sky `#A6C9F5` | `#FFFFFF` |
| border | `#D8D8D2` | `#3A3A44` | `#FFFFFF` |

Theme-specific neutrals (`#FFFFFF`, `#232329`, `#2E2E36`, `#A6ADBD`, `#D8D8D2`, `#3A3A44`,
`#000000`) are deliberately outside the palette; they are surface derivatives, not brand colors.
Borders are decorative separators and are exempt from the 3:1 non-text requirement; focus rings
are not and are tested at 3:1 (AAA in high contrast).

### Contrast summary (minimum across declared pairs)

| Theme | Requirement | Lowest measured pair |
|---|---|---|
| Light | AA 4.5:1 text, 3:1 focus | 6.0:1 (muted text, links, buttons) |
| Dark | AA 4.5:1 text, 3:1 focus | 6.0:1 (button text) |
| High contrast | AAA 7:1 everywhere | 10.5:1 (button text) |
| Palette highlights | AA 4.5:1 ink text | 5.5:1 (ink on Rose) |

The authoritative, always-current list is the `contrastPairs` data in the JSON file; the table
above is a summary, and the tests are the enforcement.

## Syntax colours

Code, config and log views use `themes.<theme>.syntax` scopes, and terminals use `terminal.dark` /
`terminal.light`. Values, contrast and rules: [syntax-colours.md](syntax-colours.md).

## Typography

| Token | Value |
|---|---|
| fontFamily.sans | Hiragino Kaku Gothic ProN, Yu Gothic UI, Meiryo, system-ui, sans-serif |
| fontFamily.serif | Hiragino Mincho ProN, Yu Mincho, Noto Serif JP, serif |
| fontFamily.mono | Cascadia Code, Consolas, SF Mono, monospace |
| fontSize | xs 12, sm 14, md 16, lg 20, xl 24, 2xl 32 (px) |
| lineHeight | tight 1.3, normal 1.6, relaxed 1.8 |
| fontWeight | regular 400, medium 500, bold 700 |

Gothic sans carries functional UI (80%); Mincho serif is reserved for artistic accents (15%).
Relaxed line height suits Japanese text. Body text defaults to md/16px at normal line height.

## Spacing

4px base grid: `0, 4, 8, 12, 16, 24, 32, 48, 64` px (keys `0, 1, 2, 3, 4, 6, 8, 12, 16`).
Use the scale rather than arbitrary values; dense functional UI stays on the smaller steps.

## Radii

`none` 0, `sm` 4px, `md` 8px, `lg` 12px, `xl` 20px, `full` 9999px. Controls use `lg`, cards and
panels use `xl`, keycaps use `sm`. The owner chose the softer corners on 2026-12-22. `full` is reserved for pills and
avatar-style masks.

## Motion

| Token | Value |
|---|---|
| duration | fast 100ms, normal 200ms, slow 300ms |
| easing.standard | cubic-bezier(0.2, 0, 0, 1) |
| decorativeAnimationMaxFps | 24 |

**Reduced motion** (honor `prefers-reduced-motion` / OS setting): all durations become `0ms`,
transitions become `none`, decorative animation is disabled (static cached frames only), no
perpetual or looping animation in any theme, startup artwork is immediately skippable and never
delays sign-in, and essential state changes are instant or opacity-only.
