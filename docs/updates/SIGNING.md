# Updater signing and release packaging plan

## Status and defaults

This document is a key-management and packaging specification, not evidence that a release has been signed or published. No private key, public key file, release payload, or real signature is stored in Git. The default packaging dry run generates an ephemeral, untrusted Ed25519 key in memory and never accepts a real signing key.

The initial single-key manifest must not be silently extended with rotation fields. `app-key-ring-v1` and `KeyRingVerifier` now provide a versioned verification boundary, but dynamic key selection is not yet wired into `Updater`. Until that integration is complete, rotation is an authenticated application update that changes the pinned verifying configuration, and revocation cannot be claimed on clients that never receive the update.

## Key roles

| Role | Algorithm and use | Storage |
| --- | --- | --- |
| Release signing key | Ed25519; signs canonical release manifests | Offline, owner-controlled, encrypted storage |
| Rotation and revocation key | Separate Ed25519 key; signs normal versioned key-ring updates | Separate offline, owner-controlled, encrypted storage |
| Offline recovery key | Separate Ed25519 key; signs only emergency recovery rings and never release payloads | Offline sealed storage, separate from the rotation key |
| Ephemeral dry-run key | Ed25519; tests packaging mechanics only | Generated in memory per run and never trusted |

Use independent keys for release signing, rotation, and recovery so compromise of a release-signing key does not let an attacker authorize a new trusted key, and compromise of the normal rotation key does not prevent recovery. A key ID is `ed25519-` followed by the full lowercase SHA-256 fingerprint of the public key. A key ID is only a lookup label; verification always uses the complete public key from the authenticated key ring.

Public keys and fingerprints are not secret. By default, keep key files out of Git as well and record only fingerprints in reviewed documentation. Deliver full public verifying configuration through the authenticated installer or a signed key-ring update, not through an unauthenticated download.

## Offline key ceremony

1. Use a clean, offline machine and an audited Ed25519 implementation with a pinned version and recorded license. Generate the release key, rotation key, and offline recovery key separately.
2. Export only the public keys and fingerprints to the release-configuration workspace. Verify the fingerprints independently before approving them.
3. Encrypt each private key with a separate owner-held passphrase. Store the keys on offline removable media in separate owner-controlled locations. Keep one sealed backup of each key; do not place backups in cloud synchronization, CI, chat, or a repository.
4. Record the key ID, creation date, custodian, storage location, and approved rotation interval in the owner’s private key register. Never record the private key, seed, passphrase, or recovery phrase in that register.
5. Require explicit owner approval for every real signing operation. Signing is an on-demand offline operation, not a resident service. No agent or CI job may generate, export, or use the real private key.

Compromise of the offline machine, media, passphrase, or backup is a security incident. Stop releases, preserve evidence, and start the revocation procedure rather than quietly replacing files.

## Manifest signing

The packaging operation hashes every regular build-output file with SHA-256 and records its relative path, HTTPS URL, byte length, and hash. Paths are unique, strictly sorted, relative, and free of traversal, backslashes, Windows device names, and alternate-data-stream syntax. The canonical JSON serialization of the manifest is the exact byte sequence signed with Ed25519.

The signature envelope contains the canonical manifest and the lowercase hex Ed25519 signature. The packager re-reads the emitted bytes and verifies the signature and every hash before returning success. A publisher may copy these bytes but must not reformat the manifest, rewrite URLs, or regenerate hashes.

For a key-ring schema, the signed manifest also carries the release key ID. `app-key-ring-v1` contains a monotonic sequence, `recovery_required`, the rotation public key, and strictly sorted release-key records with full public keys, key IDs, and active or revoked status. Normal rings carry only a rotation signature. Emergency rings set `recovery_required` and carry only an offline-recovery signature. `KeyRingVerifier` checks canonical JSON, the appropriate signature, key IDs, sorting, and a strictly newer sequence before atomically accepting the ring. Clients reject unknown keys, revoked keys, invalid signatures, mixed signature modes, and sequence replay.

## Rotation

1. Generate the replacement release key offline using the same ceremony as the original key.
2. Create a higher-sequence key ring that trusts both the old and new release keys. Sign it with the rotation key and distribute it through the authenticated application configuration channel.
3. Confirm that installed clients accept the new key ring and report its sequence and new key ID. Publish new releases only with the new release key.
4. Keep the overlap for at least two successfully installed application releases and until the owner confirms that all active test clients recognize the new key. Do not retire a key based only on elapsed time.
5. Publish a higher-sequence key ring marking the old release key revoked. Retain its public key and revocation record so old signatures can be identified and audited; revocation does not mean erasing history.

The rotation key signs key-ring changes, not ordinary release payloads. This limits the exposure of the key used to authorize trust changes.

## Revocation and compromise

