
Optional, per-user, search-first launcher for Windows 11. It sits on top of the Windows shell; it does not replace Explorer, Start, or the taskbar and needs no administrator rights.

**Status: 18 headless integration tests pass on Linux. The Win32 overlay and Windows adapters are MSVC-compile-checked only. Nothing has run on Windows.**

- `Ctrl+Space` opens or hides the window by default; the hotkey is configurable in `%APPDATA%\LyfeOS\Launcher\config.json`.
- Empty query: recent items first, then a start-menu-style app grid.
- Typed query: fuzzy apps, Setup-installed LyfeOS apps, files, Workspaces, and JARVIS entry points.
- Quick actions: inline Daily calculator answers (`2+2`, `calc ...`, `sci ...`), `timer 10m [label]`, `note <text>`, exact `shot` to open Screenshot without capturing, and `ask JARVIS: <prompt>` with Core Yes/No confirmation.
- Timers require Setup Daily and a closed Daily window before the write, then open Daily. Daily must remain running for its timers to fire. Notes use Daily's sticky-note storage.
- JARVIS write/launch permissions and allowed roots default to off/empty. No model provider, voice/live mode, persistent memory, or Full Access is enabled.
- Enter opens the selection, Esc hides and restores the previous window, Tab switches between search and results, and Ctrl+Q or Alt+F4 exits and unregisters the hotkey.
- Recent items are bounded, local, and record only successful ordinary path activations. Quick-action prompts, note text, timer labels, and JARVIS turns are never added to recents. `launcher.exe --clear-recents` clears them.
- No autostart, service, Launcher registry write, cloud fallback, telemetry, Python, background index, shell replacement, or binary assets. Icons are generated from original geometric designs.

The headless core is generic over `SearchProvider` and `ActionBackend`. The existing Search crate is used only by the Windows `SearchServiceAdapter`; Setup's public `setup_launcher::resolve` validates active releases while activation keeps the stable per-app `launch.exe` path. Daily and JARVIS operations use their existing public APIs; Explorer, Search, and Storage are not edited.

See [DESIGN.md](../../docs/launcher/DESIGN.md), [OWNER-TEST.md](../../docs/launcher/OWNER-TEST.md), and [SBOM.md](SBOM.md).

## Checks

From the repository root, with the Launcher package as the formatting scope:

```sh
rustfmt --edition 2021 --check apps/launcher/src/*.rs apps/launcher/tests/*.rs
CARGO_TARGET_DIR=/tmp/lyfeos-launcher-target cargo test --locked --no-default-features --manifest-path apps/launcher/Cargo.toml
CARGO_TARGET_DIR=/tmp/lyfeos-launcher-target cargo clippy --locked --no-default-features --manifest-path apps/launcher/Cargo.toml --all-targets -- -D warnings
CARGO_TARGET_DIR=/tmp/lyfeos-launcher-target cargo check --locked --manifest-path apps/launcher/Cargo.toml --all-targets --target x86_64-pc-windows-msvc
CARGO_TARGET_DIR=/tmp/lyfeos-launcher-target cargo clippy --locked --manifest-path apps/launcher/Cargo.toml --all-targets --target x86_64-pc-windows-msvc -- -D warnings
```

The Windows-target commands are compile/lint checks only. They do not link or run a Windows binary.
