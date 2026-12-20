# Updater pointer swap

`updater-swap` is a focused Windows backend for replacing an updater's small `current.json` activation pointer. It is independent of the updater core so it can be reviewed and tested before integration.

## Replacement sequence

1. Reject empty paths and paths containing embedded NUL bytes before any Win32 call, preventing wide-string truncation.
2. Call `ReplaceFileW(target, replacement, null, REPLACEFILE_WRITE_THROUGH, null, null)`.
3. Retry `ERROR_SHARING_VIOLATION` and `ERROR_LOCK_VIOLATION` up to three total attempts, sleeping 50 ms and then 100 ms. Other errors return immediately. Custom retry policies are clamped to 1–8 attempts.
4. Only when `ReplaceFileW` returns `ERROR_FILE_NOT_FOUND`, call `MoveFileExW(replacement, target, MOVEFILE_WRITE_THROUGH)` to support initial pointer creation. It deliberately omits `MOVEFILE_REPLACE_EXISTING`.
5. If the move reports `ERROR_ALREADY_EXISTS`, another creator won the race. Retry the complete operation so `ReplaceFileW` handles the now-existing target instead of overwriting it through the move fallback.

`ERROR_LOCK_VIOLATION` is reported as a possible antivirus or indexer lock, not proof of which program holds the file. `ERROR_ACCESS_DENIED` is not retried and never triggers elevation, ownership changes, exclusions, or security-setting changes. The backend has no API for disabling Defender, SmartScreen, Windows Update, or application control.

`ReplaceApi` and `Sleeper` are injectable. Tests use fake Win32 results and a fake sleeper, so sharing violations, antivirus-style locks, retry limits, write-through flags, and creation races run deterministically on Linux as well as compiling for MSVC.

## Integration contract

The replacement and target must be files on the same volume. The caller must sync the temporary pointer before calling `replace`, keep the old release directory intact, and inspect the active release after every successful replacement. A successful API call is not proof that the selected release is valid. After an error, inspect before choosing rollback rather than assuming that the pointer is unchanged.

The backend does not provide directory transactions, payload verification, rollback policy, or startup recovery. The updater core remains responsible for those operations and for reporting a verified active version.

## Verification

```sh
cargo test --manifest-path apps/updater/swap/Cargo.toml
cargo clippy --manifest-path apps/updater/swap/Cargo.toml --all-targets -- -D warnings
cargo check --manifest-path apps/updater/swap/Cargo.toml --target x86_64-pc-windows-msvc --all-targets
cargo clippy --manifest-path apps/updater/swap/Cargo.toml --target x86_64-pc-windows-msvc --all-targets -- -D warnings
```

The pull-request workflow defines these checks on `ubuntu-latest` with Rust 1.85.0 and the MSVC target, so CI does not require a Windows host. Fake tests do not replace physical Windows 11 tests with real antivirus, Search Indexer, open-file handles, ACLs, and power-loss recovery.
