# Workspaces window

A normal-user Win32 window over `workspaces-core`. It uses `design_tokens::ui` for themes, metrics, cards, buttons and the Workspaces logo.

Setups are individual TOML files in `%LOCALAPPDATA%\LyfeOS\Workspaces`. Click a card or select it and press Enter to apply it. Arrow keys only change the selection. The editor supports create, rename, TOML edits, delete and replacing the selected setup with the current window arrangement, excluding the Workspaces window itself. Apply and undo results list every skipped or failed window. [Offscreen preview, not a Windows runtime capture](../../../docs/workspaces/window-preview.svg).

The window does not register hotkeys, auto-apply on monitor changes, elevate, inject code, install hooks or keep a background process running.

## Checks

```sh
cargo test --manifest-path apps/workspaces/app/Cargo.toml
cargo check --manifest-path apps/workspaces/app/Cargo.toml --target x86_64-pc-windows-msvc --all-targets
```

The app is included in `scripts/build-pack.ps1` as the `workspaces` Setup component. Installation and removal use the existing per-user Setup flow; no administrator rights are needed.

## Verification limits

Linux tests exercise the file store and the real apply/capture/undo engine through `FakeDesktop`. The Windows target is compile-checked. The window, real monitor/window movement, Narrator, keyboard interaction, high contrast, 100/200% DPI, Setup installation and physical multi-monitor/game behavior have not been run on Windows.
