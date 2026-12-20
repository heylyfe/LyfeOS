# Recovery core (P4)

Rust library for verified repair and rollback in LyfeOS. Design: [docs/recovery/DESIGN.md](../../docs/recovery/DESIGN.md).

- `Recovery::scan` checks integrity (invalid or drifted settings, settings changes the system did not take, active releases that fail verification, retained releases with bad signatures, interrupted or corrupt journal entries). Read-only.
- `Recovery::plan` turns requests (revert a change, re-apply a recorded value, reset to default, roll back a release, repair a broken release) into an immutable plan with a SHA-256 fingerprint. Read-only.
- `Recovery::execute` needs a `Confirmation` for that exact plan (plus privilege consent where a step needs it), re-checks every precondition, then acts step by step and judges each step only by a fresh read of the real state.
- `Recovery::verify_interrupted` re-reads steps that a crash left unfinished.

It integrates with `apps/settings` and `apps/updater` through the adapters in `src/adapters/` (cargo features `settings` and `updater`, on by default), using only their public APIs. It never deletes anything and has no Windows-only code.

## Verification

```text
cargo test --manifest-path apps/recovery/Cargo.toml
cargo clippy --manifest-path apps/recovery/Cargo.toml --all-targets -- -D warnings
cargo check --manifest-path apps/recovery/Cargo.toml --target x86_64-pc-windows-msvc --all-targets
cargo test --manifest-path apps/recovery/Cargo.toml --no-default-features
```

Tests run on Linux with fakes and against the real Settings and Updater crates. The MSVC command is a compile-check only. Dependencies and licences: [DEPENDENCIES.md](DEPENDENCIES.md).
