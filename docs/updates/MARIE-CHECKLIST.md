# Marie’s Updater runtime checklist — Windows 11

**Execution status: NOT RUN. Every item is unchecked.** Marie performs these steps locally on her test PC; do not automate her active desktop. Network example steps can run with the current crate. Update and Settings steps are **BLOCKED** until an integrated test CLI, production HTTPS/range adapter, automatic scheduling service, and Settings page are supplied.

Use a per-user test app, disposable test keys, and an owner-controlled valid-HTTPS endpoint. Back up user data first. Keep Windows Update, Defender, SmartScreen, Secure Boot, TPM, and application control in their normal states. Never put private keys, signed URL query strings, or release binaries in evidence or Git.

## A. Record the baseline

- [ ] 1. Run `winver` and record the Windows build, app build, updater commit, and date. Install the trusted `1.0.0` test baseline and record its version, release ID, and user-data SHA-256. **Expected:** the baseline opens and the backup restores successfully.
- [ ] 2. Record the current metered state of every test network and VPN profile. **Expected:** the original states are documented so Marie can restore them exactly afterward.

Machine/build: __________  App build: __________  Updater commit: __________  Date: __________

## B. Check real Windows connection-cost detection

Run from the repository root in unelevated PowerShell. The live example may send a DNS query for `example.com`:

```powershell
cargo run --locked --manifest-path apps/network/Cargo.toml --example inspect
```

- [ ] 3. On a known unmetered test connection, run the command twice. **Expected:** both samples print `metered=Unmetered` only when every internet-capable profile is unrestricted and has no roaming, data-limit, or background restriction. If the result is `Unknown`, automatic updates must defer and the printed issue must be recorded; do not mark this step passed.
- [ ] 4. Enable **Windows Settings > Network & internet > Wi-Fi > [test network] Properties > Metered connection**, then rerun the command and attempt an automatic update. **Expected:** the sample prints `metered=Metered`; scheduling returns `ScheduleBlock::MeteredNetwork`, starts no payload download, and leaves the active version/release ID unchanged.
- [ ] 5. With an owner-approved second test profile or VPN, make one profile restricted and another unrestricted. **Expected:** the aggregate is `Metered`; an unrestricted preferred profile or VPN does not hide the restricted profile. If this configuration cannot be created safely, mark **BLOCKED**, not passed.
- [ ] 6. Only if an isolated test configuration can leave no suitable internet profile without disrupting Marie’s normal connection, rerun the command and attempt an automatic update. **Expected:** `metered=Unknown` and the attempt defers. Otherwise mark **BLOCKED** and do not disconnect the normal connection. Restore every original network setting from step 2.

## C. Check the real delta, resume, and fallback flow

Publish signed `1.0.0` and `2.0.0` test releases with shared file content. Place the `2.0.0` sidecar at the manifest URL path plus `.delta`, preserving the query string. Use endpoint logs and independent whole-file hash verification; do not estimate bandwidth savings.

- [ ] 7. Install `1.0.0`, then accept `2.0.0` on a known unmetered, non-gaming connection. **Expected:** the report says delta verified, the endpoint receives only missing ranges plus manifest/notes/sidecar traffic, and no full payload URL is fetched. Independent status reports exactly `2.0.0`, every payload hash passes, user data is unchanged, and `delta-cache` is empty after healthy activation.
- [ ] 8. Interrupt the endpoint after one chunk completes and also fail full download so the attempt cannot hide the interruption with fallback. Retry the same target after restoring range service. **Expected:** attempt one leaves `1.0.0` active and one target cache; attempt two re-hashes and reuses the completed chunk, does not request that range again, and succeeds without a full-file fetch when delta recovery succeeds. The cache is empty afterward.
- [ ] 9. Tamper with the sidecar without re-signing it, then retry. **Expected:** `DeltaFallback` is reported, no chunk range is accepted, clean staging restarts with full download, and activation occurs only after every signed full-file hash and the complete payload pass.
- [ ] 10. Use a valid sidecar with a transport that does not support ranges. **Expected:** the affected file uses verified full-download fallback and the report names it. Separately return a truncated or wrong-hash full response. **Expected:** the baseline remains active and no partial output is activated.

## D. Check the Settings “What changed” page

These steps require the integrated Settings page; the current crate supplies only the screen model.

- [ ] 11. Start `2.0.0` with signed notes `Faster startup` and `Clearer settings`. **Expected:** before payload staging, Settings shows **What changed**, the exact current and target versions, those two plain-language changes, **Install update**, and **Not now**.
- [ ] 12. Navigate with Tab and Shift+Tab, activate with Enter and Space, and cancel with Escape. With Narrator enabled, read the page; also check 200% text scaling, contrast, and reduced-motion mode. **Expected:** focus is visible and logical, every version/change/action is announced, no action is pointer-only, and no animation is required. Record any missing integration as **BLOCKED**.
- [ ] 13. Choose **Not now**. **Expected:** no payload staging or activation occurs and independent status remains on `1.0.0`. Retry and choose **Install update**. **Expected:** the verified `2.0.0` becomes active and user data is unchanged.
- [ ] 14. Return a tampered notes response. **Expected:** hash verification fails before the screen or staging appears; the baseline remains active.

## E. Record evidence

- [ ] 15. Save sanitized command output, scheduling decisions, endpoint logs, update reports, independent status, and before/after user-data hashes. Mark each step **PASS / FAIL / BLOCKED / NOT RUN** with the date and builds. **Expected:** no step is marked passed from Linux fakes or MSVC compilation alone, and no secret or signed URL query string appears in evidence.
