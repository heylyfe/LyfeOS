# Clipboard specification

## Status and scope

P2 standalone prototype requested for `apps/clipboard`. This change implements a clean-room Rust crate and headless CLI; it does not integrate with the OS shell, install a service, change clipboard policy, or modify Windows settings.

### Goals

- Store bounded local text clipboard history.
- Exclude common password-manager exports, credential/token-like content, and excluded source applications.
- Support count, age, entry-size, and total-size retention plus manual clear.
- Offer optional authenticated encryption at rest.
- Keep policy and storage testable without Windows or a clipboard device.
- Isolate Win32 clipboard calls behind a trait and compile-check the MSVC target.
- Make no network requests and require no resident process.

### Non-goals

- Images, files, rich text, clipboard monitoring, hotkeys, sync, cloud backup, or a GUI.
- Password-manager functionality or credential collection.
- Guaranteed detection of every possible secret.
- Secure deletion guarantees for SSDs, memory, crash dumps, or backups.
- Shell integration, startup registration, elevation, or system optimization.

### Differentiators

The crate is intentionally small and local-only, with sensitive-data policy in the capture path rather than after persistence. It combines per-process exclusions with content filtering, bounded retention, explicit reveal/copy operations, optional passphrase encryption, and a headless testable core. No candidate upstream code was copied or rebranded.

## Architecture

- `src/history.rs`: entries, capture decisions, deduplication, app normalization, retention, clear, and redacted debug output.
- `src/sensitivity.rs`: password-manager format recognition and credential/token heuristics.
- `src/storage.rs`: versioned JSON persistence, atomic replacement, optional Argon2id/XChaCha20-Poly1305 encryption, and clear.
- `src/platform/mod.rs`: `ClipboardBackend` trait and unsupported-platform implementation.
- `src/platform/windows.rs`: bounded Win32 UTF-16 read/write, retrying clipboard open, and clipboard-owner process lookup.
- `src/main.rs`: on-demand CLI, interactive passphrase handling, metadata listing, explicit reveal/copy, exclusion management, encryption, and clear.
- `tests/`: core policy, fake-backend, storage, encryption, tamper, permissions, and CLI coverage.

The core accepts timestamps and text from callers, so Linux tests do not access a real clipboard or wall clock. Production CLI supplies the current Unix timestamp in milliseconds.

## Defaults and decisions

- Text-only, on-demand capture avoids a persistent monitor and excludes unrelated clipboard formats.
- Defaults are 100 entries, 30 days, 64 KiB per entry, and 1 MiB total UTF-8 text.
- Exact duplicates are suppressed without changing the original timestamp or source.
- Newest entries are retained first when count or byte limits require eviction.
- Future timestamps caused by clock skew remain until their timestamp plus the retention age.
- Sensitive filtering and default password-manager app exclusions are enabled; encryption is opt-in.
- Default app exclusions can be removed individually; custom exclusions use normalized process names.
- Plaintext is the initial format for usability. Encryption requires an interactive 12-to-1024-character passphrase and has no recovery mechanism.
- Age, count, and total-byte retention are reapplied before every CLI operation that loads history, including reveal and copy; per-entry size is checked on capture. Stdin and Win32 input are capped at 16 MiB before policy checks.
- Clear deletes the active file without requiring decryption.
- The history format is version 1. Encrypted files carry `CLIPHST1`; plaintext JSON carries `format_version: 1`.

## Dependencies

Direct runtime dependencies are Serde/Serde JSON for versioned persistence, Clap for CLI parsing, Regex for bounded sensitive-data patterns, Argon2 and XChaCha20-Poly1305 for encryption, Rand/OS randomness for salts and nonces, Zeroize for best-effort buffer clearing, Rpassword for non-echoed prompts, and Tempfile for atomic replacement. `Cargo.lock` pins the complete dependency graph. There are no network, telemetry, updater, or UI dependencies.

## Verification matrix

- Core: benign capture, exact duplicates, empty/oversized input, default and custom app exclusions, CSV/XML/JSON/1PIF exports, private keys, assignments, known tokens, JWTs, generic high-entropy tokens, false-positive examples, count/byte/age retention on capture and load, clear, invalid config, and debug redaction.
- Platform boundary: fake clipboard backend reads and writes through `ClipboardBackend` on Linux.
- Storage: plaintext and encrypted round trips, wrong passphrase, missing passphrase, weak passphrase, random re-encryption, tamper detection, malformed JSON, atomic replacement, temporary-file cleanup, clear without passphrase, and Unix `0600` permissions.
- CLI: stdin capture, metadata-only list, explicit show, clear, sensitive-input exclusion, app exclusion management, and expiry before reveal.
- Windows: `cargo check` and Clippy for all targets on `x86_64-pc-windows-msvc` with warnings denied.

Physical Windows 11 clipboard-owner lookup, protected-process behavior, UTF-16 interoperability, ACL inheritance, and read/write runtime behavior remain owner-hardware validation items. No GUI exists, so screenshots and GUI accessibility review are not applicable to this prototype.

## Performance budgets

No benchmarks are claimed. Before shell/UI integration, measure on the repository's Ryzen 5 9600X target with release builds and report variance:

- Core capture of a 64 KiB text item: p95 below 25 ms, excluding process startup and storage.
- Plaintext atomic save at the 1 MiB default cap: p95 below 50 ms.
- Encrypted save: p95 below 750 ms, including Argon2id.
- Resident idle memory and CPU: zero because no background process is installed; verify that no command remains running after exit.
- Windows clipboard open under contention: five attempts over approximately 200 ms, then a visible error rather than an indefinite wait.

## Risks and rollback

The main risks are false-positive/false-negative sensitive-data detection, unavailable source-process identity, passphrase loss, and untested physical Windows behavior. This PR is draft and must not be merged as evidence of runtime validation.

Code rollback is removal of `apps/clipboard`; no other repository files are required for the crate. User-data rollback is `clipboard clear` or deletion of the selected history file. There is no installer, service, startup entry, driver, or OS configuration to roll back.
