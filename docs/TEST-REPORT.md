# Local test report (GitHub Actions paused)

Date: 2026-12-20. GitHub Actions is paused because Marie's included minutes ran out, so every check below ran locally on a Linux machine (Ubuntu 24.04, Rust 1.97 stable, nightly for Miri and AddressSanitizer). **None of this is a Windows runtime result.** The Windows lines are compile checks and lints against the Windows targets, not tests on Windows.

Tree tested: `vibe/main` at `eb0dc93` (2026-12-20 evening rerun, Preview rechecked 2026-12-21), which adds PRs #9 (roadmap only), #50 (Updater delta updates), #60/#61 (Notifications), #62 (Terminal round 3), #63 (Voice wake word), #64 (bug fixes), #65 (syntax highlighting), #66 (Setup) and #67 (Sandbox audit log) to the first sweep's tree (`3ca76e9` plus PRs #52 to #58). The first sweep's numbers are in this file's history.

## How to rerun (on Marie's PC or anywhere)

In Git Bash on Windows, or bash on Linux, from the repository root:

```sh
# one-time tools
rustup target add x86_64-pc-windows-msvc x86_64-pc-windows-gnu
cargo install --locked cargo-deny cargo-audit

# every crate, every check (results in target/local-checks/results.tsv)
scripts/local-checks.sh

# a subset
CRATES="apps/automation apps/network" CHECKS="test test-all clippy" scripts/local-checks.sh
```

On Windows the `test` check is a real Windows run of each crate's tests (Storage, Search and Explorer only build there). On Linux, the `msvc`, `gnu` and `clippy-msvc` checks compile and lint the Windows code without running it.

The script runs these checks, all with `--locked`:

| Check | Command (in each crate directory) |
|---|---|
| test | `cargo test --locked --no-fail-fast` |
| test-all | `cargo test --locked --no-fail-fast --all-features` |
| clippy | `cargo clippy --locked --all-targets --all-features -- -D warnings` |
| fmt | `cargo fmt --check` |
| msvc | `cargo check --locked --all-targets --all-features --target x86_64-pc-windows-msvc` |
| gnu | `cargo check --locked --all-targets --all-features --target x86_64-pc-windows-gnu` |
| clippy-msvc | `cargo clippy --locked --all-targets --all-features --target x86_64-pc-windows-msvc -- -D warnings` |
| deny | `cargo deny --manifest-path Cargo.toml --config <repo>/deny.toml check` |
| audit | `cargo audit --file Cargo.lock --ignore RUSTSEC-2026-0620` |

Other checks in this report:

```sh
# Miri (undefined behaviour in safe and unsafe Rust), per crate
rustup toolchain install nightly --component miri,rust-src
MIRIFLAGS="-Zmiri-disable-isolation -Zmiri-strict-provenance" cargo +nightly miri test --locked

# AddressSanitizer (memory errors and leaks in the Linux-side unsafe code)
RUSTFLAGS="-Zsanitizer=address" cargo +nightly test --locked --target x86_64-unknown-linux-gnu --lib --tests

# Cross-crate smoke test
cd tests/cross-crate-smoke && cargo test --locked
```

## Results per crate

Numbers are tests passed (0 failed everywhere). `fail` means the check reported problems. The notes under the table explain every `fail`.

