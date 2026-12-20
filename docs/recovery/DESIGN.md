# Recovery core design (P4)

Recovery is the LyfeOS reliability workstream: repair, verified rollback, recovery after failed application updates, reversal of supported configuration changes, integrity checks and honest failure reporting. This document covers the `apps/recovery` Rust library. It has no UI, no service and no Windows-specific code of its own.

## Hard rules

1. **Verified, never assumed.** After every rollback or repair step Recovery re-reads the real state through the owning component and compares it with the expected end state. A return code, an `Ok(())` or a component's own success report is never treated as proof. A step is `Verified` only when the fresh read matches.
2. **Honest failure.** When the re-read does not match, or cannot be done, the report says so (`NotVerified`, `StateUnknown`) and shows what was observed. Recovery never reports a rollback that it cannot see.
3. **Confirmation bound to the exact plan.** Nothing changes without a `Confirmation` created from the plan the user was shown. The confirmation carries the plan's SHA-256 fingerprint. A different plan, a plan whose preconditions no longer hold, or a missing privilege consent is refused before any write.
4. **Nothing is deleted.** Recovery v1 only switches state that the owning component can switch back: it re-applies or restores setting values through the Settings store and re-activates retained, signed releases through the Updater. It never deletes files, releases, user data or history, and never touches Windows security settings (Defender, Secure Boot, TPM, Windows Update), which the Settings store already refuses.
5. **Owners stay in charge.** Recovery never edits Settings or Updater state files directly. It goes through their public APIs, so all of their own validation, consent and verification still runs.

## Scope

In scope:

- **Integrity checks** (`Recovery::scan`): settings whose current value fails its schema, settings whose real value drifted from the value Settings last recorded, history entries where Windows/the backend did not take the requested value, active application releases that fail signature or payload verification, and interrupted or corrupt Recovery journal entries.
- **Repair**: re-apply the recorded value of a drifted setting; reset an invalid setting to its schema default (through `SettingsStore::reset_to_default`); re-activate a verifying release when the active one is corrupt.
- **Verified rollback**: revert one recorded Settings change; roll an application back to a retained earlier release.
- **Failure reporting**: a structured `RecoveryReport` per execution with a plain-language `Display`, plus an append-only journal.

Out of scope for v1 (each needs its own design decision): Windows System Restore, driver rollback, boot repair, re-downloading a release, deleting or pruning anything, automatic recovery without the user, and recovery of other LyfeOS apps that do not yet expose a history (they can be added by implementing one of the two traits below).

## Architecture

```text
             +-------------------+          +---------------------+
 UI / CLI -> |  Recovery engine  | -------> | Journal (JSON lines)|
             |  scan / plan /    |          +---------------------+
             |  execute / verify |
             +----+---------+----+
                  |         |
      ConfigHistory trait   ReleaseStore trait
                  |         |
     SettingsHistory        UpdaterReleases           (adapters, cargo features
     (apps/settings,        (apps/updater,             "settings" and "updater",
      SettingsStore API)     Updater + verify_release)  both on by default)
```

The engine only knows the two traits, so every behaviour is tested on Linux with fakes, including failure injection. The adapters are thin and are tested against the real Settings and Updater crates on Linux.

### `ConfigHistory`

Read the change history, read the current value (with validity), read the value the source last recorded, read the schema default, ask whether a key needs privilege, write a value, and revert a specific change. The write and revert results are informational only.

The Settings adapter maps these to `SettingsStore::{history, get, state, registry, set, undo_last, reset_to_default}`. To revert the newest change that is not yet undone it uses `undo_last`, which keeps Settings' own "undoes #id" link; for older changes it uses `set` with the recorded previous value. `SettingsStore::set` refuses to write over a value that already fails validation, so the trait separates `can_overwrite_invalid` (false for Settings) from `can_reset_invalid` (true). Resetting an invalid value goes through `SettingsStore::reset_to_default`, added to apps/settings in this PR for exactly this repair; re-applying or reverting over an invalid value is still refused at planning time.

### `ReleaseStore`

Read the active release (fully verified: signature, release ID, every payload file), list retained releases with their signed versions, and activate a retained release.

The Updater adapter uses `Updater::inspect` for the active release, lists `<root>/releases/<64-hex id>/release.json` and checks each with `verify_release` (signature, application name, release ID equals directory name), and activates through `Updater::rollback_to`, which verifies the release before and after switching. Recovery then calls `inspect` again itself.

## Plan, confirm, execute

1. **Request.** The UI asks for one of: revert a config change, re-apply a recorded value, reset to default, roll an application back (to a named release or to the newest older one), or repair a corrupt active release.
2. **Plan.** The planner reads the current state and builds steps. Each step has a precondition (what was observed when the plan was made), an action, an expected end state, a `privileged` flag and a description of how to undo it. Conflicts are refused at planning time, for example reverting change #3 when the key was changed again by #5 (the user must revert #5 first or reset the key explicitly).
3. **Fingerprint.** SHA-256 over a canonical, length-prefixed encoding of every step, precondition, expected state and flag. The plan is immutable after creation.
4. **Confirm.** `Confirmation::for_plan(&plan)` is created only after the user has seen `plan.summary()`. If any step is privileged, the user must also grant privilege (`with_privilege`).
5. **Execute.** The engine refuses a mismatched fingerprint or missing privilege. It re-checks every precondition; if any changed, it refuses the whole plan (`Refused: stale plan`) before writing. Then, step by step: journal the intent, act, re-read, compare, journal the outcome. Execution stops at the first step that is not verified; later steps are `NotAttempted`. Earlier verified steps are not undone automatically, because that would be an unconfirmed change; the report lists them and the user can plan their reversal.

