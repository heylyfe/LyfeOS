# Updater core design

## Scope and trust boundaries

The updater updates one app-owned installation without elevation. It does not update Windows, drivers, Store apps, firmware, Secure Boot, TPM, Defender, or other security components. Windows Update, Store policy, SmartScreen, Defender, Authenticode, and application control remain enabled and authoritative. Updater signatures supplement rather than replace those protections.

The core is a Rust library, not a service or GUI. An embedding app supplies HTTPS transport, verifying configuration, consent UI, health checks, and scheduling. Private keys and release binaries are not stored in Git. Tests generate keys and fake releases only in temporary directories at runtime.

Ed25519 authenticates release manifests, delta sidecars, release indexes, and key rings. SHA-256 authenticates complete files and individual chunks. HTTPS is required for manifest, index, sidecar, notes, chunk, and full-download URLs; URL credentials are rejected. Managed directories must be on one volume and protected by ACLs. Symlinks and path traversal are rejected.

## Signed artifacts

`app-release-v1` remains the canonical full-release manifest. It authenticates application, semantic version, file paths, HTTPS URLs, sizes, and whole-file SHA-256 hashes. The envelope and manifest have unique compact JSON serializations, unknown fields are rejected, and files are strictly sorted.

Three versioned sidecars add functionality without silently changing that manifest:

- `app-delta-v1` signs chunk parameters and per-chunk offset, length, URL, and SHA-256. `verify_delta` also requires the sidecar’s release ID, application, version, file set, sizes, whole-file hashes, and URLs to match the verified full release. The optional sidecar URL is the manifest URL path plus `.delta`, preserving its query string. See [DELTA-RESEARCH.md](DELTA-RESEARCH.md).
- `app-release-index-v1` signs stable/beta candidates and a nonzero sequence. `verify_release_index` validates canonical JSON, signatures, sorting, and HTTPS URLs. The embedding app must persist the highest accepted sequence and reject replayed indexes.
- `app-key-ring-v1` signs rotation state, release-key status, and a monotonic sequence. Normal rings require the current rotation key; emergency rings require the pinned offline recovery key. See [SIGNING.md](SIGNING.md).

These APIs are portable verification and planning boundaries. The existing `Updater` still accepts one pinned `VerifyingKey`; dynamic key-ring selection and signed-index retrieval must be wired into the embedding application before those features are considered active.

## Channels and Settings

Settings registers these app-preference keys through `UpdaterSettingsProvider`:

| Key | Default | Meaning |
| --- | --- | --- |
| `updates.channel` | `stable` | `stable`, `beta`, or `pinned` |
| `updates.pinned_version` | empty | Exact semantic version required by the pinned choice |
| `updates.automatic` | `false` | Automatic updates are opt-in |

`SettingsChannel` reads the typed store. `save_channel_preference` writes a new pin before selecting pinned mode, and selects stable/beta before clearing an old pin, so a failed second write cannot silently select an unintended channel. Stable selects the highest non-prerelease stable candidate, beta selects the highest signed candidate, and pinned requires exactly one candidate with the exact requested semver. `CHANNEL_MENU` and `render_channel_menu` provide clear labels and descriptions for Stable, Beta, and Pinned version.

The menu renderer is a platform-neutral text model, not a completed Windows UI. Accessible UI, screenshots, keyboard behavior, and screen-reader testing remain integration work.

## Scheduling safety

`UpdateScheduler` asks `GamingMode` and `MeteredNetwork` immediately before an automatic attempt. `PolicyEngine` supplies gaming state through the Resource Engine adapter. `NetworkDiagnostics::Snapshot` now carries `MeteredStatus::{Metered, Unmetered, Unknown}` through the Network adapter.

The scheduler allows an attempt only when Resource Engine reports a known non-gaming state and Network reports a known unmetered state. Gaming, metered networking, missing samples, and adapter errors all defer the attempt. Automatic scheduling must evaluate again before every retry; a previous allowance is not cached as permission.

