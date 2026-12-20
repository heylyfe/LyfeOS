# Owner runbook: real updater update and rollback test

## Read first

This runbook is for the owner to perform on the test Windows 11 PC. It is not an agent procedure and must not be automated on the owner’s desktop. The standalone swap crate does not include an updater CLI, release signer, or production HTTPS adapter. Replace every angle-bracket placeholder with the integrated test build’s real value before starting; do not paste the commands unchanged. For a checkbox form with explicit exit-code checks, use [the Windows owner checklist](WINDOWS-CHECKLIST.md).

Default test scope is a per-user standalone app, not Windows, a driver, a Store app, firmware, or another security component. Use a valid-HTTPS test endpoint controlled by the owner. Never disable certificate validation, Defender, SmartScreen, Windows Update, Secure Boot, TPM, or application control. Do not run the updater elevated unless the app’s normal authenticated installer explicitly requires it.

Stop and preserve evidence if the active version is unknown, user data changes unexpectedly, a signature or hash fails, Windows security settings change, or rollback cannot verify the baseline.

## Required integrated CLI contract

The test build must provide the following commands. These are acceptance requirements for integration, not claims that the commands currently exist.

| Command | Required behavior |
| --- | --- |
| `updater status --json` | Re-read and verify the active signed manifest and complete payload; report application, version, release ID, file count, and total bytes. Return nonzero if verification fails. |
| `updater update --manifest-url <HTTPS-URL> --json` | Download and verify a newer signed release, activate it, and report `Updated` only after post-activation verification. Report `RolledBack` only after the old release passes verification again. |
| `updater rollback --release-id <ID> --json` | Verify the retained target before restoration and again afterward; return nonzero rather than claiming success when either check fails. |

The JSON `active` object is present only when it came from a fresh successful inspection. For the examples below, `status --json` wraps the install state in a top-level `active` object; update and rollback reports contain `status` and the same `active` field. Explicit rollback reports `RolledBack` only after post-restoration verification. Logs and evidence must not contain private keys, seeds, passphrases, URL credentials, or signed URL query strings.

## 1. Prepare the test

1. Back up the test app’s user data and keep the trusted baseline installer available. Optionally create a normal Windows restore point using the owner’s standard backup process.
2. Install the baseline test release, version `1.0.0`, through its trusted per-user installer. Do not use a dry-run package marked `DRY-RUN-NOT-FOR-INSTALL`.
3. Confirm that Windows Update, Defender real-time protection, SmartScreen, Secure Boot, TPM, and application control retain their normal settings. Do not add a Defender exclusion for the test.
4. Close the test app and other programs that use its files. Connect AC power.
5. Check that the state, staging, and release directories are on the same volume. Use the integrated updater’s free-space check; the default test budget is twice the new payload size plus 500 MB. Stop if the check fails.
6. Prepare a real version `2.0.0` release signed by the approved offline release key and served from the owner-controlled valid-HTTPS test endpoint. Verify its fingerprint through the separate approved channel.

Set the test values in an unelevated PowerShell window:

```powershell
$Updater = "<PATH-TO-INTEGRATED-UPDATER-CLI>"
$ManifestUrl = "<VALID-HTTPS-TEST-MANIFEST-URL>"
$DataFile = "<PATH-TO-TEST-USER-DATA>"
$Evidence = "$env:USERPROFILE\Desktop\updater-test-evidence"
New-Item -ItemType Directory -Force -Path $Evidence | Out-Null
```

## 2. Record and verify the baseline

```powershell
$BaselineJson = & $Updater status --json
$BaselineExit = $LASTEXITCODE
$BaselineJson | Out-File "$Evidence\baseline-status.json"
if ($BaselineExit -ne 0) { throw "Baseline status failed with exit code $BaselineExit" }
$Baseline = ($BaselineJson | Out-String) | ConvertFrom-Json
$BaselineReleaseId = $Baseline.active.release_id
$BaselineVersion = $Baseline.active.version
$BeforeHash = (Get-FileHash -LiteralPath $DataFile -Algorithm SHA256).Hash
$BeforeHash | Out-File "$Evidence\user-data-before.sha256"
```

Confirm that status succeeds, the version is `1.0.0`, and the release ID is a full verified release ID. Save `$BaselineReleaseId`; it is required for rollback. Launch the baseline app once and confirm that its test user data and settings work.

## 3. Perform the real update

