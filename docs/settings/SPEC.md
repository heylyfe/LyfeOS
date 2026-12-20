# Settings specification

## Status and scope

Settings is a P1 standalone app for detailed, persistent preferences. This change delivers the headless Rust settings-store core and its specification; it does not change Windows, install a service, elevate a process, or add a user interface. The core is a clean-room, std-only Rust crate with no GPL-licensed code or dependencies.

The first backend is a fake used by Linux tests. A Windows backend may be added only for a documented, supported API after a separate safety review. No registry backend is included or permitted by the core write policy.

## Goals

- Give each app a small registration trait and typed setting schemas.
- Validate schema, value, backend capability, safety class, and consent before applying a change.
- Persist confirmed values and history across restarts.
- Record the previous, requested, and actual value of every completed change.
- Show the actual read-back result, including divergence from the requested value.
- Undo changes in last-in, first-out order, with validation, safety checks, and fresh privileged consent.
- Keep detailed Settings separate from a future Control Centre.

## Non-goals

- No Defender, Secure Boot, TPM, or Windows Update configuration.
- No registry tweaks, undocumented APIs, kernel components, injection, debloat, or security bypasses.
- No automatic elevation or silent privileged changes.
- No credential or secret storage.
- No Control Centre implementation in this change.
- No resident service, background rendering, telemetry, or remote configuration.

## Settings versus Control Centre

| Concern | Settings | Control Centre |
| --- | --- | --- |
| Purpose | Detailed browsing, search, explanation, and management of persistent preferences | A small set of frequent, reversible quick controls |
| Data | Full registered schema, current values, validation errors, and change history | Curated shortcuts to settings already registered with Settings |
| Persistence | Settings core owns persistent values and history | No independent value store or history; calls the same Settings core |
| Safety | Full schema and policy checks on every read and write | The same checks; a shortcut cannot grant extra permission |
| Privilege | Explicit prompt immediately before a privileged apply or undo | Explicit prompt immediately before the quick control applies; never remembered silently |
| Delivery | Current app core | Later app, requiring separate UI and integration approval |

### Later Control Centre app specification

Control Centre may expose only pinned, unprivileged app preferences and explicitly approved supported-system controls. Each tile must show the setting name, current actual value, and the result of the last apply. Protected security settings, unsupported registry operations, and multi-step workflows are excluded. The UI must use solid surfaces, keyboard operation, screen-reader labels, visible focus, DPI scaling, adequate contrast, and reduced motion. It must not imitate a Windows security prompt or collect credentials.

Control Centre work starts only after Settings has a reviewed Windows backend and UI. Its initial milestones are: define the curated shortcut manifest, implement the accessible quick-control view, add result and error presentation, then test consent, undo, and persistence through the shared core. It must not duplicate persistence or bypass the Settings policy layer.

## Architecture

The crate is split into six boundaries:

1. **Value and schema:** `SettingValue` supports booleans, signed integers, and strings. `SettingRule` defines boolean, bounded integer, bounded string, or choice validation. Every schema has a typed default, safety class, and privilege requirement.
2. **Registry:** apps implement `SettingsProvider` and return their schemas. The registry rejects invalid schemas and duplicate keys. Keys are lowercase, namespaced identifiers such as `explorer.show_hidden`.
3. **Backend:** `SettingsBackend` reads a current value and applies a value. Its declared kind is `AppPreferences`, `SupportedSystemApi`, or `Registry`. The core returns the read-back value rather than assuming the requested value was applied.
4. **Policy:** protected keys and classes, unsupported settings, registry writes, backend/class mismatches, and missing consent fail before a backend read or write.
5. **Persistence:** `Persistence` loads and saves a versioned snapshot containing confirmed values, change records, and the next change ID. `MemoryPersistence` supports tests; `FilePersistence` provides local binary persistence using a temporary file and replacement.
6. **Store and history:** `SettingsStore` coordinates validation, apply, read-back, persistence, reports, and undo. `ChangeRecord` stores previous, requested, and actual values plus set/undo relationships.

Apps register settings through this small trait:

```rust
pub trait SettingsProvider {
    fn settings(&self) -> Vec<SettingSchema>;
}
```

The host registers all providers before opening the store. Persisted values are checked against the registered schemas at open; unknown keys, wrong types, invalid ranges, and invalid choices reject the snapshot instead of being applied silently.

## Apply and result sequence

A set operation performs these steps in order:

1. Resolve the registered schema and validate the requested value.
2. Enforce protected-key, safety-class, backend-kind, and privilege policy.
3. Read the previous value, falling back to the schema default when the backend has no value.
4. Return a no-op report without writing when the previous and requested values are equal.
5. Call the backend, then read the actual value back. A missing read-back is an explicit error.
6. Validate the actual value, record any validation divergence, and append a change record containing previous, requested, and actual values.
7. Persist the confirmed actual value and history. Persistence failure is returned in the apply report; it is never presented as a successful save.
8. Return an `ApplyReport` containing the actual value, whether it matches the request, any actual-value validation error, and persistence status. UI must render this report rather than merely echoing the request.