| Crate | test | test --all-features | clippy | fmt | MSVC check | GNU check | clippy (MSVC) | deny | audit |
|---|---|---|---|---|---|---|---|---|---|
| `apps/jarvis` | 171 | 171 | ok | fail | ok | ok | ok | ok | ok |
| `services/voice` | 76 | 77 | fail | fail | ok | ok | fail | ok | ok |
| `services/voice-espeak` | 3 | 3 | fail | fail | ok | ok | fail | ok | ok |
| `services/voice-tinyasr` | 5 | 5 | fail | fail | ok | ok | fail | ok | ok |
| `apps/jarvis-voice-bridge` | 13 | 13 | ok | ok | ok | ok | ok | ok | ok |
| `apps/jarvis-pill` | 30 | 30 | ok | ok | ok | ok | ok | ok | ok |
| `apps/jarvis-host` | 40 | 40 | ok | ok | fail | ok | fail | ok | ok |
| `apps/storage` | fail | fail | fail | fail | ok | ok | fail | ok | ok |
| `apps/search` | fail | fail | fail | fail | ok | ok | fail | ok | ok |
| `apps/explorer` | fail | fail | fail | fail | ok | ok | fail | ok | ok |
| `crates/design-tokens` | 46 | 46 | fail | fail | ok | ok | fail | ok | ok |
| `crates/syntax-highlight` | 11 | 11 | ok | ok | ok | ok | ok | ok | ok |
| `apps/archive` | 58 | 58 | fail | fail | ok | ok | fail | ok | ok |
| `apps/clipboard` | 66 | 66 | ok | ok | ok | ok | ok | ok | ok |
| `apps/media` | 60 | 60 | ok | ok | ok | ok | ok | ok | ok |
| `apps/notepad` | 204 | 204 | ok | ok | ok | ok | ok | ok | ok |
| `apps/daily-core` | 101 | 102 | ok | ok | ok | ok | ok | ok | ok |
| `apps/calculator` | 1 | 1 | ok | ok | ok | ok | ok | ok | ok |
| `apps/clock` | 8 | 8 | ok | ok | ok | ok | ok | ok | ok |
| `apps/notes` | 2 | 2 | ok | ok | ok | ok | ok | ok | ok |
| `apps/calendar` | 2 | 2 | ok | ok | ok | ok | ok | ok | ok |
| `apps/screenshot` | 66 | 66 | ok | ok | ok | ok | ok | ok | ok |
| `apps/preview` | 78 | 106 | ok | ok | ok | ok | ok | ok | ok |
| `apps/packages` | 46 | 46 | ok | ok | ok | ok | ok | ok | ok |
| `apps/packages-bench` | 16 | 16 | ok | ok | ok | ok | ok | ok | ok |
| `apps/resource-engine` | 16 | 18 | ok | ok | ok | ok | ok | ok | ok |
| `apps/resource-engine-bench` | 8 | 8 | ok | ok | ok | ok | fail | ok | ok |
| `apps/resource-engine-jarvis` | 9 | 9 | ok | ok | ok | ok | ok | ok | ok |
| `apps/settings` | 41 | 41 | ok | ok | ok | ok | ok | ok | ok |
| `apps/automation` | 44 | 51 | ok | ok | ok | ok | ok | ok | ok |
| `apps/updater` | 48 | 48 | ok | ok | ok | ok | ok | ok | ok |
| `apps/updater/swap` | 8 | 8 | ok | ok | ok | ok | ok | ok | ok |
| `crates/clipboard-config` | 3 | 3 | ok | ok | ok | ok | ok | ok | ok |
| `crates/screenshot-config` | 7 | 7 | ok | ok | ok | ok | ok | ok | ok |
| `apps/recovery` | 52 | 52 | ok | ok | ok | ok | ok | ok | ok |
| `apps/audio` | 24 | 24 | ok | ok | ok | ok | ok | ok | ok |
| `apps/network` | 71 | 71 | ok | ok | ok | ok | ok | ok | ok |
| `apps/sandbox` | 47 | 47 | ok | ok | ok | ok | ok | ok | ok |
| `apps/workspaces` | 71 | 71 | ok | ok | ok | ok | ok | ok | ok |
| `tests/cross-crate-smoke` | 1 | 1 | ok | ok | ok | ok | ok | ok | ok |
| `apps/notifications` | 23 | 23 | ok | ok | ok | ok | ok | ok | ok |
| `apps/setup` | 41 | 41 | ok | ok | ok | ok | ok | ok | ok |
| `apps/launcher` | 25 | 25 | ok | ok | ok | ok | ok | ok | ok |
| `apps/setup/launcher` | 3 | 3 | ok | ok | ok | ok | ok | ok | ok |
| `apps/setup/cli` | 10 | 10 | ok | ok | ok | ok | ok | ok | ok |
| `apps/setup/pack` | 1 | 1 | ok | ok | ok | ok | ok | ok | ok |
| `apps/vault-mcp` | 25 | 25 | ok | ok | ok | ok | ok | ok | ok |
| `apps/sketch` | 60 | 60 | ok | ok | ok | ok | ok | ok | ok |
| `apps/helper` | 3 | 3 | ok | ok | ok | ok | ok | ok | ok |
| `apps/session` | 9 | 9 | ok | ok | ok | ok | ok | ok | ok |
| `apps/control-centre` | 3 | 3 | ok | ok | ok | ok | ok | ok | ok |
| `apps/automation/app` | 1 | 1 | ok | ok | ok | ok | ok | ok | ok |
| `apps/automation/macros` | 7 | 7 | ok | ok | ok | ok | ok | ok | ok |
| `apps/browser-setup` | 4 | 4 | ok | ok | ok | ok | ok | ok | ok |
| `apps/review` | 9 | 9 | ok | ok | ok | ok | ok | ok | ok |
| `apps/updater/app` | 2 | 2 | ok | ok | ok | ok | ok | ok | ok |
| `apps/weather` | 6 | 6 | ok | ok | ok | ok | ok | ok | ok |
| `apps/workspaces/app` | 12 | 12 | ok | ok | ok | ok | ok | ok | ok |
| `services/voice-transcribe` | 10 | fail | fail | ok | fail | fail | fail | ok | ok |
| `apps/mail` | 41 | 41 | ok | ok | ok | ok | ok | ok | ok |
| `apps/dictation` | 17 | 19 | ok | ok | ok | ok | ok | ok | ok |
| `apps/packages/app` | 4 | 4 | ok | ok | ok | ok | ok | ok | ok |
| `apps/settings/app` | 5 | 5 | ok | ok | ok | ok | ok | ok | ok |
| `apps/desktop-agent` | 84 | 84 | ok | ok | fail | ok | fail | ok | ok |
| `third_party/echo-gate` | 44 | 44 | ok | fail | ok | ok | ok | ok | ok |
| `apps/terminal` (C++) | 10 CTest suites | n/a | GCC `-Wall -Wextra -Werror`: ok | n/a | not run (no MSVC here) | n/a | ASan+UBSan: 0 errors | n/a | n/a |

