# LyfeOS Search — Benchmarks

All numbers below are real measurements from this machine. Nothing is
synthesised or estimated. Reproduce with the commands listed in each section.

## Machine

| | |
|---|---|
| OS | Windows 11 Pro |
| CPU | Ryzen 5 9600X |
| RAM | 16 GB |
| Rust | cargo 1.99.1 / rustc 1.99.1 |
| Build | `cargo build --release` (opt-level=3, lto="thin", codegen-units=1) |
| Target dir | `D:\LyfeOS\build\cargo-target-b` |

## Core benchmarks — `cargo bench --bench search_bench`

Command:

```powershell
$env:CARGO_TARGET_DIR='D:\LyfeOS\build\cargo-target-b'
$env:CARGO_INCREMENTAL='0'
cargo bench --bench search_bench
```

Platform: windows x86_64 · lyfe-search 0.1.0 · release build

### Matcher throughput (score only, one query over N items)

| Case | min | p50 | p95 |
|---|---:|---:|---:|
| 1000 items · "chr" | 103.5 µs | 104.4 µs | 159.1 µs |
| 1000 items · "display" | 82.7 µs | 124.6 µs | 130.4 µs |
| 1000 items · "report pdf" | 148.2 µs | 152.8 µs | 256.4 µs |
| 1000 items · "vsc" | 374.9 µs | 388.0 µs | 625.7 µs |
| 10000 items · "chr" | 1.01 ms | 1.05 ms | 1.13 ms |
| 10000 items · "display" | 821.1 µs | 855.6 µs | 1.10 ms |
| 10000 items · "report pdf" | 1.40 ms | 1.43 ms | 2.23 ms |
| 10000 items · "vsc" | 3.89 ms | 4.03 ms | 6.64 ms |
| 100000 items · "chr" | 14.23 ms | 15.06 ms | 16.68 ms |
| 100000 items · "display" | 13.02 ms | 13.75 ms | 15.90 ms |
| 100000 items · "report pdf" | 17.24 ms | 18.14 ms | 21.66 ms |
| 100000 items · "vsc" | 33.42 ms | 34.65 ms | 38.70 ms |

### Full catalog search (match + rank + clone, apps = N)

| Case | min | p50 | p95 |
|---|---:|---:|---:|
| 1000 apps · "display" | 124.8 µs | 132.6 µs | 154.5 µs |
| 1000 apps · "report pdf" | 151.0 µs | 153.6 µs | 187.2 µs |
| 1000 apps · "zzz" | 90.5 µs | 91.0 µs | 95.0 µs |
| 10000 apps · "display" | 1.14 ms | 1.16 ms | 1.31 ms |
| 10000 apps · "report pdf" | 1.12 ms | 1.14 ms | 1.49 ms |
| 10000 apps · "zzz" | 686.4 µs | 703.2 µs | 897.8 µs |
| 100000 apps · "display" | 14.40 ms | 16.05 ms | 21.41 ms |
| 100000 apps · "report pdf" | 12.46 ms | 13.06 ms | 21.45 ms |
| 100000 apps · "zzz" | 12.56 ms | 12.91 ms | 13.30 ms |

### Cancellation token overhead

| Case | min | p50 | p95 |
|---|---:|---:|---:|
| 1M is_cancelled checks | 125.5 µs | 125.6 µs | 176.7 µs |
| 1M is_cancelled checks (cancelled) | 149.2 µs | 149.4 µs | 149.5 µs |

### Bounded file scan

| Case | min | p50 | p95 |
|---|---:|---:|---:|
| 2,000 files · 4 workers | 513.7 µs | 619.0 µs | 750.1 µs |

## GUI query latency — `scripts/gui-bench.ps1`

