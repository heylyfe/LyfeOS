# Explorer

Standalone Explorer prototype for LyfeOS (P0/P1 transition). Win32/GDI, no external crates beyond the local storage engine.

## Build and run

```powershell
$env:CARGO_TARGET_DIR = 'D:\LyfeOS\build\cargo-target'
cargo build --release --manifest-path D:\LyfeOS\private\LyfeOS\apps\explorer\Cargo.toml
D:\LyfeOS\build\cargo-target\release\lyfe-explorer.exe "C:\Program Files"
```

Optional environment:

- `LYFE_STORAGE_SNAPSHOT` — a `lyfe-storage` snapshot for instant folder sizes.
- `LYFE_EXPLORER_STATE` — where tabs, bookmarks and per-folder preferences are saved.

## Features

Tabs, dual panes with a single-pane toggle, back/forward/up and address navigation, breadcrumbs, a sidebar with favourites and drive usage bars, a details list with Name / Date modified / Type / Size, date grouping (Today … Older), sorting and filtering, multiselect (Ctrl/Shift), list and treemap modes, text preview, light, dark and high-contrast themes, cached folder sizes, and safe file operations (new folder, Recycle Bin delete, copy/move between panes) with collision warnings.

## Right-click menu

Cut, Copy, Rename and Delete sit in a row on top, then the other commands with their shortcuts. Holding Shift turns Delete into a permanent delete. **More options** opens the Windows shell menu for the selection, so installed shell extensions keep working. The menu takes arrows, Tab, Home/End, Enter, Esc and underlined access letters, and each entry is named for screen readers.

## Checking the look without opening a window

```powershell
lyfe-explorer.exe <folder> --no-session --render out.bmp [--dark | --high-contrast] [--dpi 144] [--size 800x560]
    [--menu file|folder|background] [--submenu "Sort by"] [--shift] [--hot N]
```

`cargo test --locked live_popup -- --ignored` runs the real popup on a private desktop that is never shown.

## Shortcuts

| Keys | Action |
|---|---|
| Ctrl+T / Ctrl+W | New / close tab |
| Tab | Switch active pane |
| Ctrl+L / Ctrl+F | Focus address / filter |
| Ctrl+A | Select all |
| Shift+Up/Down | Extend selection |
| Alt+Left/Right | Back / forward |
| Backspace | Up one folder |
| F3 / F4 | Toggle preview / list-treemap |
| F5 / F6 | Copy / move to other pane |
| F7 / Delete | New folder / Recycle selected |
| Enter | Open the focused file or folder |
| Alt+Enter | Properties |
| Ctrl+Shift+C | Copy path |
| Shift+Delete | Delete permanently |
| Menu key / Shift+F10 | Right-click menu |

## Scope

No shell replacement, no registry writes, no elevation, no services. The optional administrator storage mode is documented but not implemented. The UI is a prototype for design review, not the final stack.