For a suspected release-key compromise, immediately stop signing and publishing, preserve the suspect manifest and evidence, and issue a higher-sequence key ring signed by the rotation key that marks the release key revoked. Clients must reject that key even when its Ed25519 signature and payload hashes are valid.

If the rotation key is suspected, do not sign a replacement key ring with it. Use the offline recovery key to sign a higher-sequence emergency ring that replaces the rotation public key, revokes exposed release keys, and activates a newly generated release key. The recovery key never signs ordinary releases and is used only after owner approval through a separate authenticated ceremony. Clients verify the pinned recovery public key before accepting the new rotation key.

If the offline recovery key is also suspected, stop all signing and use an out-of-band authenticated reinstall or recovery configuration that pins a newly generated recovery and rotation key ring. Revoke every exposed key and rotate the release key. The owner must verify the recovery configuration fingerprint through a separate channel. Recovery-key rotation otherwise requires physical replacement of the pinned configuration; a compromised recovery key must not be allowed to rotate itself.

Revocation is effective only when a client receives and accepts the newer key ring. An offline client can rely only on its last verified key ring. The updater must fail closed for an unknown key and must present the last verified key-ring sequence in status output; it must not claim that a revocation is universally effective.

## Dry-run release-packaging script specification

The proposed script is `apps/updater/tools/package_release.py`. It is not implemented by this document. Python 3 and its Ed25519 dependency must be pinned, audited, and added to the SBOM before implementation. The script has no upload, publishing, endpoint-configuration, or security-setting functionality.

Example invocation on the owner’s Windows PC:

```powershell
python apps/updater/tools/package_release.py `
  --application Example `
  --version 2.0.0 `
  --input dist/example-2.0.0 `
  --url-base https://releases.example.invalid/example/2.0.0/ `
  --output dist/updater-dry-run `
  --dry-run
```

The `.invalid` URL is deliberately non-routable. `--dry-run` is mandatory for this mode. The script refuses real key paths, key environment variables, and publishing arguments. It generates an ephemeral key in memory, derives a temporary key ID, signs the canonical manifest, verifies the result in memory, and places a `DRY-RUN-NOT-FOR-INSTALL` warning beside the outputs with dry-run status in `verification.json`. Canonical manifest bytes do not gain ad-hoc marker fields. A dry-run signature proves packaging mechanics only; it proves no origin or authorization.

### Required behavior

1. Resolve and validate the input and output roots. Refuse symlinks, non-regular files, empty file sets, output inside the input tree, path traversal, duplicate normalized paths, and URL credentials. Check available space before writing.
2. Hash files in strictly sorted relative-path order and construct the exact canonical schema supported by the integrated updater. Do not add `key_id` or key-ring fields to a schema that does not define them.
3. Write `manifest.json` as canonical JSON and `manifest.sig` as 128 lowercase hex characters plus a newline. Write `release.json` as the canonical signature envelope expected by the updater.
4. Re-read all outputs, recompute every file hash, and verify the signature with the ephemeral public key. Delete partial output on failure and exit nonzero.
5. Write `verification.json` containing only the application, version, relative file list, sizes, hashes, ephemeral key fingerprint, dry-run status, and verification result. Write `DRY-RUN-NOT-FOR-INSTALL.txt` as a prominent warning.
6. Keep all outputs beneath the ignored `dist/` directory. Do not emit private or public key material. Do not log seeds, passphrases, environment dumps, key contents, or real signatures. Log only sanitized relative paths, sizes, hashes, the ephemeral fingerprint, and the dry-run result.

Real signing is a separate offline procedure using the same canonical-byte and verification requirements. It must never be enabled by a dry-run flag, a CI variable, or an unattended publish script.

### Dry-run acceptance tests

- Identical inputs produce byte-identical manifests; changing one byte changes the corresponding SHA-256 hash and invalidates verification.
- Truncated, extra, missing, symlinked, and traversal-path inputs fail without partial output.
- Tampering with the manifest, signature, or payload fails verification.
- The script makes no network calls and creates no files outside the requested output directory.
- Secret scanning finds no key material in outputs, logs, Git, or CI artifacts.
- Every output directory contains the dry-run warning and verification report, and the updater rejects the ephemeral key under its pinned production configuration.

## Verification boundary

The Linux key-ring fake test covers normal rotation, revocation, replay rejection, a forged rotation signature, emergency recovery, and subsequent rotation with the replacement key. It does not prove that the existing single-key `Updater` performs dynamic selection; that integration and physical recovery-ceremony testing remain open.

## CI and log handling

CI may run only the ephemeral dry-run. It needs no release-signing secret. Disable command echo and environment dumping, mask any configured secrets, scan logs and artifacts, and exclude `dist/`, key files, and packaging outputs from source control. Do not print a private key to “verify” masking. Real release signing and publishing remain offline, explicit owner actions.
