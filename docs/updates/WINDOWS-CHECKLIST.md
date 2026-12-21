# Windows owner test checklist

**Execution status: NOT RUN.** Every box is intentionally unchecked. This checklist requires the integrated updater CLI, a trusted baseline installer, and a real signed `2.0.0` release on an owner-controlled valid-HTTPS endpoint. The standalone swap crate and dry-run packages do not satisfy those prerequisites.

The owner executes these steps locally on the test PC. Do not run them elevated, disable security software, bypass certificate validation, or use a production app. Angle brackets are placeholders and must be replaced before running any command. For channels, delta/resume, scheduling, health, retention, notes, and key rotation, also use [the advanced owner test list](ADVANCED-CHECKLIST.md) and [Marie’s focused runtime checklist](MARIE-CHECKLIST.md).

## A. Record the machine and safety baseline

- [ ] 1. Back up the test app’s user data and keep the trusted `1.0.0` installer available. **Expected:** the backup opens and the installer is from the approved source.
- [ ] 2. Run `winver` and record the Windows version, test app build, updater commit, and test date below. **Expected:** this is Windows 11 and the recorded updater commit matches the integrated test build.
- [ ] 3. Open **Windows Security > Virus & threat protection > Manage settings** and record the current real-time protection and tamper protection states. **Expected:** states match the normal machine baseline; change nothing.
- [ ] 4. Open **Windows Update** and record its current state. Open the app’s normal SmartScreen/application-control settings and record them. **Expected:** no update, reputation, or application-control setting is changed for this test.
- [ ] 5. Record Secure Boot and TPM state in the owner’s normal system-information tool. **Expected:** the after-test state matches this baseline; this checklist does not require changing either feature.
- [ ] 6. Install the trusted `1.0.0` baseline per user, close the app, connect AC power, and confirm the updater’s same-volume and free-space checks pass. **Expected:** baseline launch works and the default budget of twice the payload plus 500 MB is available.

Machine/build: __________  Updater commit: __________  Date: __________

## B. Set values and verify the baseline

Open **unelevated Windows PowerShell** and replace all four placeholders:

```powershell
$Updater = "<PATH-TO-INTEGRATED-UPDATER-CLI>"
$ManifestUrl = "<VALID-HTTPS-TEST-MANIFEST-URL>"
$DataFile = "<PATH-TO-TEST-USER-DATA>"
$Evidence = "$env:USERPROFILE\Desktop\updater-test-evidence"

if (-not (Test-Path -LiteralPath $Updater -PathType Leaf)) { throw "Updater CLI not found" }
if (-not (Test-Path -LiteralPath $DataFile -PathType Leaf)) { throw "User-data file not found" }
New-Item -ItemType Directory -Force -Path $Evidence | Out-Null
```

- [ ] 7. Run the block above. **Expected:** no error; the CLI and data file exist. If either throw occurs, stop and correct the integration or placeholder.

Capture the native exit code immediately, before any formatting cmdlet:

```powershell
$BaselineJson = & $Updater status --json
$BaselineExit = $LASTEXITCODE
$BaselineJson | Out-File "$Evidence\baseline-status.json"
if ($BaselineExit -ne 0) { throw "Baseline status failed with exit code $BaselineExit" }
$Baseline = ($BaselineJson | Out-String) | ConvertFrom-Json
$BaselineReleaseId = $Baseline.active.release_id
$BaselineVersion = $Baseline.active.version
if ($BaselineVersion -ne "1.0.0") { throw "Unexpected baseline version $BaselineVersion" }
if ($BaselineReleaseId -notmatch '^[0-9a-f]{64}$') { throw "Invalid baseline release ID" }
$BeforeHash = (Get-FileHash -LiteralPath $DataFile -Algorithm SHA256).Hash
$BeforeHash | Out-File "$Evidence\user-data-before.sha256"
```

- [ ] 8. Run the baseline block. **Expected:** exit code `0`, version `1.0.0`, a 64-character lowercase hex release ID, and a saved user-data hash. The JSON contract is a top-level `active` object containing `version` and `release_id`.
- [ ] 9. Launch the baseline app normally. **Expected:** the test app opens and its existing settings and user data are readable.

## C. Install the real signed update

```powershell
$UpdateJson = & $Updater update --manifest-url $ManifestUrl --json
$UpdateExit = $LASTEXITCODE
$UpdateJson | Out-File "$Evidence\update-report.json"
$UpdatedStatusJson = & $Updater status --json
$UpdatedStatusExit = $LASTEXITCODE
$UpdatedStatusJson | Out-File "$Evidence\updated-status.json"
if ($UpdatedStatusExit -ne 0) { throw "Updated status failed with exit code $UpdatedStatusExit" }
if ($UpdateExit -ne 0) { throw "Update failed with exit code $UpdateExit; follow section F" }
$UpdateReport = ($UpdateJson | Out-String) | ConvertFrom-Json
$Updated = ($UpdatedStatusJson | Out-String) | ConvertFrom-Json
if ($UpdateReport.status -ne "Updated") { throw "Unexpected update status $($UpdateReport.status)" }
if ($Updated.active.version -ne "2.0.0") { throw "Unexpected updated version $($Updated.active.version)" }
if ($Updated.active.release_id -eq $BaselineReleaseId) { throw "Release ID did not change" }
$AfterUpdateHash = (Get-FileHash -LiteralPath $DataFile -Algorithm SHA256).Hash
$AfterUpdateHash | Out-File "$Evidence\user-data-after-update.sha256"
if ($AfterUpdateHash -ne $BeforeHash) { throw "User data changed during update" }
```

