# Search — design

How the launcher expresses the LyfeOS design brief (repo `docs/DESIGN.md`):
whimsical Japanese digital *stationery* — a calm, tactile object you summon
with a hotkey, not a dashboard. Functional names, solid surfaces, original
icons, readable typography. Heuristic: 80% functional, 15% artistic, 5%
whimsical. Cats rare and optional. No glass, blur, Frutiger Aero, live
shaders or constant animation.

Reference screenshots `01-empty`, `02-list`, `03-actions`, `04-files`,
`05-dark`, `06-dpi-150`, `07-dpi-200` and `08-t3-icon` ship in the package
(produced by the scripted GUI driver); they are not in Git.

## Surfaces

Solid fills only — no acrylic, no blur, no transparency, no shaders
(`src/ui/render.rs` header states this as a hard constraint). The window is a
borderless top-most tool window with a 12 px corner region; all painting goes
through an offscreen back buffer, so a repaint is one blit. High contrast
mode drops rounded corners and uses pure system colors.

## Palette tokens

Base tokens (also the repo-wide palette): paper `#F5F5F2`, ink `#17171B`,
cobalt `#1845F5`, sky `#A6C9F5`, lilac `#C4B5ED`. All values below are from
`Palette` in `src/ui/render.rs`.

| Token | Light | Dark |
| --- | --- | --- |
| `bg` | `#F5F5F2` (paper) | `#17171B` (ink) |
| `surface` | `#FFFFFF` | `#1E1E24` |
| `surface_alt` | `#EFEFEA` | `#24242B` |
| `border` | `#E2E2DB` | `#32323A` |
| `text` | `#17171B` | `#F5F5F2` |
| `muted` | `#6B6B72` | `#A0A0A8` |
| `accent` | `#1845F5` (cobalt) | `#7C93FF` |
| `accent_text` | `#FFFFFF` | `#101014` |
| `sky` | `#A6C9F5` | `#5B7FC4` |
| `lilac` | `#C4B5ED` | `#C4B5ED` |
| `selection` | `#DEDEF8` | `#2A2E4E` |
| `selection_bar` | `#1845F5` | `#7C93FF` |
| badge bg (app / set / file) | `#E4EAFE` / `#EFE9FA` / `#E2EEFB` | `#2A2F4A` / `#332B45` / `#23334A` |
| badge fg (app / set / file) | `#1845F5` / `#6B4FA8` / `#2D5C8F` | `#9FB0FF` / `#D2C4F2` / `#9BC4EE` |
| `input_bg` | `#FFFFFF` | `#1E1E24` |
| `footer_bg` | `#EFEFEA` | `#1B1B20` |
| `scroll` | `#CCC4DC` | `#66617A` |
| `rule` | `#C7D6E6` | `#5E596F` |
| `chip_bg` | `#D9E3ED` | `#403E4D` |

High contrast derives every token from `GetSysColor` (window, window text,
highlight, button face) — never from the brand palette. Theme resolution:
high contrast wins; otherwise `theme=auto` follows the Windows app-theme
registry read; `light`/`dark` force it.

## Typography roles

All fonts come from the OS (nothing bundled), created DPI-scaled with
ClearType quality (`Fonts::create` in `src/ui/render.rs`):

| Role | Font | Size / weight |
| --- | --- | --- |
| input | Segoe UI Variable Display | 19 pt regular |
| title | Segoe UI Variable Text | 11 pt semibold |
| title (strong) | Segoe UI Variable Text | 11 pt bold |
| subtitle | Segoe UI Variable Text | 9 pt regular |
| badge | Segoe UI Variable Text | 7 pt bold, uppercase |
| footer | Segoe UI Variable Text | 9 pt regular |
| mono (ASCII art, path text) | Cascadia Mono | 9 pt regular |
| section | Segoe UI Variable Text | 8 pt bold |

Matched character ranges in result titles are redrawn in the accent color;
everything else stays ink/paper. Fallback if a face is missing is the GDI
default — no font is shipped.

## Layout metrics

96-dpi base values from `src/ui/app.rs`, scaled by `dpi/96` at runtime:

- Window: 760×520 default, clamped to ≥360×240 and to the work area;
  positioned centered horizontally, upper third of the monitor nearest the
  cursor.
- `PAD` 14, `INPUT_H` 54 (input row with the 22×22 seal icon at its left),
  `ACTION_H` 30 (action strip, only when open), `FOOTER_H` 30, `ROW_H` 46.
- Corner radius 12 (window), rows rounded 8, pills fully rounded.
- Custom 3 px scrollbar track on the right edge of the list.

## Icon language

Genuine Windows shell icons first, original GDI geometry as the fallback
(`icons.rs`, `icon_cache.rs`, `draw_source_icon` in `src/ui/render.rs`):

- **Shell icons** (asynchronously extracted on one worker thread, LRU-capped
  at 256, never on the UI thread): Start Menu shortcuts and PATH executables
  use their real icon (T3 Code Nightly shows its genuine T3 mark); files use
  their registered file-type icon; folders the standard folder icon; settings
  pages the real Settings app icon when present. 26×26 with halftone scaling.
