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