Notes:

1. **Storage, Search, Explorer**: `test`, `clippy` and `fmt` fail on Linux because these crates use Windows APIs (`std::os::windows`) and don't build there. They compile cleanly for MSVC and GNU. `clippy-msvc` reports 16, 18 and 35 style lints (for example `too_many_arguments`, `cloned_ref_to_slice_refs`), and no correctness lints. Marie maintains these on her PC, so they are reported here, not changed.
2. **clippy and fmt** (Voice crates, design tokens, Archive, JARVIS fmt): these are older style lints and formatting differences, already report-only in CI. None is a correctness lint. Nothing was reformatted, to keep the open PRs mergeable.
3. **Resource Engine bench `clippy-msvc`**: 3 style lints in its Windows sensor code (`field_reassign_with_default` and similar).
4. **Voice `deny`/`audit`**: fixed. The optional `rustpotter-provider` wake-word feature (Rustpotter 3.0.2 → `candle-core` 0.2.2 → `zip` 0.6.6 RUSTSEC-2026-0367/0368/0369/0429/0545/0548 and `memmap2` 0.7.1 RUSTSEC-2026-0186, no upstream fix) was removed and replaced with an in-tree template wake word with no dependencies. See the table below.
5. **Preview `deny`/`audit`**: fixed. PR #23's head `fc7d338` (Windows CI green in [run 50662131386](https://github.com/heylyfe/LyfeOS/actions/runs/50662131386): 66/66 worker and 77/77 UI tests) was merged on 2026-12-21 and still had 15 vulnerabilities: `zip` 2.2.0 (7), `tar` 0.4.43 (2), `serde_json` 1.0.132 (3), `quick-xml` 0.37.5 (2) and `sevenz-rust` 0.6.1 (1, no fix). PR #70 moves to `zip` 9.10, `tar` 0.4.47, `serde_json` 1.0.157, `quick-xml` 0.41 and `sevenz-rust2` 0.28 (as Archive did in PR #55); all nine checks now pass. Windows has not run this new dependency set yet.
6. **RUSTSEC-2026-0620** (`curve25519-dalek` 4.1.3, via `ed25519-dalek` 2.2 in Updater, Recovery and Automation) is ignored with a reason in `deny.toml` and the script. The wrong results happen only in the AVX-512 backend, which 4.x selects only when built with a **nightly** compiler. LyfeOS builds with stable. The real fix (`curve25519-dalek` 5.1) needs `ed25519-dalek` 3. That's a follow-up, and until then don't build those crates with nightly.

