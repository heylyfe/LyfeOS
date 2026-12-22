# Packages

Rust core slices for the Packages app, following the draft specification in `heylyfe/LyfeOS` PR #21 and the performance evidence in [the research document](../../docs/packages/RESEARCH.md). The core crate is standalone under `apps/packages` and uses only the Rust standard library. Its licence is MIT OR Apache-2.0; licence texts are included beside this README.

## The window: a my PC file

`apps/packages/app` builds `packages.exe`. It needs WinGet (App Installer) and does three things:

1. **Save this PC** writes one `.json` file with the apps WinGet can reinstall, plus the names of the apps it found but cannot match. Those need reinstalling by hand.
2. **Open a saved file** (or drop it on the window) shows, for each app in it, whether it is missing, needs reinstalling by hand, or is already on this PC.
3. **Install missing** asks once, then runs `winget import` in WinGet's own window for the missing apps only. Questions about licence terms stay there; nothing is accepted ahead. Afterwards the list is read again, so it shows what really got installed.

The file is a normal WinGet export (`winget import` reads it too) with one extra key, `LyfeOS.ReinstallByHand`. Versions are not saved, so a fresh PC gets the newest ones. Only names, versions, channel and scope are handed to WinGet: installer arguments in a file are ignored. If the Store's terms were never accepted in WinGet, Store apps are listed as by hand.

The app crate uses `serde_json` (MIT OR Apache-2.0); the core below stays on the standard library. Tried in Wine with a stand-in for WinGet, never with the real one and never on Windows.

## Safety boundary

- `SourceAdapter` defines list, search, show, install, and uninstall operations. `FakeSource` implements the same contract without executing processes.
- `WingetAdapter` invokes `winget` directly with structured arguments. It never invokes a shell, a manifest path, an installer URL, or an arbitrary command from package metadata.
- Install and uninstall require `ConsentDecision::Approved` containing the exact `ConsentPrompt` for the current operation. Denial, a changed version, changed dependencies, or other prompt mismatches stop before the command runner is called.
- Consent prompts carry package ID, name, publisher, source, exact version, dependencies, installer type and hash, sizes, and elevation metadata. Unknown size or elevation metadata requires separate acknowledgement. Decimal thresholds are 500,000,000 bytes downloaded and 1,000,000,000 bytes installed.
- Commands use exact package ID and version. They do not pass `--silent`, `--force`, agreement-acceptance flags, `--manifest`, or `--override`. `--disable-interactivity` prevents WinGet prompts from being auto-answered; required agreements can therefore fail rather than being silently accepted.
- `ReportedSuccess` means WinGet printed its success marker. It is not independent verification of installed state. A successful process exit without that marker is `Unknown`.
- The adapter does not re-resolve source metadata after consent. Callers must refresh `show` and issue a new prompt if package details may have changed; exact ID and version arguments limit execution to the approved version.

An empty dependency list means that no dependency data was parsed. Callers must present it as **Not reported**, not as proof that a package has no dependencies.

## Refresh cache and read control

- `CachedSource` wraps any `SourceAdapter` with an in-memory, exact-key cache. Defaults are five minutes fresh, one list snapshot, and 64 LRU entries per search/show cache. `CacheStatus` distinguishes `Fresh`, `Refreshed`, `StaleFallback`, and `Error`.
- Only command, I/O, timeout, and availability failures can use stale fallback. Cancellation, parse errors, invalid input, consent errors, and package-not-found results remain errors.
- `refresh_stale` skips fresh entries and returns refreshed, already-fresh, and failed-key counts. Its `CallControl` supplies an overall budget, checked before and after every key; the default research budget is 60 seconds. This is cooperative and does not interrupt an arbitrary adapter implementation.
- Install and uninstall pass through the original consent decision unchanged. Every returned operation report invalidates affected inventory entries, including failure and unknown reports; errors before execution leave the cache intact.
- Stale details must not be used for a new consent prompt. Refresh `show` first. The cache is in memory and has one `&mut self` owner; persistent cross-process caching and automatic background refresh are not included.
- WinGet list/search/show default to a 30-second `CallControl`. `SystemCommandRunner` drains stdout and stderr concurrently, then kills and waits the direct read child on timeout or cancellation. Install/uninstall pass `None` and are not killed by this layer.
- Process control targets the direct child, not an arbitrary descendant tree. WinGet process-tree cleanup and real installer behaviour still require owner-PC validation.

## Update checks and dry-run planning

- `check_updates` reads list and details through `CachedSource` and returns current/available versions, source, publisher, pin status, cache status, and full details for consent. Already-current packages are omitted.
- Risk scores are deterministic: pinned 100, numeric major-version increase 40, unknown publisher 20, and unknown current version 10. Higher scores sort first, with source, package ID, and available version as tie-breakers. Non-numeric versions are not guessed to be major updates.
- Dry-run plans skip stale/error cache results, pins that block the current version, and unknown current versions. Major-version and unknown-publisher candidates remain plannable with their flags visible.
- `UpdateCommandPlanner` keeps command construction source-specific. WinGet plans use structured `winget upgrade --id … --exact --version … --source winget --disable-interactivity` arguments; fake commands exist only for tests. No silent, force, or agreement-acceptance flags are added.
- `CommandPlan` stores the authoritative program and argument array. `render()` is display-only and is never parsed back into a command.
- `authorize_batch_update` requires one decision keyed by `source/package-id` for every planned package and rejects missing, extra, denied, or mismatched decisions. It verifies the exact `Update` consent prompt and rechecks pins before returning approved command data. It never executes a command.

## Local version pins

`PinStore` persists source-scoped package IDs, exact versions, and optional reasons in a versioned local file. `update_allowed` applies the Packages-local hold only when the current version matches the pin. These pins do not control WinGet run elsewhere, Microsoft Store, vendor updaters, or Windows Update. Update execution is not included; checking and dry-run planning do not change installed state.

The store rejects malformed data and rolls back in-memory changes if a save fails. It does not coordinate concurrent writers or provide atomic replacement; those are later hardening items.

## Parsing and test limits

- The parser accepts English WinGet text tables and show sections. Missing, ambiguous, localized, or unsupported formats return errors rather than guessed package identities.
- Table parsing aligns values to header regions, including blank `Version` and `Available` cells. Overflowed, duplicated, misaligned, or otherwise ambiguous rows are rejected.
- `show` dependencies are direct source-reported dependencies, not a complete transitive graph.
- Recorded fixture provenance and normalization notes are in `tests/fixtures/README.md`. Synthetic dependency data is identified separately in the test.
- Linux tests use fake sources, a recording command runner, and controlled child processes. They do not execute WinGet or prove Windows installer, UAC, signature, process-tree, or reboot behaviour.

## Checks

Run from the repository root:

```sh
CARGO_TARGET_DIR=/tmp/lyfeos-packages-target cargo test --manifest-path apps/packages/Cargo.toml
CARGO_TARGET_DIR=/tmp/lyfeos-packages-target cargo test --manifest-path apps/packages/app/Cargo.toml
CARGO_TARGET_DIR=/tmp/lyfeos-packages-target cargo clippy --manifest-path apps/packages/Cargo.toml --all-targets -- -D warnings
CARGO_TARGET_DIR=/tmp/lyfeos-packages-target cargo check --manifest-path apps/packages/Cargo.toml --target x86_64-pc-windows-msvc --all-targets
cargo fmt --manifest-path apps/packages/Cargo.toml -- --check
```

The MSVC command is a compile-check only; it does not link or run Windows binaries.
