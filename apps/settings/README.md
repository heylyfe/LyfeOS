# Settings core

Std-only Rust crate for typed app settings, schema validation, explicit safety policy, persistence, actual-result reports, and reversible history. See [the specification](../../docs/settings/SPEC.md) for the apply sequence, Windows safety rules, and the later Control Centre app boundary.

The crate is MIT-licensed, uses no third-party dependencies, and contains no registry or Windows security backend. `SettingsProvider` is the registration boundary for apps. `SettingsBackend` is the only system mutation boundary; protected, unsupported, registry, mismatched, and unconsented privileged operations are rejected by `SettingsStore` before backend access.

## Verification

From the repository root:

```text
cargo test --manifest-path apps/settings/Cargo.toml
cargo clippy --manifest-path apps/settings/Cargo.toml --all-targets -- -D warnings
cargo check --manifest-path apps/settings/Cargo.toml --target x86_64-pc-windows-msvc --all-targets
```

The integration tests use a fake backend on Linux. The MSVC command compile-checks the library and tests; it does not run Windows integration tests.
