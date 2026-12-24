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
  On a picture tile (Control Centre) it is 8 × 16 px with a notched end and hangs
  at the right, beside the tile's name.

## Defaults (chosen 2026-12-21)

| Thing | Rule | Source |
|---|---|---|
| Theme | Follow Windows: high contrast, else `AppsUseLightTheme`, else **dark** | `UiTheme::named` |
| UI font | Yu Gothic UI, 14 px body, 12 px small, 20 px titles | `fonts::UI`, `Metrics` |
| Code font | Consolas in GDI apps (single face, always installed) | `fonts::MONO` |
| Window padding | 16 px | `layout.windowPadding` |
| Gap between controls | 8 px | `layout.gap` |
| Control height | 32 px (buttons, inputs, rows) | `layout.controlHeight` |
| Radius | 12 px controls, 20 px cards and panels. Long text boxes and lists are still square | `radii.lg`, `radii.xl` through `Metrics` |
| Focus | 2 px ring in `focusRing`, 1 px gap between it and the fill, never removed, never colour-only on a fill | `layout.focusWidth` |
| Primary button | `accentFill` with `accentText` (tested 4.5:1, 7:1 in high contrast) | `UiTheme` |
| Links, selected text | `accent` | `UiTheme` |
| Inputs | `surfaceRaised` with `text`, not white system boxes on dark windows | `UiTheme` |
| Errors | `danger` text plus words; never colour alone | `UiTheme` |
| Shiori ribbon | Rose, 4 × 12 px, 12 px from the left edge, active item only | palette `rose` |
| Secondary button | `surfaceRaised` fill, 1 px `border` hairline, 12 px radius | `UiTheme` |
| Shortcuts | Small keycaps (`Ctrl` `O`), 12 px mono text, 1 px border, 4 px radius, never "· Ctrl+O" | `fonts::MONO`, `radii.sm` |
| Icons | Original, 20 px by default and 32 px in empty states, solid fills | `layout.icon` |
| App logos | One small object per app, no tile behind it, solid colours, a darker front edge; own sizes from 16 px up | `IconKind`, `crates/design-tokens/art/logos` |

All sizes are 96-DPI pixels. Scale with `Metrics::scale(px, dpi)`.

## Components

The shared blocks live in `design_tokens::ui`. Pure layout, state and colour maths is
cross-platform and tested on Linux; GDI drawing is isolated in `design_tokens::ui::win32` on
Windows. Every size starts at 96 DPI and scales through `Metrics::scale`. These blocks are not
wired into any app yet.

### Stat card

`draw_card` uses a solid `surface` fill, a 1 px `border` and a 20 px radius. The title is 12 px
muted, the value is 20 px, and the caption is 12 px muted. Use 16 px internal padding. No shadow,
glass, glow or gradient.

### Meter

`meter_layout` returns static segment rectangles and the filled count; `draw_meter` paints them
with the accent fill. At 90% or more the fill turns Rose. Always show the numeric label, for
example `3.1 / 4.0 GiB`, so meaning never depends on colour alone. Never animate the fill.

### Empty state

`draw_empty_state` centres one original 32 px icon, one line of title and one muted hint. Reserve
room for one button below the hint. Use a short sentence saying what belongs here and one clear
action. Do not import illustrations or icon libraries.

### ASCII picture

`design_tokens::ui::art` has one set of four, each showing what its app does: a letter in an
envelope (Mail), a framed Mount Fuji (Preview), a record player (Media) and a beckoning cat
(Launcher, nothing found). Windows apps draw one with `win32::draw_art` and move it with
`win32::ArtPlayer`.

- Only in an empty window, one per window, never beside an error.
- It gets its own area next to the words, never under them. `Art::layout` leaves it out when that
  area is too small (so Clipboard has none).
- Muted text colour with one rose part; plain text colour in high contrast.
- The movement loops, 8 steps a second at most, with a pause at rest (the record just turns). It
  runs only while the window is in front: after that it ends its turn, then the picture is still and
  its timer is gone. With Windows' animation effects off it never moves.

How they are made: `crates/design-tokens/art/README.md`.

### Command palette row

`palette_row_layout` reserves right-aligned keycaps before placing the label. `draw_kbd` draws
12 px mono keycaps with a 1 px border and 4 px radius. The selected row uses `shiori_layout`; the
rose ribbon must never intersect the label or keycaps, and is omitted if there is insufficient
room. Group headers are 12 px muted capitals.

### Tabs

`tab_layout` returns the tab rectangles. The active tab has bold text and the rose 4 × 12 px
shiori, 12 px from its left edge, positioned so it never covers the label. Switching is instant,
or opacity-only using `motion::durations().fast`. Never use a sliding indicator.

### Table rules

`table_row_layout` provides 32 px rows and 1 px dividers. Do not use zebra stripes. Right-align
numbers, use 12 px muted headers, and mark the selected row with the shiori as well as text
contrast. Keep the numeric value visible.

### Filter chip

`draw_chip` uses a 24 px pill. When on, use a solid Sakura, Sky or Mint pastel fill with Ink text;
when off, draw a border only. The 2 px focus ring stays visible whenever the chip is focused, in
both states, and is tested against the adjacent background.

### Loading placeholder

`draw_placeholder_lines` draws static muted bars. No shimmer, spinner loop or other repeating
animation. Replace the bars with the real text as soon as it is ready.

