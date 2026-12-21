# Launcher

Optional, per-user, search-first launcher for Windows 11. It sits on top of the Windows shell; it does not replace Explorer, Start, or the taskbar and needs no administrator rights.

**Status: headless Linux tests pass. The Win32 overlay, Search adapter, and Daily adapter are MSVC-compile-checked only. Nothing has run on Windows.**

- `Ctrl+Space` opens or hides the window by default; the hotkey is configurable in `%APPDATA%\LyfeOS\Launcher\config.json`.
- Empty query: today's Daily events and alarms, recent items, then a start-menu-style app grid.
- Typed query: ranked today items, fuzzy apps, Setup-installed LyfeOS apps, files, Workspaces, and JARVIS entry points.
- Enter opens the selection, Esc hides and restores the previous window, Tab switches between search and results, and Ctrl+Q or Alt+F4 exits and unregisters the hotkey.
- Recent items are bounded, local, and record only successful `ShellExecuteW` calls. `launcher.exe --clear-recents` clears them.
- No autostart, service, registry write, cloud, telemetry, Python, background index, shell replacement, or binary assets. Icons are generated from original geometric designs.

The headless core is generic over `SearchProvider` and the optional `TodayProvider` trait. The existing Search crate is used only by the Windows `SearchServiceAdapter`. The default `daily-adapter` feature reads Daily's local event/alarm data without delivering reminders; disabling default features removes that integration. Activating a today item opens Daily's stable Setup `launch.exe` with no arguments. Setup's public `setup_launcher::resolve` validates active releases while activation keeps the stable per-app `launch.exe` path.

See [DESIGN.md](../../docs/launcher/DESIGN.md), [OWNER-TEST.md](../../docs/launcher/OWNER-TEST.md), and [SBOM.md](SBOM.md).

## Checks

From the repository root, with the Launcher package as the formatting scope:

```sh
rustfmt --edition 2021 --check apps/launcher/src/*.rs apps/launcher/tests/*.rs
CARGO_TARGET_DIR=/tmp/lyfeos-launcher-target cargo test --locked --manifest-path apps/launcher/Cargo.toml
CARGO_TARGET_DIR=/tmp/lyfeos-launcher-target cargo clippy --locked --manifest-path apps/launcher/Cargo.toml --all-targets -- -D warnings
CARGO_TARGET_DIR=/tmp/lyfeos-launcher-target cargo check --locked --manifest-path apps/launcher/Cargo.toml --all-targets --target x86_64-pc-windows-msvc
CARGO_TARGET_DIR=/tmp/lyfeos-launcher-target cargo check --locked --manifest-path apps/launcher/Cargo.toml --no-default-features
CARGO_TARGET_DIR=/tmp/lyfeos-launcher-target cargo check --locked --manifest-path apps/launcher/Cargo.toml --no-default-features --target x86_64-pc-windows-msvc
```

The last command is a compile check only. It does not link or run a Windows binary.