- **Fallbacks** while an icon is pending or unavailable: app initial on a
  tinted tile, slider glyph for settings, page outline for files, folder
  silhouette.
- **Contrast wells**: each icon bitmap is classified by average luminance on
  the worker thread. Only a light monochrome icon on a light surface (or a
  dark one on a dark surface) gets a subtle contrasting rounded well behind
  it; everything else stays icon-only. This keeps the layout identical while
  making shell icons legible.
- **Seal** (top-left of the input row): cobalt rounded square with an
  antialiased magnifier raster (`glyph::magnifier`, supersampled in Rust,
  cached per DPI/color) — ring, balanced stroke and rounded handle, no image
  asset.
- **Badges**: `APP` / `SET` / `FILE` / `DIR` uppercase micro-text on tinted
  pills at the right edge of each row — meaning is never carried by color
  alone.
- **Shared pastel accents**: the sky/lilac tokens tint hairline rules, the
  scroll thumb, inactive chips and the selection wash at low strength; the
  layout and the cobalt accent hierarchy are unchanged.

## Sections and Best match

Rows come from `sections.rs` and are drawn in a variable-height owner-drawn
listbox:

- Section headers: `BEST MATCH`, `RECENT`, `APPS`, `SETTINGS`, `FOLDERS`,
  `FILES`, in that order, each with a count and a hairline rule; empty
  sections are omitted. Header rows are 24 px, result rows 46 px
  (DPI-scaled). `RECENT` holds recent searches and launched apps shown for an
  empty query, each with a clock icon for searches.
- **Best match** appears only adaptively: an exact file-name/extension/path
  match for an explicit file query (for example a specific PDF) is promoted
  to the top with a small antialiased spark glyph. It is never repeated in a
  lower section. Otherwise the normal section order stands.
- Keyboard order equals visual order: headers are skipped by Up/Down/Page/
  Home/End, and a mouse click on a header snaps to the nearest result.
- Empty query: real recent searches (clock icon, `GO` badge, Enter re-runs
  the search) followed by frequently/recently launched apps, deduplicated by
  normalized title. Bounded local history only; `Ctrl+Shift+Backspace`, the
  tray menu or `history=0` clears/disables it. Nothing is ever fabricated.

## Selection and action strip

- Selected row: tinted rounded fill (`selection`) plus a 3 px cobalt bar on
  the left edge (`selection_bar`); when the list also has keyboard focus, a
  1 px accent outline is added — focus is always visible.
- `Tab` opens the action strip under the input row: Open, Reveal in Explorer,
  Copy path, Copy name (Copy URI for `ms-settings:` results). `Tab`/
  `Shift+Tab`/`Left`/`Right` cycle, `Enter` runs, `Esc` closes. The strip is
  30 px tall and pushes the list down rather than overlaying it.
- `Ctrl+Enter` reveals in Explorer without opening the strip; `Delete` and
  `Ctrl+C` in the list copy the path — a launcher never deletes files.

## Empty state

Restrained ASCII cat, three lines, Cascadia Mono in the muted color
(`draw_empty` in `src/ui/render.rs`):

```
 /\_/\
( o.o )
 > ^ <
```

Below it: "Search apps, files and settings", a hint line ("Everything index
detected · file search is instant" when an index is present, otherwise
"Type to search · Enter to open · Tab for actions") and one sample line
("try: display · wifi · report.pdf"). Static art only — the cat appears once,
never animates, and is the single whimsical element on the screen.

## Motion

Deliberately zero animation: no transitions, no keyframes, no blinking
caret tricks, no animated art. Idle cost is zero (nothing invalidates), and
reduced-motion users get exactly the same UI as everyone else — there is
nothing to reduce. Repaints happen only on real state changes.

## Accessibility commitments

- Full keyboard operation (every action has a key; see README shortcut
  table); visible focus outline on the selected row.
- Standard `EDIT` control for input: native IME, selection and screen-reader
  editing come from the OS control.
- Owner-drawn `LISTBOX` created with `LBS_OWNERDRAWVARIABLE | LBS_HASSTRINGS`:
  every header and row is pushed as text ("Apps - 4 results",
  "title - subtitle"), so accessibility tools can read the list; selection
  changes raise `NotifyWinEvent(EVENT_OBJECT_SELECTION)` and `LB_SETCURSEL`
  keeps the native selection in sync.
- Per-monitor DPI awareness (`SetProcessDpiAwarenessContext`, v2) with
  runtime re-scaling of all metrics and fonts. `--dpi` is a diagnostic that
  simulates scaling for offscreen screenshots (100/150/200%); it never changes
  display settings.
- High-contrast themes detected via `SPI_GETHIGHCONTRAST` (re-checked on
  theme change) and rendered entirely in system colors; rounded geometry is
  dropped so nothing depends on subtle shading.
- No meaning carried by color alone (text badges), no timing-dependent
  interactions, no animation to trigger vestibular issues.

Known gaps (honest list): there is no custom UI Automation provider, so
screen readers see listbox text and selection events but not badge semantics
or the footer status as a live region; result-count changes are not
announced; the UI is English-only; placeholder text in the input is a
separate static control, not `cue banner` text.
