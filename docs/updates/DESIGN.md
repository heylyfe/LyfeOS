# Updater core design

## Scope and trust boundaries

The updater core updates one app-owned installation without elevation. It does not update Windows, drivers, Store apps, firmware, Secure Boot, TPM, Defender, or other security components. Windows Update, Store policy, SmartScreen, Defender, Authenticode, and application control remain enabled and authoritative. An updater signature supplements rather than replaces those protections.

The core is a Rust library, not a service or UI. An embedding app supplies an HTTPS `ReleaseSource`, a pinned Ed25519 verifying key, and an installer-provisioned current release. The private signing key must remain in an offline or appropriately protected release-signing system. No private keys, public keys, signatures, release payloads, or binaries are stored in Git. Tests generate keys and fake releases only in temporary directories at runtime.

Ed25519 authenticates the application name, semantic version, file URLs, sizes, and SHA-256 hashes. SHA-256 detects accidental or malicious payload changes. HTTPS is required for every downloaded URL; credentials in URLs are rejected. The installation state, release, and staging directories must be on one volume and protected by ACLs so unprivileged users cannot replace payloads or verifying configuration. The core rejects symlinks in managed payload and state entries but does not replace local ACL administration.

## Signed manifest format

`app-release-v1` uses compact, canonical JSON. Struct field order is fixed, object keys are not arbitrary, unknown fields are rejected, file entries are strictly sorted by path, hashes and signatures are lowercase hex, and the signed bytes are the canonical serialization of the `manifest` object. The envelope itself must also have a unique canonical serialization.

The following schematic envelope shows the field layout; angle-bracket values are placeholders, not key material or valid signatures:

```json
{
  "manifest": {
    "format": "app-release-v1",
    "application": "Example",
    "version": "2.0.0",
    "files": [
      {
        "path": "bin/example.exe",
        "url": "https://releases.example.test/2.0.0/bin/example.exe",
        "size": 12345,
        "sha256": "<64 lowercase hex characters>"
      }
    ]
  },
  "signature": "<128 lowercase hex characters>"
}
```

The signature covers only the canonical `manifest` bytes. The signature is a sibling of `manifest`, not a manifest field.

Validation rejects empty file sets, more than 4096 files, manifests over 1 MiB, duplicate or unsorted paths, absolute paths, parent traversal, backslashes, Windows device names, alternate data stream syntax, non-HTTPS URLs, URL credentials, invalid semantic versions, wrong applications, malformed hashes, and invalid signatures. Payload paths are resolved only beneath the staged payload directory. Downloads larger than the signed size are rejected, and shorter responses fail size verification even when the transport reports success.

## On-disk layout

```text
<state-root>/
  current.json                 atomically replaced activation pointer
  releases/
    <sha256-of-canonical-manifest>/
      release.json             canonical signed envelope
      payload/                 immutable verified files
  staging/
    <unique-operation>/        incomplete downloads; never active
  data/                        app user data; updater never writes here
```

The release ID is the SHA-256 digest of the canonical manifest, not a user-supplied path. `current.json` contains only the format and release ID; it does not assert a version. Version and status reports come from a signed manifest whose signature, release ID, complete file set, sizes, and hashes have just been verified.

Release directories are immutable and retained. The core removes only its own incomplete staging directories and temporary pointer files. It never prunes releases automatically, so retention policy must preserve at least the active and previous successful releases. The `data` directory is outside every rename, verification, and cleanup operation.

## Download, activation, and rollback

1. Inspect the active release and verify its signed manifest and complete payload.
2. Download the envelope through `ReleaseSource` into a bounded memory writer, then parse and verify it. Reject downgrades and releases for another application.
3. Create a unique staging directory on the state volume. Download each file to a separate `.part` location while counting bytes and computing SHA-256. Sync each completed file, enforce its signed size and hash, and move it into the staged payload.
4. Re-read the staged envelope and recursively verify the complete payload. Missing files, extra files, symlinks, size changes, and hash changes fail verification.
5. Rename the staged directory to its immutable release ID. Write and sync a temporary `current.json`, then atomically replace the active pointer. Linux uses `rename`; Windows uses `ReplaceFileW` with write-through, with `MoveFileExW` only when no current file exists.
6. Re-read `current.json` and verify the now-active release. Report `Updated` only when its release ID and semantic version match the verified target.

Only the pointer is activated, so observers see either the complete old release or the complete new release, never a mixture of payload files. A process crash can leave orphan staging data or an inactive new release, but cannot expose a partial payload as current. Startup status must call `inspect`; orphan staging is not considered active. The core does not automatically roll back on startup. For explicit recovery, `rollback_to` accepts a retained release ID, verifies that release before activation, and repeats the complete verification afterward.

On activation or post-activation verification failure, rollback writes a pointer to the previous release and atomically replaces `current.json`. It then re-reads the pointer, verifies the previous signature and release ID, recursively checks every payload file, and confirms the previous version. Only that successful check permits a `RolledBack` report. If pointer replacement or any subsequent verification fails, the report is `Failed`, not `RolledBack`; any reported active version comes from a fresh successful inspection.

## Status model

| Status | Meaning |
| --- | --- |
| `Updated` | The target release is active and passed full post-activation verification. |
| `Unchanged` | No activation occurred, or the target was not newer, and a fresh inspection verified the original release. |
| `RolledBack` | Activation was attempted, and the previous release passed full verification after restoration. |
| `Failed` | The active state is unknown, changed unexpectedly, or rollback did not complete verification. |

Reports also include the failure stage (`Check`, `Download`, `Verify`, `Activate`, `Rollback`, or `Complete`), an optional target version, and an optional freshly verified active state. Progress events distinguish manifest verification, file download, file verification, activation, and rollback. No event or report treats a requested version as installed merely because a download or rename returned successfully.

## Transport and platform integration

`ReleaseSource` is deliberately transport-neutral so the core can be tested without network access. The production adapter must provide HTTPS with platform certificate validation, timeouts, bounded responses, redirect validation, and sanitized errors. It must not disable certificate checks, proxy authentication, Defender, SmartScreen, or application control. File URLs and the manifest URL are validated as HTTPS before the source is called.

The Windows build uses supported file APIs and requires no administrator privileges for an app-owned per-user installation. Machine-wide installations must use their normal authenticated installer and ACL model. This core does not bypass Windows Update or any security boundary.

## Verification

Linux tests use runtime-generated Ed25519 keys and fake HTTPS releases. They cover successful update, accurate version inspection, automatic and explicit rollback, tampered manifests, truncated downloads, injected activation failures, rollback verification failure, downgrade rejection, payload traversal, extra payload detection, transport failure, and user-data preservation.

```sh
cargo test --manifest-path apps/updater/Cargo.toml
cargo clippy --manifest-path apps/updater/Cargo.toml --all-targets -- -D warnings
cargo check --manifest-path apps/updater/Cargo.toml --target x86_64-pc-windows-msvc --all-targets
```

The MSVC command is a compile-check, not a substitute for running failure-injection and antivirus compatibility tests on Windows 11. `Cargo.lock` pins the dependency graph. Direct dependency metadata identifies `ed25519-dalek` as BSD-3-Clause and the other direct dependencies as MIT OR Apache-2.0. Transitive licenses, notices, and security advisories must be reviewed again before release packaging. No dependency supplies updater signatures or trusted keys.
