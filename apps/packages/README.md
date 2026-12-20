# Packages

First Rust slice for the Packages app, following the draft specification in `heylyfe/LyfeOS` PR #21. The crate is standalone under `apps/packages` and uses only the Rust standard library. Its licence is MIT OR Apache-2.0; licence texts are included beside this README.

## Safety boundary

- `SourceAdapter` defines list, search, show, install, and uninstall operations. `FakeSource` implements the same contract without executing processes.
- `WingetAdapter` invokes `winget` directly with structured arguments. It never invokes a shell, a manifest path, an installer URL, or an arbitrary command from package metadata.
- Install and uninstall require `ConsentDecision::Approved` containing the exact `ConsentPrompt` for the current operation. Denial, a changed version, changed dependencies, or other prompt mismatches stop before the command runner is called.
- Consent prompts carry package ID, name, publisher, source, exact version, dependencies, installer type and hash, sizes, and elevation metadata. Unknown size or elevation metadata requires separate acknowledgement. Decimal thresholds are 500,000,000 bytes downloaded and 1,000,000,000 bytes installed.
- Commands use exact package ID and version. They do not pass `--silent`, `--force`, agreement-acceptance flags, `--manifest`, or `--override`. `--disable-interactivity` prevents WinGet prompts from being auto-answered; required agreements can therefore fail rather than being silently accepted.
- `ReportedSuccess` means WinGet printed its success marker. It is not independent verification of installed state. A successful process exit without that marker is `Unknown`.
- The adapter does not re-resolve source metadata after consent. Callers must refresh `show` and issue a new prompt if package details may have changed; exact ID and version arguments limit execution to the approved version.

An empty dependency list means that no dependency data was parsed. Callers must present it as **Not reported**, not as proof that a package has no dependencies.

## Local version pins

`PinStore` persists source-scoped package IDs, exact versions, and optional reasons in a versioned local file. `update_allowed` applies the Packages-local hold only when the current version matches the pin. These pins do not control WinGet run elsewhere, Microsoft Store, vendor updaters, or Windows Update. The first slice stores and evaluates pins but does not yet execute updates.

The store rejects malformed data and rolls back in-memory changes if a save fails. It does not coordinate concurrent writers or provide atomic replacement; those are later hardening items.

## Parsing and test limits

- The parser accepts English WinGet text tables and show sections. Missing, ambiguous, localized, or unsupported formats return errors rather than guessed package identities.
- Table parsing aligns values to header regions, including blank `Version` and `Available` cells. Overflowed, duplicated, misaligned, or otherwise ambiguous rows are rejected.
- `show` dependencies are direct source-reported dependencies, not a complete transitive graph.
- Recorded fixture provenance and normalization notes are in `tests/fixtures/README.md`. Synthetic dependency data is identified separately in the test.
- Linux tests use fake sources and a recording command runner. They do not execute WinGet or prove Windows installer, UAC, signature, or reboot behaviour.

## Checks

Run from the repository root:

```sh
CARGO_TARGET_DIR=/tmp/lyfeos-packages-target cargo test --manifest-path apps/packages/Cargo.toml
CARGO_TARGET_DIR=/tmp/lyfeos-packages-target cargo clippy --manifest-path apps/packages/Cargo.toml --all-targets -- -D warnings
CARGO_TARGET_DIR=/tmp/lyfeos-packages-target cargo check --manifest-path apps/packages/Cargo.toml --target x86_64-pc-windows-msvc --all-targets
cargo fmt --manifest-path apps/packages/Cargo.toml -- --check
```

The MSVC command is a compile-check only; it does not link or run Windows binaries.
