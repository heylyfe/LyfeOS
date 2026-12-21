# Advanced Updater owner test list — Windows

**Execution status: NOT RUN. Every item is unchecked.** These steps require the integrated Settings UI, automatic scheduling service, signed release index and delta sidecars, production HTTPS/range adapter, and application health adapter. The crates now integrate delta download and Windows connection-cost sampling, but do not provide all of those application components. Do not mark an item passed from Linux tests or MSVC compilation alone. Marie’s focused runtime list is in [MARIE-CHECKLIST.md](MARIE-CHECKLIST.md).

Use a per-user test app and test keys only. Perform these steps locally on the owner’s Windows 11 PC, never through desktop automation. Keep Windows Update, Defender, SmartScreen, Secure Boot, TPM, and application control in their normal states. Back up user data and record the baseline version, release ID, and user-data SHA-256 before starting.

## A. Channel menu and Settings persistence

- [ ] 1. Open **Settings > Updates**. **Expected:** a readable menu lists **Stable — tested releases**, **Beta — newer previews**, and **Pinned version — one exact semantic version**. Stable is selected and automatic updates are off by default. Keyboard focus and labels are visible; no screenshot is claimed by this document.
- [ ] 2. Select **Beta**, then close and reopen Settings. **Expected:** `updates.channel = beta` persists through the Settings backend and the menu still shows Beta. The signed release index selects the highest beta candidate, not an unsigned URL supplied by the menu.
- [ ] 3. Select **Pinned version**, enter `1.0.0`, and save. **Expected:** `updates.channel = pinned` and `updates.pinned_version = 1.0.0` persist. With `2.0.0` also available, the updater selects exactly `1.0.0` and never substitutes `2.0.0`.
- [ ] 4. Enter `1.0` as a pin. **Expected:** validation rejects it and the previous valid preference remains effective. Restore **Stable** and automatic updates **Off**. **Expected:** both read back correctly after restart.

## B. Gaming and metered-network scheduling

- [ ] 5. Put Resource Engine into its supported gaming test state, or launch the owner-approved game test. Attempt an automatic update. **Expected:** `ScheduleBlock::GamingMode`, no payload download, and unchanged active version/release ID.
- [ ] 6. Leave gaming mode. Open **Windows Settings > Network & internet > Wi-Fi > [test network] Properties** and enable **Metered connection** for the owner-approved test network. Attempt an automatic update. **Expected:** `ScheduleBlock::MeteredNetwork`, no payload download, and unchanged active state.
- [ ] 7. Disable **Metered connection** only if it was originally off, then run the Network inspect example and attempt an automatic update. **Expected:** every internet-capable profile is unrestricted and reports `metered=Unmetered`, so a non-gaming attempt is allowed. If any value or property is unavailable, `metered=Unknown` and the attempt must still defer; record the diagnostic issue rather than marking the unrestricted check passed.
- [ ] 8. Repeat steps 6–7 with an owner-approved VPN or second test profile where supported. **Expected:** any metered or restricted internet-capable profile reports `Metered` and defers even when another profile is unrestricted. Restore every network’s original settings and record the result.

## C. Signed delta, interruption resume, and full fallback

Use an owner-controlled fake HTTPS endpoint with request logging and two signed releases that share most file content. Record endpoint bytes; do not estimate savings.

- [ ] 9. Install baseline `1.0.0`, then accept signed `2.0.0` with its sidecar at the manifest URL path plus `.delta` while idle and known unmetered. **Expected:** the endpoint log contains only missing chunk ranges plus manifest/notes/sidecar traffic; unchanged files and matching old chunks are not downloaded. Independent status verifies `2.0.0` and every whole-file hash, and the target cache is cleared after healthy activation.
- [ ] 10. Interrupt the fake endpoint after at least one chunk has completed and make the attempt fail, then retry the same target. **Expected:** the first attempt leaves the baseline active and one target cache; the completed chunk is re-hashed and reused, the interrupted `.part` file is not trusted, and only remaining ranges are requested. Independent status again verifies the complete file. Low-level output-file resume is tested separately and is not claimed for deleted updater staging directories.
- [ ] 11. In the isolated fake endpoint only, corrupt one cached chunk and retry. **Expected:** the corrupt entry is discarded and fetched again; its hash is checked before assembly. Never corrupt files in the real active release.
- [ ] 12. Remove or invalidate the delta sidecar and retry. **Expected:** the updater uses the full-download fallback and accepts it only after whole-file size and SHA-256 verification. A bad full response leaves the baseline active.
- [ ] 13. Compare endpoint logs and record actual bytes for full and delta paths. **Expected:** report only measured values, with build sizes and test conditions; do not claim a general percentage saving from one fixture.

## D. Post-update health rollback and retention

- [ ] 14. Install a signed test candidate whose injected application health check fails after activation. **Expected:** automatic rollback reports `RolledBack` only after the baseline signature, release ID, payload, and version pass verification again. User data is unchanged.
- [ ] 15. Install healthy `2.0.0` and then healthy `3.0.0`. **Expected:** after each healthy activation, only the active and previous releases remain; the oldest release is removed only after plan validation. The active app and user data work.
- [ ] 16. Use a test policy whose 4 GiB cap is below the two protected releases’ combined size. **Expected:** both active and previous releases remain, and the report shows nonzero `over_cap_bytes`. No protected release is deleted to make the cap look satisfied.

## E. Release-note consent

- [ ] 17. Start an update whose signed `updater/release-notes.txt` says `Faster startup` and `Clearer settings`. **Expected:** Settings shows **What changed**, the exact current/target versions, those two changes, and **Install update** / **Not now** before payload staging or activation. Keyboard focus and a screen reader expose the same fields.
- [ ] 18. Choose **Decline**. **Expected:** no staging directory or activation occurs, independent status remains on the baseline, and user data is unchanged.
- [ ] 19. Retry and choose **Accept**. **Expected:** the verified target installs and reports its actual version. Repeat with a tampered notes response. **Expected:** hash verification fails before the consent UI and before staging.

## F. Key rotation, revocation, and offline recovery

Use disposable test keys generated during an owner-approved offline ceremony. Never place private keys in Git, CI, screenshots, logs, or this checklist.

- [ ] 20. Sign a higher-sequence normal key ring with the current rotation key, adding a new release key while retaining the old one during overlap. **Expected:** clients accept the new sequence and new release key. After overlap, a newer ring revokes the old release key; its otherwise valid old signatures are rejected.
- [ ] 21. Replay the older key ring. **Expected:** sequence validation rejects it and the accepted sequence does not move backward.
- [ ] 22. With disposable test keys only, simulate rotation-key compromise. Sign an emergency ring with `recovery_required = true` using the offline recovery key and a replacement rotation public key. **Expected:** clients verify the pinned recovery key, accept the new rotation key, and reject exposed release keys. A ring signed only by the compromised rotation key is rejected.
- [ ] 23. Record the recovery-key fingerprint through a separate authenticated channel. **Expected:** no private key, seed, passphrase, or recovery phrase appears in evidence. Do not test recovery-key compromise on the owner’s main installation; that path requires an authenticated out-of-band reinstall.

## G. Final evidence

- [ ] 24. Save sanitized Settings read-back, scheduling decisions, endpoint logs, health/rollback reports, retention reports, consent results, and key-ring sequences. **Expected:** versions and release IDs come from independent verification, user-data hashes match baseline, and no secrets or signed URL query strings are included.
- [ ] 25. Mark each item **PASS / FAIL / BLOCKED / NOT RUN** with date, Windows build, app build, and updater commit. **Expected:** no item is marked passed solely because a fake test or MSVC compile-check succeeded.