Ideas inspired by transitions.dev, uiarc.dev, kobra.systems, bencho.dev, boardui.com,
affectui.com; no third-party code or art copied.

### Tool window

A list of our own apps shows each logo right of its name: `Mark::Logo` (Updates).

`win32::smooth` draws round boxes and line icons with soft edges (Control Centre,
Mail). Use it for new icons and cards.

`win32::panel` is a whole small window: up to a few labelled fields, one list, a
row of buttons (the first is primary) and a status line. Use it when an app
needs nothing more; Archive was the first. It handles theme, DPI, keyboard,
dropped files, file dialogs and messages from worker threads.

### Question

`win32::ask` asks a question or shows numbered steps over a dimmed window: a logo,
a short title, one line about it, up to a few points, and two buttons that say
what they do. The harmless answer has the keyboard. Settings uses it; Marie
found the Windows message box ugly on 2026-12-24.

### App window

Marie found the plain look (rows of equal buttons over a text box) ugly on
2026-12-22 and liked this pattern in Clock and Calculator, so apps follow it:

- One big thing per screen: the dial, the number, the list.
- Each task gets its own tab. No typed-command box in a window.
- Colour sorts things: pastels mark kinds, cobalt marks the one main action,
  rose marks "now". In high contrast the pastels go away.
- Main numbers are 40 px or more; helper text sits right under them.

`win32::canvas` draws it: a flicker-free `Canvas` and `button_face` with hover,
pressed, disabled and keyboard-focus states. Buttons stay real Windows buttons.

`win32::panel` is the ready-made window for a list with a few buttons. A row is an
`Item`: a round badge, a title, a line of detail, and text, a chip or a switch at the
end. `set_form` puts a box and its button on a card under the list, and `set_empty`
says what to do when the list is empty.

`win32::page_text` is a long text box without a frame, for words that are part of
the page. A list row taller than 255 pixels must get its height in `WM_MEASUREITEM`;
`LB_SETITEMHEIGHT` refuses it.

## Motion

`design_tokens::ui::motion` is the only source for shared timing behaviour:

- `durations()` reads `fast` 100 ms, `normal` 200 ms and `slow` 300 ms from the existing `motion`
  block in `design-tokens.json`; the Rust API does not duplicate those values.
- `ease_standard(t)` evaluates `cubic-bezier(0.2, 0, 0, 1)` without another crate. Its endpoints
  are exact and the curve is monotonic.
- On Windows, `reduced_motion()` is true when `SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION)`
  reports animation effects are off. Other targets return false. Reduced motion makes all
  durations and the shake offset zero.
- `shake_offset_px(t)` is one DPI-scaled 4 px shake over 280 ms, with no repeat. Use it only for
  wrong input, never as decoration or a recurring attention signal.

No component loops or animates while idle. Meters and placeholders are static; tabs are instant
or opacity-only. Essential state changes remain visible when motion is reduced. The Windows-only
`examples/ui_gallery.rs` shows every block in light, dark and high-contrast themes. Press Space to
trigger its single wrong-input shake; reduced motion skips the shake and its timer.

## Never

Glass, blur, transparency, gradients behind text, glows, shimmer, perpetual or looping animation,
emoji as icons, white system controls on a dark window, `DEFAULT_GUI_FONT`.

## App audit (2026-12-21, vibe/main 747a1cf)

Nothing here was run on Windows. "Compiles" means `cargo clippy --target
x86_64-pc-windows-gnu` passed on Linux.

| App | Before | Now |
|---|---|---|
| Calculator, Clock, Notes, Calendar | Combined Daily used stock fonts, light inputs on dark surfaces, and grey system buttons | Separate solid-surface Win32 windows use shared `UiTheme`, Yu Gothic UI, themed owner-draw buttons, 12 px radii, accent primary actions, the active-view shiori, scaled focus rings, and generated original icons; calculator keys scale to at least 48 px |
| Launcher | Segoe UI 15/22 px; light only | Yu Gothic UI 16/20 px; follows Windows light/dark |
| Notepad | Stock font in status bar, palette and settings | Yu Gothic UI there; editor font unchanged (Consolas 14) |
| Media | Followed Windows theme through a custom `Theme` struct | Uses `design_tokens::ui::UiTheme` directly; Windows light/dark/high-contrast detection is retained; owner-drawn music rows use the shared shiori, accent hairline, and focus ring |
| Screenshot | Palette colours for overlay | Unchanged |
| JARVIS pill | Fixed ink pill | Unchanged (overlay, always dark) |
| Settings | Reads tokens | Unchanged |
| Clipboard | egui with an old PR #18 JSON snapshot | Reads `design_tokens::EMBEDDED_JSON` through the shared path crate; duplicate snapshot removed |
| Preview | egui, own copy of the tokens JSON | Unchanged |
| Terminal | C++, scheme synced to tokens by test | Unchanged |
| Archive | CLI only | Shared tool window (`win32::panel`) |
| Automation | No window | Cards, line icons, own list rows and a small always-on-top stop box, in light, dark and high contrast; opened in Wine (2026-12-22) |
| Setup, Workspaces, Sandbox, Recovery, Network, Audio | No window yet (CLI or library) | Follow this page when a UI is added |
| Explorer, Search, Storage | Owner-built | Not touched |