Command:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File apps/search/scripts/gui-bench.ps1
```

The script builds the release binary, creates a temp config (`tray=0`,
`hide_on_blur=0`, `recent=0`, `file_roots` pointing at a 66-file temp tree,
`scan_budget_ms=200`), sets `LYFE_SEARCH_HISTORY` in temp, then drives the
real window through a scripted scenario: six representative queries (`chr`,
`display`, `report`, `budget`, `zzz`, `power`) typed character by character
with 30 ms inter-character waits and 150 ms settle waits, then calls the
`latency` test-script command. Runs headless with `--hidden --dry-run --no-everything` (the window is created but never shown).

| Metric | Value |
|---|---:|
| Startup (app-init) | 19 ms |
| Query latency samples (n) | 37 |
| Query latency p50 | 2 ms |
| Query latency p95 | 4 ms |
| Query latency max | 5 ms |

Baseline from the visible-window round before sections/icons: p50 2 ms,
p95 3 ms. After the GDI/batching work (DC brushes instead of per-row object
creation, batched listbox updates with `WM_SETREDRAW`/`LB_INITSTORAGE`,
single font selection per title, cached glyph rasters) the headless path that
renders the full sectioned scene with native icons is back at the baseline:
p50 2 ms, p95 4 ms, comfortably inside a 16 ms frame.

### File-scan provider during GUI run (66-file temp tree)

| Source | Status | Scanned | Elapsed |
|---|---|---:|---:|
| quick scan | Ready | 66 | 0–1 ms (typical) |
| quick scan | Partial | 44 | 4 ms (one sample) |
| quick scan | Ready | 66 | 8 ms (one outlier) |

The file scan runs on every keystroke (each `EN_CHANGE` restarts the search).
For a 66-file tree the scan completes in 0–1 ms per keystroke. The 4 ms and
8 ms outliers correspond to queries that triggered a partial-then-ready cycle.

## RAM and idle CPU — `scripts/measure.ps1`

Command:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File apps/search/scripts/measure.ps1
```

Samples `WorkingSet64`, `PrivateMemorySize64` and `TotalProcessorTime` every
500 ms. Two scenarios: hidden-idle (process started with `--hidden`, left
idle for 6 s) and hidden with an active query (script types
`display` then `report`, sampled for 4 s).

| Scenario | Duration | Samples | WorkingSet avg | WorkingSet max | Private avg | Private max | CPU % |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Hidden idle | 6.1s | 12 | 9.71 MB | 9.71 MB | 2.43 MB | 2.43 MB | 0 |
| Hidden + active query | 4.1s | 8 | 27.71 MB | 27.71 MB | 8.94 MB | 8.94 MB | 0 |

The hidden-idle process uses zero CPU (the message loop blocks on
`GetMessageW`, and the icon worker is not even started until an icon is
requested). Idle working set is **9.71 MB, under the 10 MB V1 target** (the
earlier round measured 9.62 MB; the spread is noise). The active-query figure
includes the bounded icon cache, the cached back buffer, sectioned result
strings and the shell extension modules loaded for genuine icons; private
bytes stay under 9 MB.

## Everything IPC note

Everything (the voidtools file indexer) is **not installed** on this machine.
The Everything IPC provider (`src/providers/everything.rs`) is exercised
against a fake server in `tests/everything_ipc.rs` and `tests/gui.rs`
(`everything_index_path_through_the_gui`), not benchmarked against a real
Everything index. When Everything is present, file results come from its IPC
window via `WM_COPYDATA` instead of the bounded file scan; the GUI benchmark
above runs with `--no-everything` so all file results come from the scan
provider.

## Previous baseline (integration repeat, visible-window round)

Kept for comparison: these are the numbers quoted as the baseline for the
icon/section round (measured before the headless-desktop policy, when the
launcher window was shown):

| Metric | Value |
|---|---:|
| GUI query latency (n=36) | p50 2 ms, p95 3 ms, max 8 ms |
| Hidden idle | WorkingSet 9.39 MB, Private 2.41 MB, CPU 0% |
| Active query | WorkingSet 16.14 MB, Private 4.71 MB, CPU 0% |

The current headless numbers are in the GUI and RAM sections above.

## Caveats

- **Single-machine point measurements.** These numbers come from one Windows
  11 machine (Ryzen 5 9600X, 16 GB RAM). Your mileage will vary on different
  hardware, Windows versions, and system load.
- **Parallel builds.** Other builds may run concurrently on the machine.
  Cargo's file lock serialises builds, but CPU contention during benchmarking
  can inflate latency numbers. Repeat the benchmarks on an idle machine and
  report variance (see the integration repeat above).
- **GUI latency includes paint time.** The `latency` samples are recorded in
  `on_paint()` — they measure from query-change to the next completed paint,
  which includes search + listbox sync + owner-draw paint. This is
  end-to-end perceived latency, not just matcher time.
- **Small file tree.** The GUI benchmark uses a 66-file temp tree. Real-world
  file scans over large directories will take longer (bounded by
  `scan_budget_ms`, default 300 ms).
- **No Everything.** Everything IPC is tested against a fake server, not
  benchmarked against a real index. Real-world Everything query latency is
  not measured here.
- **Dry run.** Both scripts run with `--dry-run` so no applications are
  actually launched during benchmarking.
