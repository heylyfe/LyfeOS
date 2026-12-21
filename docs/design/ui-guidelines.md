# Shared app look

One look for every LyfeOS app. Native apps read these values from
`design_tokens::ui` (`UiTheme`, `Metrics`, `fonts`), so nobody re-resolves
tokens by hand. egui apps (Clipboard, Preview) read the same JSON.

Explorer, Search and Storage are out of scope here: they follow the
approved Explorer design in [DESIGN.md](../DESIGN.md).

## Direction

- **Product:** everyday Windows apps, replaced by one calm, local set.
- **Character:** quiet, exact, a little playful.
- **World:** Japanese stationery: washi paper, sumi ink, a cobalt stamp.
- **Moments:** the content itself (a result, a picture, a note). Chrome stays
  in neutrals and one accent so the content carries the colour.
- **Signature:** the *shiori*, a small rose bookmark ribbon (4 × 12 px) hanging
  from the top edge of the active item: the current mode, tab or selected row.
  One per view. It never carries meaning alone: the item also gets accent text
  and an accent hairline. It **never covers text or content**: place it with
  `design_tokens::ui::shiori_layout`, which moves the label clear of it or
  leaves the ribbon out when there is no room (tested in `tests/ui.rs`).

## Defaults (chosen 2026-12-21)

| Thing | Rule | Source |
|---|---|---|
| Theme | Follow Windows: high contrast, else `AppsUseLightTheme`, else **dark** | `UiTheme::named` |
| UI font | Yu Gothic UI, 14 px body, 12 px small, 20 px titles | `fonts::UI`, `Metrics` |
| Code font | Consolas in GDI apps (single face, always installed) | `fonts::MONO` |
| Window padding | 16 px | `layout.windowPadding` |
| Gap between controls | 8 px | `layout.gap` |
| Control height | 32 px (buttons, inputs, rows) | `layout.controlHeight` |
| Radius | 8 px controls, 12 px cards | `radii.md`, `radii.lg` |
| Focus | 2 px ring in `focusRing`, never removed, never colour-only on a fill | `layout.focusWidth` |
| Primary button | `accentFill` with `accentText` (tested 4.5:1, 7:1 in high contrast) | `UiTheme` |
| Links, selected text | `accent` | `UiTheme` |
| Inputs | `surfaceRaised` with `text`, not white system boxes on dark windows | `UiTheme` |
| Errors | `danger` text plus words; never colour alone | `UiTheme` |
| Shiori ribbon | Rose, 4 × 12 px, 12 px from the left edge, active item only | palette `rose` |
| Secondary button | `surfaceRaised` fill, 1 px `border` hairline, 8 px radius | `UiTheme` |
| Shortcuts | Small keycaps (`Ctrl` `O`), muted text, 4 px radius, never "· Ctrl+O" | — |
| Icons | Original, 20 px, solid pastel fill + ink glyph (see Launcher `icon.rs`) | `layout.icon` |

All sizes are 96-DPI pixels. Scale with `Metrics::scale(px, dpi)`.

## Empty states

One short sentence saying what goes here, one action, and the shortcut as keycaps.
Muted text, centred, no illustration bigger than a 20 px icon. Example (Media):
"Open a local image, audio file, or video. You can also drop a file here."

## Never

Glass, blur, transparency, gradients behind text, glows, perpetual animation,
emoji as icons, white system controls on a dark window, `DEFAULT_GUI_FONT`.

## App audit (2026-12-21, vibe/main 747a1cf)

Nothing here was run on Windows. "Compiles" means `cargo clippy --target
x86_64-pc-windows-gnu` passed on Linux.

| App | Before | Now |
|---|---|---|
| Calculator, Clock, Notes, Calendar | Combined Daily used stock fonts, light inputs on dark surfaces, and grey system buttons | Separate solid-surface Win32 windows use shared `UiTheme`, Yu Gothic UI, themed owner-draw buttons, 8 px radii, accent primary actions, the active-view shiori, scaled focus rings, and generated original icons; calculator keys scale to at least 48 px |
| Launcher | Segoe UI 15/22 px; light only | Yu Gothic UI 16/20 px; follows Windows light/dark |
| Notepad | Stock font in status bar, palette and settings | Yu Gothic UI there; editor font unchanged (Consolas 14) |
| Media | Followed Windows theme through a custom `Theme` struct | Uses `design_tokens::ui::UiTheme` directly; Windows light/dark/high-contrast detection is retained; owner-drawn music rows use the shared shiori, accent hairline, and focus ring |
| Screenshot | Palette colours for overlay | Unchanged |
| JARVIS pill | Fixed ink pill | Unchanged (overlay, always dark) |
| Settings | Reads tokens | Unchanged |
| Clipboard | egui with an old PR #18 JSON snapshot | Reads `design_tokens::EMBEDDED_JSON` through the shared path crate; duplicate snapshot removed |
| Preview | egui, own copy of the tokens JSON | Unchanged |
| Terminal | C++, scheme synced to tokens by test | Unchanged |
| Archive, Setup, Workspaces, Sandbox, Recovery, Network, Audio | No window yet (CLI or library) | Follow this page when a UI is added |
| Explorer, Search, Storage | Owner-built | Not touched |
