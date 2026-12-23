# Settings

Rust crate for typed app settings, schema validation, explicit safety policy, persistence, actual-result reports, and reversible history. See [the specification](../../docs/settings/SPEC.md) for provider defaults, migration, Windows safety rules, and the later Control Centre boundary.

`register_providers` adds:

- Theme: light, dark, high-contrast, and system, derived from `design-tokens`; system falls back to light.
- Reduced motion: an app override ORed with the OS preference.
- Clipboard: retention, sensitive filtering, hotkey, and excluded apps using the shared `clipboard-config` types and defaults.
- Echo: `echo.drive_enabled` defaults to `false` and still requires explicit session consent before Drive can start. `echo.voice_drive` defaults to `false` and lets tasks spoken with the talk key use Drive. `echo.engine`, `echo.engine_url`, `echo.model`, `echo.big_engine` (default `off`), `echo.big_url`, `echo.big_model` and `echo.words` choose the engine, models and vocabulary. `echo.cloud_sees_screen` defaults to `false` and lets a cloud engine see the screen. `echo.show_outline` and `echo.show_pill` default to `true` and independently control the acting indicator.
- JARVIS pill: on/off, show over full screen, and reduced motion as validated per-user booleans.
- JARVIS host: normalized `jarvis.host.push_to_talk_hotkey`, default `Ctrl+Alt+J`, with modifier/key validation. The host checks Clipboard, Search, Screenshot, and OS registration conflicts before live startup.
- Updater: stable/beta/pinned channel, pinned version, and opt-in automatic updates.
- Screenshot: hotkey, mode, save folder, auto-save, sound, notification, annotation, and Notepad vault using the shared `screenshot-config` types and defaults.

Hosts can register additional providers with both the registry and `PerUserConfigBackend::register_provider` before opening the store; Screenshot uses this for Notifications. Unknown keys remain rejected.

`PerUserConfigBackend` stores only LyfeOS's own versioned JSON values. Windows defaults to `%LOCALAPPDATA%\LyfeOS\Settings\config.json`; tests use explicit temporary paths. It rejects privileged requests and contains no registry or system-settings API. Version-1 flat prototype files migrate to namespaced version 2 on first access; invalid and future versions fail without rewriting.

The crate is MIT-licensed. Serde/JSON dependencies and their licenses are recorded in [DEPENDENCIES.md](DEPENDENCIES.md), with pinned draft-source decisions in [PROVENANCE.md](PROVENANCE.md). The internal design-token snapshot still needs an explicit license before external redistribution.

## Verification

From the repository root:

```text
cargo test --manifest-path apps/settings/Cargo.toml
cargo clippy --manifest-path apps/settings/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path crates/clipboard-config/Cargo.toml
cargo test --manifest-path crates/screenshot-config/Cargo.toml
cargo test --manifest-path crates/design-tokens/Cargo.toml
cargo check --manifest-path apps/settings/Cargo.toml --target x86_64-pc-windows-msvc --all-targets
```

Linux tests use fake and real temporary-file backends; the suite has **47 passing tests** (2 unit, 13 provider, 4 Screenshot, 23 store/persistence, and 5 with two apps at once). The MSVC command compile-checks the library and tests; it does not run Windows integration tests. Nothing in the new hotkey tests registers a global shortcut.

## The Settings window

`app/` builds `settings.exe`: one search box over every LyfeOS setting and the Windows settings pages (the `ms-settings:` addresses Microsoft documents), and a list of what changed with undo. LyfeOS settings change here; a Windows page only opens in Windows Settings. Changes made by other LyfeOS apps are listed when Settings opens; changes made in Windows Settings are not. It is a separate crate because it also shows the notification settings, whose crate depends on this one. Nothing here has run on Windows.