`WindowsDiagnostics` evaluates every internet-capable profile from `NetworkInformation.GetConnectionProfiles`, using `ConnectionCost.NetworkCostType`, roaming, over/approaching data limit, and background-data restriction. Fixed, variable, roaming, data-limited, or background-restricted profiles report `Metered`; only fully unrestricted profiles report `Unmetered`. No internet profile, an unknown cost, an unrecognized value, or any API/property/enumeration failure reports `Unknown` and attaches a diagnostic issue. Any restricted profile wins over unrestricted profiles, so a VPN cannot hide a metered underlying connection. [Microsoft ConnectionCost documentation](https://learn.microsoft.com/en-us/uwp/api/windows.networking.connectivity.connectioncost?view=winrt-22621) and [GetInternetConnectionProfile documentation](https://learn.microsoft.com/en-us/uwp/api/windows.networking.connectivity.networkinformation.getinternetconnectionprofile?view=winrt-22621) describe the underlying API; this implementation deliberately enumerates all profiles instead of relying only on the preferred profile. The low-level `Updater::update` API is not a scheduler; service code must not call it for automatic work without this gate and the `updates.automatic` opt-in.

## Download, delta, and resume

One `Updater::update` flow inspects the active release, verifies the target manifest and release notes, obtains consent, and then attempts the optional delta before activation. `ReleaseSource.fetch_range` defaults to an unsupported error, so existing full-only transports remain safe.

1. The updater derives `<manifest-url-path>.delta`, fetches at most 4 MiB, and verifies the sidecar signature and its binding to the full release.
2. File-backed `OldFile` sources stream the verified active payload through the same content-defined chunker used by byte-backed tests. Whole-file and old-chunk reuse always re-hash the actual data against the new signed metadata.
3. Missing ranges have bounded retries and per-chunk size/hash checks. Assembly verifies the complete file before rename, and the existing complete-payload inspection runs before activation.
4. Verified chunks persist under `delta-cache/<target-release-id>`. Starting another target prunes older target caches; a healthy activation clears the cache. A failed `Updater::update` attempt deletes its staging directory, so cross-attempt resume is at completed-chunk granularity, not a byte offset or a preserved staging file.
5. A missing, invalid, unsupported, or failed delta emits `DeltaFallback`, resets payload and part directories, and restarts with verified full downloads. Per-file full fallback also handles uneconomic plans and chunk errors. Partial delta output is never activated. Full download remains the fallback and requires the same whole-file and complete-payload verification.

The app-owned cache is limited to one target during retries but has no independent byte cap; free-space checks and a production HTTPS/range transport remain embedding responsibilities. No bandwidth or memory savings are claimed without measurements.

## Release-note consent

A release can include the reserved signed payload file `updater/release-notes.txt`. Before staging, the updater downloads only that file, enforces its signed size and SHA-256, and parses at most five plain-text lines (4 KiB and 1000 characters total). `UpdateConsent` receives the verified notes before any payload staging or activation.

`NoopConsent` accepts legacy releases without notes and declines releases with notes until an embedding app supplies a reviewer. Accepting and declining are tested, as is tampered-note rejection. The trait is the UI boundary; no consent dialog is claimed to exist.

`ReleaseNotes::what_changed` converts verified lines and the current/target versions into Settings’ `WhatChangedScreen`. That model exposes the title **What changed**, both versions, individual plain-language changes, and **Install update** / **Not now** labels, plus a text renderer. It enforces the same bounded text rules and gives Settings accessible fields rather than requiring one formatted string. This is a screen model, not a completed Settings page; keyboard, screen-reader, DPI, and contrast behavior remain integration tests.

## Activation, health, rollback, and retention

Activation still atomically replaces only `current.json`; observers see the complete old or new immutable release. After activation, the core re-reads and verifies the target, then calls the configured `HealthCheck`.

A health-check error enters the existing rollback path. Rollback restores the previous pointer and re-verifies the previous signature, release ID, complete payload, and version before reporting `RolledBack`. `PayloadHealth` is only the default no-additional-check implementation; application launch and runtime health require an injected adapter and physical testing.

After a healthy activation, `apply_retention` runs with the default policy of two versions and a 4 GiB reported cap. Active and previous releases are always protected, even when their combined size exceeds the cap; the report includes `over_cap_bytes` rather than deleting rollback safety. Older releases are removed only after the complete plan and every path are validated. Corrupt metadata or an invalid plan defers cleanup and adds a warning to the update report. User data is never in the retention path.

## Status and evidence

`Updated` requires post-activation payload verification and the configured health check. `Unchanged` requires a fresh inspection of the original release. `RolledBack` requires full verification after restoration. `Failed` means active state is unknown, changed unexpectedly, or rollback did not verify. Retention warnings do not convert a healthy update into a false rollback claim.

Linux tests use runtime-generated keys and fakes for signed manifests, indexes, delta sidecars, key rings, transport, range requests, cache corruption, scheduling, consent, health, and retention. MSVC commands are compile-checks only. Physical Windows 11, real metered-network, gaming, antivirus, PowerShell, and owner acceptance results are not claimed without executing them.

## Verification

```sh
cargo test --manifest-path apps/updater/Cargo.toml
cargo clippy --manifest-path apps/updater/Cargo.toml --all-targets -- -D warnings
cargo check --manifest-path apps/updater/Cargo.toml --target x86_64-pc-windows-msvc --all-targets
cargo test --manifest-path apps/settings/Cargo.toml
cargo test --manifest-path apps/network/Cargo.toml
cargo test --manifest-path apps/resource-engine/Cargo.toml
```

See [WINDOWS-CHECKLIST.md](WINDOWS-CHECKLIST.md), [ADVANCED-CHECKLIST.md](ADVANCED-CHECKLIST.md), and [MARIE-CHECKLIST.md](MARIE-CHECKLIST.md) for owner-executed tests. All owner checks remain unchecked; integrated UI, service, and production transport steps are blocked until those components exist.