**Thirty-third pass (2026-12-23):** the 47 crates that #154 touches or that depend on them, on the merged tree. Only the known failures below: Archive, Desktop Agent, JARVIS, JARVIS host, the Resource Engine bench and design-tokens (its hidden lints are clean). The 29 packed apps, Setup, its launcher and Dictation link for `x86_64-pc-windows-gnu`. Session's 14 tests also pass as Windows programs in Wine 9; on Linux only 9 of them run. Nothing ran on real Windows.

**Thirty-second pass (2026-12-23):** the 46 crates that #152 touches or that depend on them, on the merged tree with the direct fixes. Only the known failures below: Archive, Desktop Agent, JARVIS, JARVIS host, the Resource Engine bench and design-tokens (its hidden lints are clean). The 28 packed apps, Setup, its launcher and Dictation link for `x86_64-pc-windows-gnu`. Nothing ran on real Windows.

**Thirty-first pass (2026-12-23):** the 38 crates that #153 touches or that depend on them, on the merged tree with the direct fixes. Only the known failures below: Archive (clippy, fmt, clippy-msvc), Desktop Agent and JARVIS host (MSVC checks, `ring` needs the Windows SDK), JARVIS (fmt) and the Resource Engine bench (clippy-msvc). The 28 packed apps, Setup, its launcher and Dictation link for `x86_64-pc-windows-gnu`. Nothing ran on real Windows.

**Thirtieth pass (2026-12-23):** PRs #138, #148, #150 and #151, plus #132, #136, #137 and #139 to #144 that other threads had merged. 49 crates were checked again, with new rows for Automation's window and macros, Browser setup, Review, Updates, Weather, Workspaces' window and the transcribe worker. The only new `fail` cells are `services/voice-transcribe`: its C++ code needs the Vulkan SDK (`test-all`, `clippy` with all features), `g++` for mingw and MSVC, none of which are on this machine. Its default tests and default clippy pass. All 28 packed apps, Setup, its launcher and Dictation were linked for `x86_64-pc-windows-gnu`. Mail, Workspaces, Review and the Notepad board were used in Wine. The Tern panel's own tests need Tern and were not run again. Nothing ran on Windows.

**Twenty-ninth pass (2026-12-22):** PR #133 (Mail). Mail and the 39 crates that share changed code were checked again; the only failures are the known ones. The 22 packed apps, Setup and Dictation were linked for `x86_64-pc-windows-gnu`. Mail was used in Wine with a fake mail server over an unencrypted test connection; Control Centre was opened there too. Nothing ran on Windows or with a real mailbox.

**Twenty-eighth pass (2026-12-22):** PRs #126 to #131. The 21 packed apps and Dictation were linked for `x86_64-pc-windows-gnu`, and the new windows were opened in Wine.

**Twenty-seventh pass (2026-12-21):** PR #125, new rows for Helper and Control Centre. The 15 packed apps were linked for `x86_64-pc-windows-gnu`.

**Twenty-sixth pass (2026-12-21):** PR #124. The 13 packed apps, Setup and its launcher were also linked for `x86_64-pc-windows-gnu`; see the pass note in VIBE-MAIN.md.

**Twenty-fifth pass (2026-12-21):** PRs #116 to #123. `apps/desktop-agent` includes `tests/security.rs` from the security review (#123); the session and security tests passed 60 of 60 runs each. No new failures: the `fail` cells are the ones explained below and above.

**Twenty-fourth pass (2026-12-21):** `apps/jarvis-host` MSVC check and MSVC clippy now stop at `ring` too, because PR #114 links `desktop-agent` (and its `ureq`/rustls stack) into the host; same Windows SDK limit as Desktop Agent. `apps/jarvis-host/tests/desktop_risky.rs` is timing-sensitive (about 1 failure in 20 runs, `"peer gone"` at shutdown, after its safety assertions).

