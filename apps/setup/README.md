# Setup core (P5)

Rust library for modular per-user install and uninstall of LyfeOS apps, with optional, reversible shell integration. Design: [docs/setup/DESIGN.md](../../docs/setup/DESIGN.md). Owner test: [docs/setup/OWNER-TEST.md](../../docs/setup/OWNER-TEST.md).

- `Setup::load_catalogue` reads `catalogue.json` from the signed `setup` release in an offline bundle.
- `plan_install`, `plan_features`, `plan_uninstall` are dry runs: they return a `Plan` (every file, registry value and shortcut, plus disk space) and write nothing.
- `apply(plan, plan.hash())` needs the hash of that exact plan. Each change is journalled before it happens, re-read afterwards, and a failed install is rolled back completely.
- `recover` rolls back interrupted installs and finishes interrupted removals after a crash or power loss.
- `verify`, `plan_repair`, `check` (report-only) and `clean` (confirmed) find and fix damage and leftovers; `kept_files` previews what an uninstall keeps.
- `apply_with` reports progress and can cancel an install (full rollback).
- `cli/` builds `setup.exe`, the front end (picker, review, progress, uninstall, repair, check); `pack/` builds the one-folder pack ([docs/setup/PACK.md](../../docs/setup/PACK.md)).
- `launcher/` builds `launch.exe`, the stable per-app entry point that starts whichever release the Updater marked active, so shortcuts survive updates.
- `FakeHost` is an in-memory machine with failure injection; `SystemHost` (Windows) uses std file APIs, HKCU only, and `IShellLinkW`.

Signatures, payload hashes and the install layout come from `apps/updater` through its public API (`src/releases.rs`); Setup does not check signatures itself and does not modify the Updater.

## Verification

```text
cargo test --manifest-path apps/setup/Cargo.toml
cargo test --manifest-path apps/setup/launcher/Cargo.toml
cargo test --manifest-path apps/setup/cli/Cargo.toml
cargo test --manifest-path apps/setup/pack/Cargo.toml
cargo clippy --manifest-path apps/setup/Cargo.toml --all-targets -- -D warnings
cargo clippy --manifest-path apps/setup/Cargo.toml --all-targets --target x86_64-pc-windows-msvc -- -D warnings
```