- [ ] 10. Run the update block. **Expected:** update exit code `0`, report status `Updated`, independent status exit code `0`, active version `2.0.0`, a new verified release ID, and an unchanged user-data hash.
- [ ] 11. Launch version `2.0.0` normally. **Expected:** the app opens, settings and user data still work, and the baseline release remains retained.
- [ ] 12. Recheck the Windows Security and Windows Update states recorded in section A. **Expected:** every state matches baseline; no exclusion, elevated ownership change, or certificate exception was added.

## D. Restore and verify the baseline release

```powershell
$RollbackJson = & $Updater rollback --release-id $BaselineReleaseId --json
$RollbackExit = $LASTEXITCODE
$RollbackJson | Out-File "$Evidence\rollback-report.json"
$RollbackStatusJson = & $Updater status --json
$RollbackStatusExit = $LASTEXITCODE
$RollbackStatusJson | Out-File "$Evidence\rollback-status.json"
if ($RollbackStatusExit -ne 0) { throw "Rollback status failed with exit code $RollbackStatusExit" }
if ($RollbackExit -ne 0) { throw "Rollback failed with exit code $RollbackExit; follow section F" }
$RollbackReport = ($RollbackJson | Out-String) | ConvertFrom-Json
$RolledBack = ($RollbackStatusJson | Out-String) | ConvertFrom-Json
if ($RollbackReport.status -ne "RolledBack") { throw "Unexpected rollback status $($RollbackReport.status)" }
if ($RolledBack.active.version -ne $BaselineVersion) { throw "Rollback version mismatch" }
if ($RolledBack.active.release_id -ne $BaselineReleaseId) { throw "Rollback release ID mismatch" }
$AfterRollbackHash = (Get-FileHash -LiteralPath $DataFile -Algorithm SHA256).Hash
$AfterRollbackHash | Out-File "$Evidence\user-data-after-rollback.sha256"
if ($AfterRollbackHash -ne $BeforeHash) { throw "User data changed during rollback" }
```

- [ ] 13. Run the rollback block. **Expected:** rollback exit code `0`, report status `RolledBack`, independent status exit code `0`, and exact baseline version and release ID.
- [ ] 14. Compare the three saved hashes and launch the restored app. **Expected:** all hashes equal `$BeforeHash`; the baseline app and its data work normally.
- [ ] 15. Recheck section A security states one final time. **Expected:** all match the original baseline.

## E. If a sharing or antivirus-style lock occurs

- [ ] 16. Save the sanitized report and record `operation`, `kind`, and `attempts`. Close the test app and any approved test helper holding the pointer, wait two minutes, and retry the update once. **Expected:** the default policy makes at most three attempts per call with 50 ms and 100 ms backoff; persistent locks return an error.
- [ ] 17. Record the holder only if Windows or the owner can identify it reliably. **Expected:** no claim that `ERROR_LOCK_VIOLATION` proves antivirus causation, and no Defender exclusion, disabled protection, or elevation used as a workaround.

Do not deliberately corrupt files or disable antivirus to force this case. Fake tests cover the error paths; this owner test observes real behavior only.

## F. Failure recovery and sign-off

- [ ] 18. If status is `RolledBack`, repeat the independent status and hash checks in section D. **Expected:** exact baseline version, release ID, and user-data hash.
- [ ] 19. If status is `Failed` or active state is unknown, do not launch the app. Run the section D rollback command once. **Expected:** verified baseline restoration; if it fails, reinstall the trusted baseline and restore data only from the section A backup.
- [ ] 20. If a signature, hash, version, or user-data check fails, stop using the endpoint and preserve the sanitized evidence. **Expected:** no further update attempts until the cause is reviewed; suspected key compromise follows `SIGNING.md`.
- [ ] 21. Save the reports and hashes in `$Evidence`, redacting URL query strings and personal paths before sharing. **Expected:** no private keys, seeds, passphrases, URL credentials, or CI secrets in evidence.
- [ ] 22. Mark the overall result only after every applicable expected result is observed: **PASS / FAIL / BLOCKED** (circle one). Owner initials and date: __________

Keep the baseline and latest successful release until the owner accepts the result. Use the supported uninstaller and approved retention cleanup afterward; do not delete unrelated files.