**Twenty-first pass (2026-12-21):** new rows for Vault MCP, Sketch, Desktop Agent and the vendored Echo gate. Expected failures that are not code bugs: `apps/desktop-agent` MSVC check and MSVC clippy (its `ureq` TLS stack uses `ring`, which compiles C and needs the Windows SDK headers; this Linux machine has none, so check it on Marie's PC); `third_party/echo-gate` fmt (vendored upstream code, kept close to upstream). The GNU Windows checks now use `gcc-mingw-w64-x86-64`, installed here for `ring`. The Echo gate's parity tests need Echo's 11 MB `gate_cases.json`, which stays out of Git; `scripts/local-checks.sh` points `ECHO_GATE_FIXTURE` at Cargo's copy from the pinned git dependency (PR #110).

Unmaintained-crate notices (no fix available, reported by `cargo audit` as warnings): `bincode` and `rustybuzz` (Preview), `ttf-parser`, `zbus_names`, `zvariant`, `zvariant_derive` (Clipboard's and Preview's UI stacks, Linux-only accessibility parts).

**Evening rerun (2026-12-20, `7bacc96`):** the sweep found one new break. PR #50 made `updater-core` depend on `resource-engine` and `network-diagnostics`, so Recovery's lock file (Recovery reaches the Updater by path) went stale and every `--locked` Recovery build failed. Fixed on vibe/main in `7bacc96` (lock additions only); Recovery passes all nine checks with 50 tests. Voice now passes `deny` and `audit` (PR #63). After PRs #66 and #67, the same thing happened to Setup (it also reaches `updater-core` by path): fixed in `e323964` (lock additions only), after which Setup passes all nine checks. PR #66's second commit (stable launcher) needed one more one-line lock fix (`bdf15c1`); Setup's bug-hunt fixes (PR #68) brings Setup to 22 tests; PR #69 (`2212641`) adds `setup.exe` (`apps/setup/cli`), the pack builder (`apps/setup/pack`) and the checker, bringing Setup to 31 tests. Setup, the launcher (3 tests), the setup command (3) and the pack builder (1) pass all nine checks. PR #71 (`7cd94c6`, rose welcome and update screen) brings Setup to 34 tests and the setup command to 6; all four Setup crates still pass all nine checks. PRs #78 (Network history) and #77 (Terminal agent runner) followed (`337a9e7`): Network 49 tests and every crate that uses it (Resource Engine, Automation, Updater, Recovery, the four Setup crates, the smoke test, Resource Engine JARVIS) pass all nine checks; Terminal passes 10/10 CTest suites with GCC `-Wall -Wextra -Werror` and under ASan+UBSan. Sandbox passes all nine with 47 tests (PR #67 adds the torn-line test). Every other result is unchanged from the first sweep.

## Fixed by this sweep (draft PRs against vibe/main)

| PR | Problem found | Fix |
|---|---|---|
| #52 | The cross-crate smoke test could not resolve: Automation and Sandbox pinned `serde =1.0.210`/`serde_json =1.0.128`, while Resource Engine bench, JARVIS adapter, Packages bench and Voice pin `=1.0.230`/`=1.0.157`. So Automation could not be linked into the same binary as Resource Engine/JARVIS. The old pin also carried the 3 `serde_json` advisories. | Aligned pins, SBOM and THIRD_PARTY updated |
| #55 | Archive: `zip` 4.6.1 (6 advisories) and `sevenz-rust` 0.6.1 (path traversal, unmaintained). Archive never called the affected functions, but shipped them. | `zip` 9.10, `sevenz-rust2` 0.28 (maintained fork); 36 tests pass; `cargo audit` clean |
| Wake-word PR | Voice wake word: Rustpotter 3.0.2 (unmaintained since 2023) pulled `candle-core` 0.2.2 → `zip` 0.6.6 and `memmap2` 0.7.1 (7 advisories, no fix) and `paste` (unmaintained) | Removed Rustpotter, `half` pin and the `rustpotter-provider` feature; new `TemplateWakeWord` (MFCC + DTW, std only, still off by default); 9 new tests; `cargo audit` and `cargo deny` clean |
| #56 | Voice crates and both workers: `serde_json` 1.0.149 (stack overflow on untrusted input; the workers parse JSONL from their parent) | `serde_json` 1.0.157 |
| #107 | Sketch: `zip` 9.0.0 (RUSTSEC-2026-0548, `ZipStreamReader` trusts local-header names; Sketch only uses `ZipArchive`) | `zip` 9.10.0, the Preview pin; 59 tests, deny and audit pass |
| #110 | Desktop Agent and Echo gate: `cargo deny` rejected Echo's pinned git source; 11 Echo gate parity tests panicked without their out-of-Git fixture | `deny.toml` allows exactly `github.com/deegolol/echo`; local-checks.sh finds the fixture in Cargo's git checkout; 44 tests pass |
| #70 | Preview (after merging PR #23 `fc7d338`): `zip` 2.2.0, `tar` 0.4.43, `serde_json` 1.0.132, `quick-xml` 0.37.5 and `sevenz-rust` 0.6.1 (15 advisories; Preview parses untrusted files) | `zip` 9.10, `tar` 0.4.47, `serde_json` 1.0.157, `quick-xml` 0.41 (entity references resolved in `XmlCursor`, new test), `sevenz-rust2` 0.28 |

## Licences (cargo deny)

Every crate passes the licence check. GPL appears only in the eSpeak NG worker (`espeak-ng*` crates) and the TinyASR worker (`tinyasr`), which are separate processes as decided. `deny.toml` allows GPL only for those five crates by name, so GPL anywhere else fails the check. Sources: crates.io only, with no git dependencies.

## Secrets and binaries

- All tracked files on vibe/main: no forbidden extensions (executables, DLLs, models, disk images, keys, audio, `.env`), no file over 500 KB, and no binary content (`file --mime`).
- Secret patterns (AWS, GitHub, OpenAI-style, Slack, Hugging Face tokens, private-key blocks) across the tree **and the whole history of every branch**: the only hits are deliberate fake test strings in the Clipboard and Terminal redaction tests (`ghp_abc...`, `-----BEGIN PRIVATE KEY-----\nabc123`).
- No blob over 1 MB anywhere in history.

## Miri (undefined behaviour)

| Crate | Tests that ran under Miri | Undefined behaviour | Not runnable under Miri |
|---|---|---|---|
| `crates/design-tokens` | 17 | none | — |
| `crates/clipboard-config` | 3 | none | — |
| `apps/resource-engine` | 16 | none | — |
| `apps/network` | 35 | none | — |
| `apps/audio` | 24 | none | — |
| `apps/sandbox` | 46 | none | — |
| `apps/workspaces` | 14 | none | `layout_props` property tests: too slow under Miri (stopped after 20 min) |
| `apps/recovery` | 42 | none | journal tests that `fsync` a directory (Miri doesn't support it) |
| `apps/packages` | 40 | none | tests that spawn a real process |
| `apps/automation` | 35 | none | tests that spawn real worker processes |
| `apps/jarvis` | 76 | none | `sysconf` and process tests; 2 tool-runtime tests fail only because Miri runs ~100x slower than their 150 ms wall-clock budget |
| `apps/settings`, `apps/updater` | 0 | none | every test binary stops at the first directory `fsync` |

Almost all `unsafe` code in LyfeOS is Windows FFI (Win32/COM calls in Storage, Search, Explorer, Clipboard, Audio, Network, Workspaces, Sandbox and Resource Engine bench). Miri can't run foreign calls, so it covers the platform-independent logic and every dependency used there.

## AddressSanitizer (Linux-side unsafe code)

| Crate | Tests | ASan/LSan errors |
|---|---|---|
| `services/voice` (process-tree code) | 65 | 0 |
| `apps/jarvis` (diagnostics `sysconf`) | 118 | 0 |
| `apps/automation` (process groups, workers) | 44 | 0 |
| `apps/sandbox` | 46 | 0 |
| `apps/archive` | 36 | 0 |
| `apps/clipboard` | 44 | 0 |

## Cross-crate smoke test

`tests/cross-crate-smoke` runs one scenario on fakes only. A game session's network goes from good to bad. Automation's network trigger fires once, on the edge. JARVIS proposes a plan through Automation's JARVIS adapter: the dry run is executable, but no worker starts, and the audit log shows a dry run and no run. The Resource Engine network adapter reads the same health without probing again. The Resource Engine policy replay moves JARVIS to core-only for the game, refuses to reload the specialist model during the game, and returns to normal afterwards. It passes on Linux, and compiles and lints clean for MSVC. Writing it found the pin conflict fixed in PR #52.

## Still needs Marie's PC

- `scripts/local-checks.sh` on Windows (this is the real Windows test run for every crate, including Storage, Search and Explorer).
- The per-app owner checklists (`docs/*/OWNER-TEST*.md`, `WINDOWS-TEST.md`).
- Preview: one Windows run of the PR #70 dependency set (the Windows CI run that passed used the older dependencies), plus the owner runbook in `docs/preview/`.