A backend error or read-back failure is surfaced as an error. Backend implementations must make write failure semantics explicit and must not report success without a readable result. A crashed or malicious backend cannot be made transactional by this core; Windows backend review must cover partial-write behavior and recovery.

## Safety policy

| Setting or backend | Core behavior |
| --- | --- |
| Ordinary app preference on `AppPreferences` | Allowed after schema validation |
| Supported system setting on `SupportedSystemApi` | Allowed only for a reviewed schema and supported API |
| Privileged setting | Requires `Consent::Granted` for each apply and each undo |
| Defender, Secure Boot, TPM, or Windows Update key | Always rejected before backend access, even if a schema mislabels it |
| `ProtectedSecurity` class | Always rejected before backend access |
| `Unsupported` class | Always rejected before backend access |
| `Registry` backend | Always rejected before backend access |
| App preference presented by a system backend, or system setting presented by an app backend | Rejected as a backend/class mismatch |

Protected key prefixes are `windows.defender`, `windows.secure_boot`, `windows.tpm`, and `windows.update`. Both the key guard and the schema class are required; classification alone is not trusted.

The crate is headless and cannot display a prompt itself. `Consent::Granted` is the boundary between UI and core: a UI may construct it only after asking immediately before the operation. The prompt must name the setting, previous and requested values, required privilege, supported API, and undo behavior. Consent is not persisted. A denied or absent prompt must result in no backend call.

Read-only security status, if ever needed, belongs in a separately reviewed feature using supported APIs and explicit user action. It is not part of this core.

## Reversible change log

Each completed set appends a `Set` record with:

- monotonically increasing ID and setting key;
- previous value;
- requested value;
- actual read-back value;
- an optional link to the set record being undone.

Records are immutable; undo appends a new record instead of rewriting history. `undo_last` selects the newest set record that has no confirmed undo record. It validates the old value against the current schema, repeats all safety and consent checks, applies the old value, reads back the result, and appends an `Undo` record. The undo record itself stores its own previous, requested, and actual values. It links to the original set, and counts as confirmed only when its actual result is valid and matches the restoration request. Divergence remains visible and leaves the original set eligible for a later undo attempt.

Undo is deliberately LIFO so reverting an older value cannot overwrite a newer unrelated change unnoticed. Redo, history deletion, and silent log compaction are not supported. If a schema has been removed or changed so the old value is no longer valid, undo fails closed.

`ChangeRecord` implements `Display`; its description includes the operation, key, previous value, actual value, and requested value. `ApplyReport` separately exposes the actual result and persistence state for immediate presentation.

## Persistence and recovery

`FilePersistence` uses a versioned binary format with length limits and trailing-data checks. Saves write and sync a temporary file in the same directory before replacement. Unix replacement uses `rename`; Windows replacement uses a same-directory backup and restores it if installing the new file fails. The Windows host must still test crash recovery on the target filesystem before relying on the store for critical data.

The caller chooses the storage path. The Windows app should use a per-user application-data location, check available space, and avoid credentials in setting values. File permissions and backup inclusion are host responsibilities. Invalid or unsupported snapshots fail open-time validation; the core never applies them to the backend automatically.

The complete history is retained so every completed change remains reversible. A future export or compaction feature requires an explicit product decision and must not silently discard undo information.

## Verification

Linux tests use a fake backend with call counts, selectable backend kind, read-back divergence, and privilege observation. They cover typed registration, validation before backend access, all protected security prefixes, unsupported and registry denial, privileged consent, actual-result reporting, persistence round trips, no-op behavior, and LIFO undo history.

Run from the repository root:

```text
cargo fmt --manifest-path apps/settings/Cargo.toml -- --check
cargo test --manifest-path apps/settings/Cargo.toml
cargo clippy --manifest-path apps/settings/Cargo.toml --all-targets -- -D warnings
cargo check --manifest-path apps/settings/Cargo.toml --target x86_64-pc-windows-msvc --all-targets
```

The MSVC command is a compile-check, not a claim that Windows behavior has been run. Install the target with `rustup target add x86_64-pc-windows-msvc` when needed. Final Windows validation requires a real supported backend, physical Windows 11 testing, accessibility review, and explicit approval for any privileged or OS-integrated behavior.

## Milestones and acceptance criteria

1. **Core prototype (this change):** typed provider registration, fail-closed policy, fake-backend tests, persistence, actual-result reports, reversible history, and MSVC compile-check.
2. **Settings UI:** accessible detailed browser, schema explanations, apply reports, history, and undo; no OS integration.
3. **Reviewed Windows backend:** one narrow supported API at a time, with partial-write recovery and physical tests.
4. **Control Centre (later):** curated quick controls using only the reviewed shared core.

The core prototype is accepted when all Linux tests and lint checks pass, the MSVC all-target compile-check passes, protected and privileged tests prove no unapproved backend call occurs, and a reopened store reproduces values and history. No performance or Windows compatibility claim is made without measurements. The initial core-overhead budget to measure during UI integration is below 5 ms per operation excluding backend and storage I/O, with no idle resident process; this is a budget, not a benchmark result.
