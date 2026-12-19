# Live storage feed integration — 2026-12-19

**Incomplete.** Hidden startup passes the 10 MB working-set target. Warm idle
after dismissal exceeds it. Independent correctness re-review and Explorer
automatic invocation remain open. No Explorer source files changed.

The current candidate is D:\LyfeOS\build\livefeed-1751\Search-live-dismissal.zip,
564366 bytes, SHA-256 6ED805E26B88CFA3984A87E407F54826414197DFCEED2AF35D364C8DCED041B7.
262 tests passed across storage (47), Search library (128), binary (80),
ranking (5) and two offscreen lifecycle regressions. Both release builds and
the NTFS denial/replacement script passed. The extracted ZIP verified an unchanged
snapshot hash and generation, storage source, quarterly-live.txt and EXIT 0.
Its three pre-query smoke samples were 9674752 bytes each.

## Current process measurements

| State | Working set bytes | Private commit bytes |
|---|---:|---:|
| Hidden startup | 8859648–8876032 | 1605632–1626112 |
| Active results retained | 30109696–30142464 | 8880128–8904704 |
| Warm idle after dismissal | 27262976–27361280 | 6520832–6692864 |

Three fresh launches per state with tray, recent, history and Everything off.
Process.Refresh, WorkingSet64 and PrivateMemorySize64 sampled at 1, 2 and 3
seconds. CIM parent traversal found no descendants in all 27 samples, so root
and tree totals matched. No trimming. The earlier results-loaded scenarios
below measure active results only.

The offscreen script sends WM_HOTKEY to its own hidden launcher. It exercises
toggle, show, real child controls, search and hide while suppressing desktop
presentation, physical focus and global hotkey registration. It asserts Storage
and the expected title, waits 500 ms, toggles again and verifies hidden state,
empty query and zero rows. The dismissal marker follows generation cancellation,
result cleanup, back-buffer destruction, icon worker retirement and release of
the catalog when history is disabled. Sampling starts after 500 ms of settling
plus the stated offsets. No visible presentation or physical hotkey was tested.

A diagnostic build with shell icon requests disabled measured 11837440–12484608
bytes after dismissal versus 27746304–27865088 with icons before catalog release.
Shell icon work accounts for much of the observed difference. Removing it alone
still missed the target. The candidate keeps shell icons. Releasing the untracked
catalog saved additional memory at the cost of reloading it on next show.
The OS and application portions of the remaining resident pages are unresolved.

The tests cover hotkey-first and script-first initialization, one control set,
repeated hide/show, on-disk activation and query history, and clearing history.
They use isolated history and a fixture app without executing it. Reopening
repopulates empty-query rows. A fresh or cleared history yields none.

## Current verification commands

PowerShell 7 from repository root with user TEMP on NTFS. The active fixture
copies the config and moves the initial four-second wait immediately before quit.
Use the fixture printed by live-feed.ps1 when repeating the measurements.

~~~powershell
$d='D:/LyfeOS/build/livefeed-1751'
$env:CARGO_TARGET_DIR=$d
$env:CARGO_INCREMENTAL='0'
cargo test --offline --manifest-path apps/storage/Cargo.toml --lib
cargo test --offline --manifest-path apps/search/Cargo.toml --lib --bin lyfe-search --test ranking_edges
cargo test --offline --manifest-path apps/search/Cargo.toml --test gui deferred_
cargo build --release --offline --manifest-path apps/storage/Cargo.toml --bin storage-feed --bin storage-cli
cargo build --release --offline --manifest-path apps/search/Cargo.toml
& apps/search/scripts/feed-acl.ps1 "$d/release"
& apps/search/scripts/live-feed.ps1 "$d/dismissal-smoke" "$d/release/storage-cli.exe"
$f="$env:TEMP/feed-af2c7438-d12c-4d7e-996b-6d9f2158e8f9"
$exe="$d/dismissal-smoke/lyfe-search.exe"
$s='apps/search/scripts/idle-feed.ps1'
& $s -Fixture $f -Binaries $exe -AfterDismissal | Export-Csv "$d/idle-dismissed.csv"
& $s -Fixture $f -Binaries $exe | Export-Csv "$d/idle-start.csv"
& $s -Fixture "$f/active" -Binaries $exe | Export-Csv "$d/idle-active.csv"
~~~

