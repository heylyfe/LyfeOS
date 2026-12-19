# Live storage feed integration — 2026-12-19

Functional candidate only. Explorer safety clearance and the idle memory goal remain open.
Run from the repository root with CARGO_INCREMENTAL=0 and CARGO_TARGET_DIR
set to D:\LyfeOS\build\livefeed-1751.

- cargo test --offline --manifest-path apps/storage/Cargo.toml --lib passed 44/44 with NTFS temporary fixtures. Initial exFAT run passed 42 and failed hard links and alternate streams. Export tests exercise cancellation during output, directory read denial, source overwrite prevention, CRC/truncation and CRC-valid unknown version, previous feed preservation and valid replacement.
- cargo test --offline --manifest-path apps/search/Cargo.toml --lib --bin lyfe-search --test ranking_edges passed 121 library, 80 binary and 5 ranking tests. Includes cancellation, empty queries and bounded scan after unreadable, stale or unsupported feeds. No live Everything or interactive GUI suites.
- cargo build --offline --release --manifest-path apps/storage/Cargo.toml --bin storage-cli --bin storage-feed and cargo build --offline --release --manifest-path apps/search/Cargo.toml succeeded.
- PowerShell 7 apps/search/scripts/live-feed.ps1 -Package D:\LyfeOS\build\livefeed-1751\smoke -StorageCli D:\LyfeOS\build\livefeed-1751\release\storage-cli.exe passed on the extracted ZIP. Snapshot SHA-256 unchanged, generation matched, storage returned quarterly-live.txt, EXIT 0.
- Hidden scripted release process, tray/history/recent/Everything disabled, before typing, Process.Refresh and WorkingSet64 sampled at 1, 2 and 3 seconds gave 13,406,208 bytes each. Above 10 MB. Includes the scripted harness, no working set trimming.
- D:\LyfeOS\build\livefeed-1751\Search-live.zip is 557713 bytes, SHA-256 412A340858F40A95BA6C84183D9E1888D3BFB6A35BE40FB81E797C8737314371. Contains Search, storage-feed, adapter instructions and notices. Fixture creation uses the separate storage-cli build.

## Coordinator handoff

Explorer main.rs App::new currently loads D:\LyfeOS\cache\explorer-demo.snap.
After successful load, an opted-in worker can call lyfe_storage::feed::export
with that cache path, the configured private destination and a shutdown cancellation
callback. Repeat only after successful cache saves if refresh is wired later.
Keep export off the UI thread and surface failure without invalidating the cache.
No Explorer files changed. Until then use the on-demand command in STORAGE_ADAPTER.md.
## Hidden idle follow-up — incomplete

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