### Step outcomes

| Outcome | Meaning |
|---|---|
| `Verified` | Fresh read matches the expected state. If the source also returned an error, the error is kept in the report. |
| `Unchanged` | The action failed and a fresh read shows the state is exactly as before. Safe failure. |
| `NotVerified` | Fresh read differs from both expected and original state, or the source claimed success but nothing changed. |
| `StateUnknown` | The fresh read itself failed. The report says the state is unknown. |
| `NotAttempted` | An earlier step was not verified. |

### Overall status

`Verified` (all steps), `Partial` (some steps verified, then one was not), `Failed` (no step verified), `StateUnknown` (a re-read failed), `Refused` (confirmation or precondition check failed; nothing was written).

## Journal and interrupted recovery

Every execution appends JSON lines: `intent` before a step, `outcome` after it. The file journal syncs after each line. On scan, an `intent` without an `outcome` becomes an `InterruptedStep` finding (power loss or crash during recovery). `Recovery::verify_interrupted` re-reads that step's expected state, reports whether it took effect, and appends a closing `checked_after_interruption` line so the finding does not repeat. It changes no system state. Unreadable lines become `JournalCorrupt` findings; the rest of the journal is still used. Recovery never rewrites or truncates the journal.

## Failure reports

`RecoveryReport` holds the plan fingerprint, overall status, and per step: action, expected state, observed state, source error, and outcome. Its `Display` text is plain language, for example:

```text
Recovery plan 3f2a… : PARTIAL
  1. Revert settings change #4 (appearance.theme): VERIFIED, now "paper"
  2. Roll Explorer back to 1.2.0: NOT VERIFIED, Updater reported success but the active release is still 1.3.0
  3. Re-apply recorded value for search.max_results: not attempted
Nothing was deleted. Step 1 can be undone from Settings history.
```

## Decisions made (defaults)

- One plan stops at its first unverified step; no automatic compensation.
- Repair of a corrupt active release tries the newest retained, correctly signed release other than the active one first, then older ones, inside one confirmed step; the plan lists every candidate in order.
- Plain rollback without a named target picks the newest retained signed release older than the active version.
- Plans go stale on any precondition change, even an unrelated-looking one, rather than trying to merge.
- Privileged steps need explicit privilege consent in the confirmation, on top of the plan confirmation.
- Journal format is JSON lines (`recovery-journal-v1`), one file per user, append-only.
- Fingerprint uses SHA-256 (`sha2` crate, already used by the Updater).

## Dependencies and licences

| Crate | Version | Licence | Why |
|---|---|---|---|
| `sha2` | 0.10 | MIT OR Apache-2.0 | Plan fingerprint |
| `serde`, `serde_json` | 1.0 | MIT OR Apache-2.0 | Journal lines |
| `settings` (path) | 0.1.0 | MIT | Adapter, feature `settings` |
| `updater-core` (path) | 0.1.0 | see apps/updater | Adapter, feature `updater` |
| `ed25519-dalek` | 2.2 | BSD-3-Clause | Verifying key type for listing releases, feature `updater` |
| `semver` | 1.0 | MIT OR Apache-2.0 | Release versions, feature `updater` |
| `tempfile`, `rand_core` (dev) | 3, 0.6 | MIT OR Apache-2.0 | Tests only |

No GPL code, no Python, no network access, no unsafe code (`#![forbid(unsafe_code)]`). No binaries, keys or releases are committed; tests generate keys at runtime in temporary directories.

## Test plan

Linux, with fakes (`tests/engine.rs`):

- Plan-bound confirmation: wrong plan, tampered fingerprint, missing privilege consent, stale precondition. All refused with zero writes.
- Lying rollback: source returns `Ok` but nothing changes → `NotVerified`.
- Wrong result: source writes a different value (clamped) → `NotVerified` with the observed value.
- Error but applied: source errors yet the value changed → `Verified` with the error kept.
- Safe failure: source errors and nothing changed → `Unchanged`.
- Re-read failure → `StateUnknown`.
- Partial repair: three steps, second not verified → `Partial`, third `NotAttempted`.
- Corrupted state: invalid setting values, drift, corrupt active release, all candidates corrupt, corrupt and truncated journal lines, interrupted step detection and read-only re-verification.
- Conflict detection when a later change touched the same key.

Linux, against the real crates (`tests/settings_adapter.rs`, `tests/updater_adapter.rs`):

- Settings: revert a change through `undo_last` and through `set`, drift repair, invalid value repaired through `reset_to_default` and verified, a reset the backend ignores reported as not verified, privileged reset needing consent, backend that silently ignores writes.
- Updater: roll back to a previous signed release, repair after corrupting the active payload, all retained releases corrupt (state unchanged and reported), a lying atomic swap (`Updater::with_atomic_swap`), user data untouched.

Windows: `cargo check --target x86_64-pc-windows-msvc --all-targets` on Linux and the CI matrix job on `windows-latest`. Recovery has no Windows-only code, but nothing has been run on Marie's PC yet.

## Performance budget

Recovery is idle unless the user opens it. A scan reads each registered setting once and fully verifies each active release (hashing its payload); that cost is the Updater's own `inspect`. No background threads, timers or polling.