## Coordinator handoff

Explorer main.rs App::new currently loads D:\LyfeOS\cache\explorer-demo.snap.
After successful load, an opted-in worker can call lyfe_storage::feed::export
with that cache path, the configured private destination and a shutdown cancellation
callback. Repeat only after successful cache saves if refresh is wired later.
Keep export off the UI thread and surface failure without invalidating the cache.
No Explorer files changed. Until then use the on-demand command in STORAGE_ADAPTER.md.
## Historical startup comparison at 13d2ecb

The new candidate D:\LyfeOS\build\livefeed-1751\Search-live-idle.zip is
558450 bytes, SHA-256 EFE2364107CB152ECC0C9559FE36C8248E507DE657BC08963F6647AD8F3240C6.
The extracted ZIP passed live-feed.ps1 with storage, quarterly-live.txt and EXIT 0.
WorkingSet64 was 9654272 bytes at all three smoke samples. The same test commands
above passed 44 storage, 122 Search library (one new deferred catalog test),
80 binary and 5 ranking tests. No interactive desktop testing.

Search production sources were identical at 1cd41bc and 526a250. The integration
added an engine test only. The original scripted startup populated the empty view
and rendered offscreen before input. Deferring controls and initial results alone
measured 9785344–10567680 bytes across three launches. Deferring catalog loading
as well brought every pre-query sample below 10000000 bytes. This moves work to
first use. Normal hide also releases the drawing buffer. The icon worker was
already lazy. No process trimming, forced cache eviction or accounting changes.

Each cell below gives the min–max bytes across three new processes sampled at
1, 2 and 3 seconds, including first launch and two repeat launches. OS caches
were uncontrolled. Each root was lyfe-search.exe. CIM parent traversal found
zero descendants in every sample, so process and entire tree totals coincide.
Private means PrivateMemorySize64 (private commit). The PowerShell driver is
external. All runs used the same fixture, hidden script and disabled tray,
history, recent and Everything. The second scenario moved the initial wait
after the result assertions, retaining query/results and offscreen rendering
resources. It exceeds the target. This is not a measurement after a visible
window was dismissed. Script and shell icon costs were not individually isolated.

| State | Build | Working set bytes | Private bytes |
|---|---|---:|---:|
| Startup | 1cd41bc | 12623872–12660736 | 4435968–4460544 |
| Startup | 526a250 | 12627968–12656640 | 4448256–4472832 |
| Startup | candidate | 8839168–8851456 | 1613824–1622016 |
| Results loaded | 1cd41bc | 30044160–30142464 | 8773632–8916992 |
| Results loaded | 526a250 | 30130176–30162944 | 8904704–8929280 |
| Results loaded | candidate | 30109696–30199808 | 8888320–8941568 |

PowerShell 7 reproduction from repository root using the retained fixture
and extracted packages (smoke is 526a250, smoke2 is the new candidate).
The baseline source was exported via git archive -o "$d/base.zip" 1cd41bc apps/search
and expanded to "$d/base". Each CSV records raw root and tree samples.

~~~powershell
$d='D:/LyfeOS/build/livefeed-1751'
$env:CARGO_TARGET_DIR=$d
$env:CARGO_INCREMENTAL='0'
$env:TEMP=$d
$env:TMP=$d
cargo build --release --offline --manifest-path "$d/base/apps/search/Cargo.toml" --target-dir "$d/base-target"
cargo build --offline --release --manifest-path apps/search/Cargo.toml
& apps/search/scripts/live-feed.ps1 "$d/smoke2" "$d/release/storage-cli.exe"
$f=(Get-ChildItem "$d/feed-c3*").FullName
$old="$d/base-target/release/lyfe-search.exe","$d/smoke/lyfe-search.exe"
$new="$d/smoke2/lyfe-search.exe"
$s='apps/search/scripts/idle-feed.ps1'
& $s -Fixture $f -Binaries $old | Export-Csv "$d/before.csv"
& $s -Fixture $f -Binaries $new | Export-Csv "$d/final.csv"
# warm/config is a copy of the fixture config. Move wait 4000 immediately before quit in warm/script.
& $s -Fixture "$d/warm" -Binaries $new | Export-Csv "$d/warm.csv"
& $s -Fixture "$d/warm" -Binaries $old | Export-Csv "$d/warm-before.csv"
~~~

