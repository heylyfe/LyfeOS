# Launcher

Optional, per-user, search-first launcher for Windows 11. It sits on top of the Windows shell; it does not replace Explorer, Start, or the taskbar and needs no administrator rights.

**Status: headless Linux tests pass. The Win32 overlay, Search adapter, shared today adapter, and Windows action adapters are MSVC-compile-checked only. Nothing has run on Windows.**

- `Ctrl+Space` opens or hides the window by default; change it in Settings, **Shortcuts**. A `hotkey` in `%APPDATA%\LyfeOS\Launcher\config.json` still counts until then.
- If another program such as Helper already has that hotkey, Launcher opens its window instead of waiting hidden.
- Empty query: a row of big logos, recent items first and then all apps, seven at a time. The next event or alarm of today is in the search bar.
- Typed query: ranked today items, fuzzy apps, Setup-installed LyfeOS apps, files, Workspaces, and JARVIS entry points.
- Quick actions: inline Calculator answers (`2+2`, `3,5*2`, `calc ...`, `sci ...`; Enter copies the answer), unit conversions (`5 km in mi`), `timer 10m [label]`, `note <text>`, `dentist Tuesday 3pm` to add a calendar event (listed first when it names both a day and a time, last otherwise; `event <text>` always first), exact `shot` to open Screenshot without capturing, and `ask JARVIS: <prompt>` with Core Yes/No confirmation. Quick actions take precedence over normal and today results; `note <text>` comes first and leaves the other results below it.
- Files are searched once the typing pauses, so letters never wait for the disk.
- Open windows are in the results: type part of a title or app name and press Enter to switch to it. Windows on another virtual desktop are not listed.
- Window and sound actions, always first: `close notepad`, `minimize chrome`, `mute discord`, `unmute discord` (also `fermer`, `réduire`, `muet`). Close is the normal close button, so the app still asks about unsaved work. Mute changes that app in the Windows volume mixer, on every output.
- Timers require Setup Clock, and open it. Clock may already be open: each app reads the saved timers again before it changes them. Notes use the existing shared sticky-note storage and return an inline filename without requiring Setup Notes.
- Today events open Setup Calendar; today alarms open Setup Clock. Missing apps are omitted independently. Launcher delivers no reminders.
- JARVIS write/launch permissions and allowed roots default to off/empty. No model provider, voice/live mode, persistent memory, or Full Access is enabled.
- Enter opens the selection, Esc hides and restores the previous window, the arrow keys move between logos and results, the mouse wheel shows the next ones, Tab switches between search and results, and Ctrl+Q or Alt+F4 exits and unregisters the hotkey.
- Recent items are bounded, local, and record only successful ordinary path activations. Quick-action prompts, note text, timer labels, and JARVIS turns are never added to recents. `launcher.exe --clear-recents` clears them.
- No autostart, service, Launcher registry write, cloud fallback, telemetry, Python, background index, shell replacement, or binary assets. LyfeOS apps show their own logos; other apps and files show the icon that Windows has for them. The window is a floating search bar with a panel below it. When you type, the panel shows the best match in large and the other results small below it, four at a time.

The headless core is generic over `SearchProvider`, `ActionBackend`, and the optional `TodayProvider` trait. Shared calculator/clock/note/calendar logic comes from `daily-core`; the default `daily-adapter` feature gates only today results, not the quick actions. Setup's public `setup_launcher::resolve` validates active releases while activation keeps each stable per-app `launch.exe` path. Explorer, Search, and Storage are not edited.

See [DESIGN.md](../../docs/launcher/DESIGN.md), [OWNER-TEST.md](../../docs/launcher/OWNER-TEST.md), and [SBOM.md](SBOM.md).

## Checks

```sh
rustfmt --edition 2021 --check apps/launcher/src/*.rs apps/launcher/tests/*.rs
CARGO_TARGET_DIR=/tmp/lyfeos-launcher-target cargo test --locked --manifest-path apps/launcher/Cargo.toml
CARGO_TARGET_DIR=/tmp/lyfeos-launcher-target cargo clippy --locked --manifest-path apps/launcher/Cargo.toml --all-targets -- -D warnings
CARGO_TARGET_DIR=/tmp/lyfeos-launcher-target cargo check --locked --manifest-path apps/launcher/Cargo.toml --all-targets --target x86_64-pc-windows-msvc
CARGO_TARGET_DIR=/tmp/lyfeos-launcher-target cargo check --locked --manifest-path apps/launcher/Cargo.toml --no-default-features
CARGO_TARGET_DIR=/tmp/lyfeos-launcher-target cargo check --locked --manifest-path apps/launcher/Cargo.toml --no-default-features --target x86_64-pc-windows-msvc
```

The Windows-target commands are compile/lint checks only. They do not link or run a Windows binary.
