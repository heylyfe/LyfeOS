# Shared app look

One look for every LyfeOS app. Native apps read these values from
`design_tokens::ui` (`UiTheme`, `Metrics`, `fonts`), so nobody re-resolves
tokens by hand. egui apps (Clipboard, Preview) read the same JSON.

Explorer, Search and Storage are out of scope here: they follow the
approved Explorer design in [DESIGN.md](../DESIGN.md).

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
| Icons | Original, 20 px, solid pastel fill + ink glyph (see Launcher `icon.rs`) | `layout.icon` |

All sizes are 96-DPI pixels. Scale with `Metrics::scale(px, dpi)`.

## Empty states

One short sentence saying what goes here, one action, and the shortcut.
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
| Daily | MS Sans Serif stock font; white inputs on a dark window; 12 px padding | Yu Gothic UI, dark inputs, 16 px padding, 32 px controls. Buttons are still grey system buttons (needs owner-draw) |
| Launcher | Segoe UI 15/22 px; light only | Yu Gothic UI 16/20 px; follows Windows light/dark |
| Notepad | Stock font in status bar, palette and settings | Yu Gothic UI there; editor font unchanged (Consolas 14) |
| Media | Follows Windows theme, own `Theme` struct | Unchanged; can switch to `UiTheme` later |
| Screenshot | Palette colours for overlay | Unchanged |
| JARVIS pill | Fixed ink pill | Unchanged (overlay, always dark) |
| Settings | Reads tokens | Unchanged |
| Clipboard, Preview | egui, own copy of the tokens JSON (PR #18 snapshot, syntax block missing) | Unchanged; switch to the crate later |
| Terminal | C++, scheme synced to tokens by test | Unchanged |
| Archive, Setup, Workspaces, Sandbox, Recovery, Network, Audio | No window yet (CLI or library) | Follow this page when a UI is added |
| Explorer, Search, Storage | Owner-built | Not touched |