## Historical review corrections at 567baec

The previous candidate was D:\LyfeOS\build\livefeed-1751\Search-live-reviewed.zip,
562569 bytes, SHA-256 609FABF911E7A558E9E72C8FC525AD354BB59765E37928DBE62C25D300FE189C.
Independent re-review is pending. The earlier packages and measurements above
are historical. No Explorer safety files changed. Automatic invocation remains
with the coordinator. Generation still uses snapshot mtime.

Walk failures now flag inaccessible nodes. Any skipped, inaccessible, cancelled,
empty, malformed or future-dated snapshot prevents publication. The existing
feed survives a failed refresh until stale. New files use a protected owner-only
DACL from creation, including replacement. Use a trusted private NTFS directory.
An export probe on D (exFAT) failed with PermissionDenied and no output.
The ACL script denied snapshot reads (Windows error 5), child enumeration
and root enumeration on isolated fixtures, restored the test ACLs, and verified
the protected owner-only ACL before and after replacement. Source ACLs are
checked at snapshot open. No live per-entry ACL revalidation occurs.

Search streams the same validated file handle with bounded line accumulation.
Interrupted reads discard results. Incomplete and empty feeds fall back to the
bounded scan. The runtime Everything timeout test injects a provider failure
without contacting Everything. Cancellation stops instead of falling through.
Regression tests cover atomic replacement, future times, line boundaries,
control characters, oversized-line cancellation, locked destination cleanup
and the skipped/inaccessible cases. Synchronous OS calls and snapshot array
decoding can delay cancellation.

PowerShell 7 from repository root with the normal NTFS user TEMP (do not use
the older exFAT TEMP override for new exports) and the existing D build cache:

~~~powershell
$d='D:/LyfeOS/build/livefeed-1751'
$env:CARGO_TARGET_DIR=$d
$env:CARGO_INCREMENTAL='0'
cargo test --offline --manifest-path apps/storage/Cargo.toml --lib
cargo test --offline --manifest-path apps/search/Cargo.toml --lib --bin lyfe-search --test ranking_edges
cargo build --release --offline --manifest-path apps/storage/Cargo.toml --bin storage-feed --bin storage-cli
cargo build --release --offline --manifest-path apps/search/Cargo.toml
& apps/search/scripts/feed-acl.ps1 "$d/release"
& apps/search/scripts/live-feed.ps1 "$d/review-smoke" "$d/release/storage-cli.exe"
$f="$env:TEMP/feed-7db88cf1-f755-42da-a572-80feca5421bf"
$exe="$d/review-smoke/lyfe-search.exe"
$s='apps/search/scripts/idle-feed.ps1'
& $s -Fixture $f -Binaries $exe | Export-Csv "$d/review-start.csv"
& $s -Fixture "$f/warm" -Binaries $exe | Export-Csv "$d/review-warm.csv"
~~~

47 storage, 127 Search library, 80 binary and 5 ranking tests passed. Both
release builds passed. The extracted ZIP verified unchanged snapshot hash,
generation, storage source, quarterly-live.txt and EXIT 0. Its three smoke
samples were 9646080 bytes. Repeated measurements used the same method as
above, moving the four-second wait after the assertions for warm runs.
No descendants appeared in 18 samples, so tree and process totals matched.

| Three launches per state | Working set bytes | Private commit bytes |
|---|---:|---:|
| Hidden startup | 8835072–8843264 | 1609728–1613824 |
| Hidden with results loaded | 30126080–30179328 | 8896512–8916992 |

Startup passes 10 MB. Retained results exceed it. This state includes native
controls, offscreen rendering, catalog and shell icon work. Their individual
contributions have not been isolated. No visible-window dismissal test was run.
The broader memory target remains open. No trimming or accounting changes.