```powershell
$UpdateJson = & $Updater update --manifest-url $ManifestUrl --json
$UpdateExit = $LASTEXITCODE
$UpdateJson | Out-File "$Evidence\update-report.json"
$UpdatedStatusJson = & $Updater status --json
$UpdatedStatusExit = $LASTEXITCODE
$UpdatedStatusJson | Out-File "$Evidence\updated-status.json"
if ($UpdatedStatusExit -ne 0) { throw "Updated status failed with exit code $UpdatedStatusExit" }
$AfterUpdateHash = (Get-FileHash -LiteralPath $DataFile -Algorithm SHA256).Hash
$AfterUpdateHash | Out-File "$Evidence\user-data-after-update.sha256"
```

Expected result:

- `$UpdateExit` and `$UpdatedStatusExit` are both `0`; the update report is `Updated`, with target and active version `2.0.0`.
- A separate status command verifies version `2.0.0` and a release ID different from `$BaselineReleaseId`.
- The report does not claim success solely because a download or rename completed.
- `$AfterUpdateHash` equals `$BeforeHash`; settings and user files still work after launching version `2.0.0` normally.
- The baseline release remains retained, and no security prompt or setting was bypassed.

If the report is `Unchanged`, inspect the target version and signature rather than repeating downloads indefinitely. If it is `RolledBack` or `Failed`, continue to the recovery checks below.

## 4. Perform the real rollback

```powershell
$RollbackJson = & $Updater rollback --release-id $BaselineReleaseId --json
$RollbackExit = $LASTEXITCODE
$RollbackJson | Out-File "$Evidence\rollback-report.json"
$RollbackStatusJson = & $Updater status --json
$RollbackStatusExit = $LASTEXITCODE
$RollbackStatusJson | Out-File "$Evidence\rollback-status.json"
if ($RollbackStatusExit -ne 0) { throw "Rollback status failed with exit code $RollbackStatusExit" }
$AfterRollbackHash = (Get-FileHash -LiteralPath $DataFile -Algorithm SHA256).Hash
$AfterRollbackHash | Out-File "$Evidence\user-data-after-rollback.sha256"
```

Expected result:

- `$RollbackExit` and `$RollbackStatusExit` are both `0`; rollback returns success only after restoring and re-verifying `$BaselineReleaseId`.
- Independent status reports version `$BaselineVersion` and release ID `$BaselineReleaseId`.
- `$AfterRollbackHash` equals `$BeforeHash`.
- The baseline app launches normally and the version `2.0.0` release remains inactive and retained for diagnosis.

## 5. Sharing and antivirus-lock observations

The fake tests cover `ERROR_SHARING_VIOLATION` and `ERROR_LOCK_VIOLATION`; do not disable antivirus or deliberately corrupt files to reproduce them on the owner PC. If a real update encounters either error:

1. Save the sanitized report, including operation, error kind, and attempt count.
2. Close the test app and any owner-approved test helper holding the pointer file. Wait two minutes and retry the update once.
3. The default backend policy is at most three attempts per call with 50 ms and 100 ms backoff. A persistent lock must return an error, not loop forever.
4. Never “fix” the error with a Defender exclusion, disabled real-time protection, elevated ownership changes, or certificate bypass. `ERROR_LOCK_VIOLATION` can come from antivirus or Search Indexer; the error alone does not identify the holder.

A deliberate open-handle test is optional and only valid with an integrated, owner-approved test helper that locks the test app’s pointer without risking user data. It is not required for the basic update and rollback acceptance test.

## 6. Recovery after a failed test

- **`RolledBack`:** run `status --json`, compare the active release ID and version with baseline, and recheck the user-data hash.
- **`Failed` with no verified active state:** do not launch the app. Try the explicit baseline rollback once. If that fails, reinstall the baseline with its trusted installer and restore user data only from the owner’s backup.
- **Signature, hash, or version mismatch:** stop using the test endpoint, preserve the manifest and sanitized report, and follow the revocation plan if compromise is suspected.
- **Unexpected user-data change:** stop immediately, preserve the changed file for diagnosis, and restore from the owner’s backup after the baseline is safely reinstalled.

Do not delete release directories, user data, or unrelated files to make a test pass.

## 7. Evidence and cleanup

Record the Windows build, app baseline and target versions, baseline and resulting release IDs, update and rollback reports, before/after user-data hashes, free-space result, and any sharing or lock errors. Redact URL query strings and personal paths before sharing evidence. Never include key material or CI secrets.

Keep the baseline and latest successful release until the owner accepts the result. Afterward, use the supported uninstaller and the owner-approved retention cleanup. Nothing disabled during the test needs re-enabling because the test must not disable security protections.

The test passes only when update and explicit rollback both produce independently verified versions, user data is unchanged, the old release remains recoverable, and all Windows security protections remain in their original state.
