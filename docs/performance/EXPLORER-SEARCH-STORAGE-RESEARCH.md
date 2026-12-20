# Explorer, Search and Storage performance research

- **Research date:** 2026-12-20
- **Status:** research and benchmark design only; no performance change or owner-PC benchmark is claimed
- **Research base:** `main` at `d763fa2404cab2233431017c0d5bc91ebe3263ee`
- **Implementation inspected:** `feature/storage-search-live` at `dc87098424b7d6dec372543bfd3df34c0000c868`
- **Target hardware:** Ryzen 5 9600X, 16 GB DDR5; the target branch reports C: as NTFS NVMe and D: as an exFAT USB SSD

## Executive summary

The safest large wins are not a new indexer. They are:

1. **Share one correct, buffered directory enumerator** across Storage, Explorer and Search, and remove duplicate metadata calls.
2. **Make queue, worker and retained-chunk limits real**, then tune buffer size and parallelism from measurements rather than core count alone.
3. **Make USN refresh genuinely incremental.** The current refresh avoids walking the whole volume but still visits and clones every node and rebuilds the tree and path index.
4. **Stream snapshot and search-feed I/O**, and measure private commit as well as working set. A 16 MiB read chunk is not a total-memory bound when all chunks are accumulated.
5. **Reuse parsed/normalized search data per generation**, use bounded top-K selection, and cancel obsolete work inside enumeration loops.
6. **Bound Explorer icon and preview/thumbnail caches by bytes as well as entries**, and stop rewriting and flushing a cache file on every hit.

Raw MFT access may reduce enumeration work, but it is not the default recommendation. The live path has never been executed in the target branch, requires a separate ACL/privacy/security design, and Microsoft warns that direct volume access requires administrative privileges and can cause data loss. Keep the non-administrator walk plus snapshot plus USN design as the production baseline.

## 1. What the code actually does

This section is a code baseline, not a benchmark result. Line references and links point to the inspected commit because these applications are not all present on `main`.

### 1.1 Storage scanning and data layout

- [`apps/storage/src/walk.rs`][target-walk] uses `GetFileInformationByHandleEx(FileIdBothDirectoryInfo)` with a reused 1 MiB buffer per worker, and a `FindFirstFileExW(FindExInfoBasic | FIND_FIRST_EX_LARGE_FETCH)` fallback. Defaults are `min(core_count, 8)` workers, queue cap 2048, below-normal thread priority and ADS disabled. Ordinary files avoid constructing full `PathBuf`s. This is a substantially better starting point than a naive `read_dir` walk.
- The walk module comment says the local stack and memory are bounded, but the implementation does not enforce a hard total-task bound. Rebalancing calls `push_unbounded`; local overflow is trimmed only after a directory finishes. A sufficiently wide directory can therefore spike shared and local queues. `chunks: Mutex<Vec<Chunk>>` also locks per completed directory and retains entries until assembly.
- [`Tree`][target-model] has **100 bytes of fixed per-node array payload**: 24 bytes in six `u32` arrays, 72 bytes in nine `u64`/`i64` arrays and 4 bytes in two `u16` arrays, plus the UTF-16 name pool. `Tree::memory()` instead calculates `parent.capacity() * 76 + names.capacity() * 2`. It omits 24 bytes per node (`total_files`, `total_dirs`, `ads_allocated`, and `total_physical`), assumes the other arrays have the parent's capacity, and excludes `Vec` headers, root/journal state, `PathIndex` and retained chunks. This is derived arithmetic, not an RSS measurement.
- The serializable `TreeParts` arrays are **68 bytes per node plus names**. Cache save builds the complete snapshot in `Writer.buf`; load reads the complete file, decodes arrays, allocates aggregate arrays and builds `PathIndex`. The whole-file buffer, decoded data and indexes can coexist, so chunk size alone does not bound peak memory ([cache.rs][target-cache]).
- [`PathIndex::build`][target-model] reserves `HashMap::with_capacity(tree.len())` although it inserts directories only. It reconstructs full paths for each directory and allocates lowercase strings on lookup. `Tree::top_files` collects and sorts the whole subtree; its comparator repeatedly reconstructs paths for tie-breaking.
- The [Storage README][target-storage-readme] still says ADS is not added to file sizes although the phase-6 code/tests support it. Treat that limitation as stale documentation and establish behavior from the current code and tests ([phase 6][target-storage-report6]).

### 1.2 MFT and USN

- [`read_volume_table`][target-mft] reads in 16 MiB chunks but accumulates the **entire `$MFT`** in `data`. `parse_image` copies each record, retains a `records` vector and builds entries and cloned names. `build_chunks` adds per-record `Vec<Vec<...>>` storage and three hash sets. The live raw-MFT path is guarded and has not been executed; production ACL-safe boundaries are not established.
- [`StorageEngine::refresh`][target-engine] correctly fails closed for MFT-sourced trees, missing IDs, partial snapshots, malformed/non-V2 records, foreign or rolled-over journals and journal positions ahead of the snapshot. The journal position is captured before walking.
- For an eligible walk-sourced V2 tree, refresh re-lists only top dirty folders but then scans every node in `dirty_folders_from_delta`, clones unchanged entries in `rebuild_with_subtrees`, and rebuilds the full tree and `PathIndex`. USN therefore avoids disk walking but remains **O(N) CPU and allocation** in the number of snapshot entries.
- [`apps/storage/src/usn.rs`][target-usn] uses 64 KiB reads, requests V2 records, sets `reason_mask = u32::MAX`, and creates per-buffer record vectors plus folder/file hash sets. Bounds include 100,000 folders and a derived file limit.
- [`changes.rs`][target-changes] compares two complete scans and collects comparison records. It is not an incremental substitute for USN refresh, and an incomplete input must never be interpreted as a set of deletions.

### 1.3 Search

- [`apps/search/src/providers/filescan.rs`][target-filescan] uses `read_dir` plus `file_type`; on Windows, `is_skipped` calls `symlink_metadata` again for directories. Defaults are a 300 ms budget, 150,000 visited entries, 40 results, four workers and depth 24. Stopping at 40 results makes the returned set traversal-order-dependent and marks the result `Partial`.
- [`storage_feed.rs`][target-storage-feed] rewinds and reparses the entire UTF-8 feed for each query, allocating paths, names, parent strings and lowercase forms before collecting and fully sorting matches. The engine opens a feed for a query; there is no generation-bound parsed representation shared by successive queries.
- Source order is Everything, then storage feed, then bounded scan. Feed maximum age defaults to 24 hours. An exporter exists and has live tests, despite stale README text saying there is no exporter; automatic Explorer export is not wired ([engine.rs][target-search-engine], [STORAGE_ADAPTER.md][target-storage-adapter], [Search README][target-search-readme]).
- [`matcher.rs`][target-matcher] reallocates lowercase `Vec<char>` values per token/field. [`rank.rs`][target-rank] repeatedly allocates lowercase paths/components for penalties and exact boosts. Unicode normalization must be preserved, not replaced with ASCII-only lowercasing.
- Every `EN_CHANGE` restarts work and [`start_file_search`][target-search-ui] can spawn another thread. Generation IDs discard stale updates, but old providers continue until cooperative cancellation. This wastes CPU/I/O even though stale results are not displayed.

### 1.4 Explorer and reported baselines

- [`list_entries`][target-explorer] uses `read_dir` plus `symlink_metadata` per entry. `request_listing` spawns a thread per navigation and checks cancellation only after enumeration; stale results are discarded but old I/O continues.
- Explorer's [`shellicons.rs`][target-icons] starts a worker in `IconCache::new`. Ready entries are evicted at 512 only when the main module calls `evict`; the icon module itself has no hard pending/ready bound. Search already has a stricter lazy cache that can be reused or used as the model.
- Explorer's [`thumbs.rs`][target-thumbs] reads, rewrites and `sync_all`s a cache file on every hit just to update LRU time. Trim scans, opens and sorts all entries. Current limits are 512 entries/30 days with no byte cap.
- The latest target Search live-feed report measured hidden startup around **8.86–8.88 MB working set**, but warm idle after dismissal at **27.26–27.36 MB working set / 6.52–6.69 MB private commit**, above the 10 MB target. Catalog/back-buffer release already exists; shell icons are a major remaining cost. No working-set trimming was used ([LIVE_FEED_REPORT.md][target-search-live-feed]).
- A target Storage phase-4 report recorded 297,000 entries under `C:\Program Files` on warm NTFS NVMe at **1.197 s wall, 4.906 s CPU and 75.6 MB peak working set**. Eight below-normal workers beat 12 in that small sample. Phase 5 qualifies the small-n/WizTree comparisons, and phase-6 benchmarks were blocked by 100% CPU. These are reported historical results, not measurements rerun for this document ([phase 4][target-storage-report4], [phase 5][target-storage-report5], [phase 6][target-storage-report6]).
- Real Everything IPC and live raw MFT remain unverified; fake IPC tests are not evidence of real Everything performance. Explorer administrator storage mode is not implemented ([Explorer report][target-explorer-report]).

### 1.5 Measurement meanings

Use these labels explicitly in every result:

| Label | Meaning |
| --- | --- |
| **Warm resident** | Same process, initialized indexes/caches and warm allocator; measures steady-state query or refresh cost. |
| **Process-cold / page-cache-warm** | New process, but file data may remain in the Windows cache; measures startup and first-load cost, not cold hardware. |
| **System-cold** | After an owner-approved reboot or other explicitly approved cold-cache procedure; never claim this from a process restart. |
| **Working set** | Pages currently resident for the process, including shared/file-backed pages. |
| **Private working set / private commit** | Different views of private memory; report both where available and do not substitute RSS/working set for private bytes. |
| **Process I/O counters** | Logical read/write/other operation and byte counts. They do not prove physical SSD reads/writes; pair them with ETW/WPR disk tracing when making hardware claims. |

Microsoft exposes these distinctions through [`PROCESS_MEMORY_COUNTERS_EX2`][ms-process-memory-counters], [`GetProcessIoCounters`][ms-process-io-counters], [`IO_COUNTERS`][ms-io-counters] and [`GetProcessTimes`][ms-get-process-times]. WPR ships with Windows 8.1+ and records ETW traces ([WPR introduction][ms-wpr]).

## 2. Default decisions and non-goals

Unless the owner separately approves an experiment, the benchmark and implementation default is:

- Retain the non-administrator directory walk, snapshot cache and USN refresh path.
- Do not open raw volumes, run elevated helpers, install Everything, add a new resident indexer, delete/resize USN journals, change Defender exclusions, defragment, dismount or format volumes.
- Treat unprivileged USN reading as **SDK-visible but sparsely documented**, not as a universally supported private API. Gate it with a Windows-build support matrix and retain full-scan fallback.
- Reuse existing Storage CLIs and headless Search/Explorer test hooks. This research PR does not add a benchmark binary or change product code.
- Use 64 KiB/256 KiB/1 MiB/4 MiB enumeration buffers, 1/2/4/6/8/12 workers, and 0/50/100 ms search debounce as the initial test matrix. Fifty milliseconds is a candidate default, not a measured recommendation.
- Use seven interleaved ABBA scan repetitions, 30 warm queries per scenario and five process-cold loads. Discard one warmup and report all failures/outliers.
- Proposed adoption gate, not a result: at least **10% median improvement with no more than 5% p95 regression**. A memory-focused change should reduce peak private commit by about **10% without more than 5% wall regression**. Correctness and recall gates always take precedence.
- Do not perform administrator cache drops. System-cold tests require a separate owner-approved maintenance window; otherwise mark them unmeasured.

## 3. Research findings and recommendations

### 3.1 Share a buffered directory enumerator

**Current evidence.** Storage already has the richest enumerator: `FILE_ID_BOTH_DIR_INFO` can return file ID, logical size (`EndOfFile`) and allocation size, with subsequent calls resuming enumeration; the number of entries returned depends on buffer size ([structure][ms-file-id-both-dir-info], [API][ms-get-file-info]). Explorer and Search use simpler `read_dir` paths, and Search can request directory metadata twice.

**Proposal.** Introduce an internal enumerator that yields a compact owned record containing parent/file identity, name, attributes, reparse tag, logical size and allocation size. Use it in Storage walk, Explorer listing and Search file scan. Preserve Storage's handle-based traversal and avoid full paths for ordinary files. Keep ADS, junction, symlink, ACL and hard-link policy in the caller rather than hiding it in the enumerator.

**Expected gain.** Fewer duplicate metadata operations and allocations, one tuning point, and less behavioural drift. The largest likely Explorer/Search gain is removing per-entry `symlink_metadata`; Storage may see a smaller gain because its main walk is already buffered.

**Risks and controls.** `FindFirstFileExW` results are not sorted, and `FindExInfoBasic` omits the short-name field ([FindFirstFileExW][ms-find-first-file-ex], [FINDEX_INFO_LEVELS][ms-findex-info-levels]). Do not claim matching semantics are unchanged without tests for 8.3 names, long names, Unicode, reparse points and access-denied directories. Preserve buffer alignment and validate `NextEntryOffset` bounds. Deterministic result ordering must come from ranking, not enumeration order.

**Measure.** Directory-enumeration calls, extra metadata calls, entries/second, wall and user+kernel CPU, bytes allocated, time to first Explorer row, and exact entry/size equivalence against the current implementation.

### 3.2 Buffer sizing, bounded queues and parallelism

**Current evidence.** Storage reuses a 1 MiB buffer per worker, which avoids repeated large zero-initialization, but total buffer memory scales as `workers × buffer_size`: 8 × 1 MiB is 8 MiB and 12 × 4 MiB is 48 MiB before other allocations. The shared queue cap is not a hard outstanding-work bound, and completed chunks remain retained until assembly ([walk.rs][target-walk]).

**Proposal.** Make the buffer size configurable; account for shared queue, local queues, active directories and retained chunks in one outstanding-work budget. Apply backpressure before allocating unbounded overflow. Assemble bounded batches instead of retaining every chunk under one mutex. Keep worker count and priority independent of buffer size so their effects can be measured separately.

**Expected gain.** More predictable peak memory, less allocator/lock contention and fewer latency spikes on wide directories. A larger buffer may reduce directory calls, but it need not reduce total wall time; extra workers may increase CPU contention without improving NVMe throughput.

**Risks and controls.** Strict backpressure can deadlock if a worker waits for queue space while holding the only work needed to drain it. Use nonblocking handoff or a dedicated dispatcher and test single-wide-directory and deep-tree fixtures. Below-normal priority can improve foreground responsiveness while increasing scan wall time.

**Measure.** Maximum shared queue, local queue, active directories and retained chunks; directory calls; wall/CPU; allocation peak; foreground timer-proxy and offscreen frame p95. Test buffers 64 KiB/256 KiB/1 MiB/4 MiB and workers 1/2/4/6/8/12 at normal and below-normal priority.

### 3.3 Make USN refresh genuinely incremental

**Current evidence.** The present USN refresh avoids a full disk walk but still performs full-tree dirty propagation, cloning, aggregation and path-index construction ([engine.rs][target-engine]). Microsoft documents change journals as a way to avoid full-volume scans and provides `fsutil usn` for journal inspection ([change journals][ms-change-journals], [fsutil usn][ms-fsutil-usn]).

**Proposal.** Maintain parent/child relationships and per-node aggregates so a changed entry updates only its old/new parents and ancestors. Apply renames/moves as unlink-plus-link operations with cycle checks; update `PathIndex` only for affected directories. Reuse unchanged subtrees without cloning every node. Feed Storage Changes from the same committed delta rather than requiring two complete scans. Retain a generation number and journal position, and atomically publish only a complete new generation.

**Expected gain.** With few changes in a large tree, work should approach **O(changed entries + affected ancestors + changed directory listings)** rather than O(N). This is the largest algorithmic refresh improvement identified; the actual gain depends on tree depth, dirty-folder fan-out and hard-link handling.

**Risks and controls.** File IDs are unique only within a static filesystem and can be reused over time ([FILE_ID_EXTD_BOTH_DIR_INFORMATION][ms-file-id-extd-both-dir]). Handle ID reuse, hard links, directory moves, ADS and allocation-size changes explicitly. Journal gaps, rollover, malformed records, partial snapshots and ambiguous identities must trigger a full scan, never a “successful” partial refresh. USN data is volume-scoped, not an ACL filter; denied-folder tests must prove that names and existence outside the user's scope are not logged or exposed. Non-V2/128-bit identity layouts need an explicit support decision rather than silent truncation.

**Measure.** Separate USN-read, dirty-map, re-list, aggregate-update, path-index and publish phases. Use 100k/300k/1M entries with 0/1/10/100/1000 dirty folders and varying changed-file ratios. Record peak private commit, fallback count and exact logical/allocated/physical totals before and after.

### 3.4 Batch journal reads and watch only visible folders when needed

**Current evidence.** Storage requests all USN reason bits and materializes per-buffer vectors and sets. There is no live visible-folder watcher. `READ_USN_JOURNAL_DATA_V1.ReasonMask` can filter reasons; `ReturnOnlyOnClose = 0` returns changes when logged, while nonzero waits for final close and requires the close reason ([V1 structure][ms-read-usn-journal-v1]). `USN_RECORD_V2` contains file/parent FRNs, reason, attributes and a variable-length name, but not logical/allocated size ([V2 record][ms-usn-record-v2]).

**Proposal.** Stream records directly into bounded accumulators, request only reasons the refresh algorithm actually handles, and test 64 KiB/256 KiB/1 MiB read buffers. Coalesce bursts before snapshot/feed publication. If visible-folder freshness is required, use `ReadDirectoryChangesW` only for those folders as a hint to re-enumerate; do not make it a second authoritative volume index.

**Expected gain.** Fewer read calls and temporary allocations, less export/write amplification, and faster visible-folder updates without a permanent volume-wide watcher.

**Risks and controls.** Reason filtering can omit a size-relevant transition if the mask is wrong. `ReturnOnlyOnClose` can delay updates indefinitely for open files. For `ReadDirectoryChangesW`, treat zero-byte/`ERROR_NOTIFY_ENUM_DIR` outcomes as incomplete notification and re-enumerate; enlarging a buffer alone does not recover missed events ([ReadDirectoryChangesW][ms-read-directory-changes]). Bound watch handles and cancel them on navigation.

The standard journal-identifier guidance describes administrator privileges and journal-ID invalidation ([identifier guidance][ms-usn-identifier], [operation list][ms-change-journal-operations]). Microsoft's official `winioctl.h` nevertheless defines `FSCTL_READ_UNPRIVILEGED_USN_JOURNAL` at lines 11573–11576 in the cited SDK revision ([header][winioctl-header]); BuildXL has a native caller ([BuildXL][buildxl-usn]). Microsoft Learn does not adequately specify its handle/privacy semantics. Require a support matrix, denied-ACL tests and full-scan fallback rather than calling it simply “undocumented” or universally safe.

**Measure.** Read calls and bytes, records/second, temporary allocations, event-to-published latency, duplicate/coalesced event counts, overflow/re-enumeration count, watch-handle count and denied-folder correctness.

### 3.5 Stream MFT parsing; keep live raw access optional

**Current evidence.** The target parser's 16 MiB reads accumulate the entire MFT and retain per-record copies/vectors ([mft.rs][target-mft]). Microsoft's developer notes describe `$Mft` as an unnamed `$DATA` attribute containing an ordered sequence of file-record segments, with additional segments referenced by attribute lists ([MFT developer notes][ms-mft-developer]). `NTFS_VOLUME_DATA_BUFFER` exposes `BytesPerFileRecordSegment`, `MftValidDataLength`, `MftStartLcn` and `BytesPerCluster`; do not hard-code a 1 KiB record size ([volume data][ms-ntfs-volume-data]).

**Proposal.** For parser benchmarks, read record-aligned ranges from a synthetic or explicitly approved dumped MFT image, reuse one scratch record per worker, apply fixups in place, and append directly into compact arrays with bounded attribute-list work. Record actual volume geometry and MFT fragmentation. Only after a separate ACL/privacy/security review should a live helper be considered.

`FSCTL_ENUM_USN_DATA` can enumerate USN/MFT records using a continuation file reference, but it is not a drop-in Storage replacement: logical/allocated sizes require additional work and standard operations have privilege requirements ([FSCTL_ENUM_USN_DATA][ms-enum-usn-data]). Do not present it as an unprivileged replacement for the existing walk.

**Expected gain.** Lower and more predictable parser peak memory, potentially fewer random reads on a fragmented MFT, and a reusable offline parser benchmark. A warm cached directory walk may still be faster; no universal MFT speed win is assumed.

**Risks and controls.** Microsoft warns that direct disk/volume access requires administrative privileges and can cause data loss ([CreateFile][ms-createfile]). Raw MFT data can expose other users' names and metadata. Live access, elevated tracing and raw images therefore need separate explicit approval, owner-only ACLs, redaction and a proven ACL-filtering boundary. Handle fragmented/extent-based `$Mft`, attribute lists, hard links, ADS, deleted/reused records and changes during scanning. exFAT has no NTFS MFT/USN path.

**Measure.** Logical and physical read bytes, read-run count, parse records/second, wall/CPU, peak private commit/working set, and exact entry/size totals against a walk of the same frozen synthetic fixture. Record MFT valid length, record size and fragment count where available; do not defragment to improve the result ([MFT fragmentation][ms-mft-fragmentation]).

### 3.6 Stream snapshots and correct memory accounting

**Current evidence.** Snapshot save and load use whole-file buffers, and `Tree::memory()` understates fixed arrays by 24 bytes per node ([cache.rs][target-cache], [model.rs][target-model]).

**Proposal.** Use streaming CRC32/length-prefixed reads and writes with reusable bounded buffers, validate before publication, and shrink temporary capacities after assembly. Fix memory accounting first so later comparisons have a trustworthy internal metric. Experiment with read-only file mapping for large snapshots; Windows can map only part of a file and share local views, but mapped pages still appear in memory measurements ([file mapping][ms-file-mapping]).

**Expected gain.** Lower transient peak during save/load and less copying. Mapping may reduce explicit copies and startup work, but it can move cost into page faults and shared working set rather than eliminating memory use.

**Risks and controls.** Preserve atomic generation replacement, CRC/structural validation, ACLs and sharing semantics. Test truncated/corrupt files, old mapped generations, denied sharing and partial maps. Do not keep a mapping resident solely to make a benchmark look faster, and do not call `EmptyWorkingSet` or use a “RAM cleaner.”

**Measure.** Five process-cold and 30 warm loads at 100k/300k/1M entries; save/load wall and CPU, read bytes, page faults, peak/current working set, private working set, private/shared commit and exact accounted bytes versus external counters.

### 3.7 Reduce path-index and top-files work

**Current evidence.** `PathIndex` reserves for every node although only directories are inserted, reconstructs paths during build and allocates on lookup. `top_files` sorts all files and reconstructs paths in its comparator ([model.rs][target-model]).

**Proposal.** Reserve from the actual directory count or let the map grow, cache normalized path keys once per generation, and use parent IDs instead of repeated full-path construction. Maintain bounded top-K lists incrementally where refresh patterns justify it, or use a size-K heap for a one-shot query. Rust's `BinaryHeap` supports min-heaps through `Reverse`, with O(log n) pop and expected O(1) push ([BinaryHeap][rust-binary-heap]).

**Expected gain.** Fewer allocations and less CPU for repeated folder-size/largest-file queries. A bounded heap changes one-shot selection from O(N log N) full sorting toward O(N log K), with O(K) result storage instead of O(N), although traversal and scoring still touch N entries.

**Risks and controls.** Preserve Unicode case behavior, Windows path normalization, hard-link de-duplication and deterministic tie ordering. Test ties exactly at K and compare complete ordered results, not only the first item.

**Measure.** Build/lookup/top-K phase time, allocations and bytes, p50/p95 query latency, peak private commit, and exact equality with the current exhaustive implementation.

### 3.8 Cache search-feed generations, not a second authoritative index

**Current evidence.** Every storage-feed query reparses the complete UTF-8 file and fully sorts matches. The exporter is not automatically wired into Explorer, and age-based freshness defaults to 24 hours ([storage_feed.rs][target-storage-feed], [STORAGE_ADAPTER.md][target-storage-adapter]).

**Proposal.** Open and parse once per immutable feed generation, then share that read-only generation across queries. Consider a versioned binary feed with offsets/lengths, CRC and atomic publication, or a read-only mapping/offset index over the existing feed. Storage remains authoritative; Search must not develop an independently mutated index. Coalesce exports after refresh bursts and include the source USN/snapshot generation in freshness decisions rather than relying only on age.

**Expected gain.** Large reduction in repeated parse/allocation/I/O work for interactive queries, plus fewer exports during bursts. First-query and cold-open costs still need separate measurement.

**Risks and controls.** Stale results, divergent generations, extra shared/file-backed working set, binary corruption and sensitive path disclosure. Preserve the existing owner-only NTFS ACL guidance, atomic publication and bounded-scan fallback. A failed new generation must leave the previous complete generation readable or explicitly report no feed; never publish a partial feed as complete.

**Measure.** Bytes read and allocations per query, first/subsequent query p50/p95, cold-open cost, export count and bytes, feed age/generation staleness, recall@40 and peak working set/private commit.

### 3.9 Normalize once, rank without allocation, and select top-K

**Current evidence.** Matcher and ranking repeatedly create lowercase Unicode vectors/strings. The bounded file scan stops after 40 results even though enumeration is unsorted ([matcher.rs][target-matcher], [rank.rs][target-rank], [filescan.rs][target-filescan]).

**Proposal.** Precompute normalized names/path components once per item or feed generation, reuse token offsets, and make scoring allocation-free in the hot loop. Use a bounded top-K heap per worker and merge heaps with a deterministic tie-break. If a scan is interrupted, report `Partial`; do not present the first 40 traversal results as the best 40.

**Expected gain.** Lower query CPU and allocation rate, more stable recall and less traversal-order dependence. Normalization caching trades memory for speed, so measure both.

**Risks and controls.** Windows/Unicode case-fold equivalence, multi-token matching, fuzzy-score ties and changed top-K membership. Keep strict result limits and compare against an exhaustive reference scorer.

**Measure.** Existing matcher microbenchmarks plus 100k/300k/1M-entry feeds with exact, prefix, substring, multi-token, fuzzy, no-match and Unicode queries. Report allocations, p50/p95/p99, recall@40 versus exhaustive results, partial rate and memory cost.

### 3.10 Debounce and cancel obsolete work inside the operation

**Current evidence.** Search generation IDs suppress stale display updates but do not immediately stop old providers. Explorer similarly enumerates a full old directory before checking navigation cancellation ([search UI][target-search-ui], [Explorer][target-explorer]).

**Proposal.** Use one latest-generation worker or a small bounded pool, with 50 ms debounce as the initial candidate. Keep local results immediate, place file results behind the debounce, and check cancellation inside directory/feed loops and between providers. Cancel old enumeration handles rather than only discarding their eventual output.

**Expected gain.** Less wasted CPU/I/O during typing and rapid navigation, lower p95 end-to-end latency and fewer competing threads. A single query may not become faster.

**Risks and controls.** Debounce can delay useful file results; excessive cancellation checks can add overhead; latest-only scheduling can starve slow providers. Keep a maximum worker/handle bound and test cancellation at every provider boundary.

**Measure.** Debounce 0/50/100 ms with scripted 20-query and 20-navigation bursts. Record first local result, first file result, final paint/offscreen render, cancelled entries/bytes, user+kernel CPU and maximum live threads. Microsoft's WPR exercise notes that competing threads can delay one another and that storage contention/random seeks amplify delays ([WPR exercise][ms-wpr-exercise2]).

### 3.11 Bound icon/preview caches and reduce idle memory

**Current evidence.** Search has a strict lazy icon cache; Explorer's icon worker starts eagerly and relies on external eviction. Explorer preview/thumbnail hits rewrite and flush the file, and trim has no byte cap. Latest reported warm Search idle is 27.26–27.36 MB working set despite catalog/back-buffer release ([icons][target-icons], [thumbs][target-thumbs], [live report][target-search-live-feed]).

**Proposal.** Reuse Search's bounded lazy icon-cache design or implement equivalent strict pending/ready/byte limits in Explorer. Request icons only for rows actually rendered in offscreen/headless tests. Keep LRU touch times in memory and coalesce persistence/trim; add entry, age and byte caps (test 64 and 256 MiB). Profile shell-icon ownership before adding more catalog trimming.

**Expected gain.** Fewer shell-icon loads and GDI handles, less logical/physical write amplification, lower idle memory and fewer trim pauses.

**Risks and controls.** More cache misses, stale icons/previews, delayed persistence and incorrect thumbnail invalidation. Test file replacement with the same name, ACL changes and cache corruption. Process write counters are logical I/O; use ETW disk tracing before claiming reduced physical SSD writes.

**Measure.** Cache hit ratio, shell calls, GDI/handle counts, working set/private working set/private commit, hit-related write operation counts/bytes, trim duration and offscreen frame p95 at 64/256 MiB caps.

### 3.12 Tune for the actual volume, not a generic “SSD” switch

**Current evidence.** The target reports C: NTFS NVMe and D: exFAT USB SSD. MFT/USN optimizations apply only where the filesystem and permissions support them; the current default of eight workers came from a small warm-NVMe sample, not a cross-volume study.

**Proposal.** Detect filesystem and capabilities, then choose measured policies. Test higher queue/concurrency and larger buffers on NVMe; test lower concurrency and more sequential access on HDD; retain walk-only behavior on exFAT. Keep below-normal interactive priority until foreground-response measurements justify a change. Record drive model, interface, filesystem, cluster size and free space rather than inferring hardware from the drive letter.

**Expected gain.** Better throughput and responsiveness by avoiding random parallel seeks on HDD and avoiding unnecessary serialization on NVMe. Gains are workload- and drive-specific.

**Risks and controls.** USB enclosures, background activity, thermal state and differing fixtures can dominate results. Do not change MFT-zone registry values, defragment or resize journals as an optimization. Microsoft notes that excessive MFT fragmentation can hurt performance, but that is not permission to defragment the owner's volume during this study ([MFT fragmentation][ms-mft-fragmentation]).

**Measure.** Where separately approved, run an identical synthetic fixture on NTFS NVMe, NTFS SATA SSD and NTFS HDD with 1/2/4/8 workers. Otherwise compare only like-for-like existing C:/D: scenarios and label the hardware difference. Capture ETW disk service time/queue depth alongside wall/CPU and logical I/O. The Ryzen 5 9600X reference is six cores/12 threads; core count is an upper bound, not the optimal worker count ([AMD][amd-9600x]).

## 4. Prioritised implementation plan

| Priority | Change | Reason and gate |
| --- | --- | --- |
| **P0** | Correct memory accounting; add phase timers, queue/chunk high-water marks, directory/metadata call counts and process counters | Every later decision needs trustworthy baselines. Add regression tests for the 24-byte/node undercount and misleading “bounded” claims. |
| **P1** | Shared enumerator; remove duplicate metadata; enforce outstanding-work bounds; latest-generation cancellation | Broad Explorer/Search/Storage benefit with no elevation or new resident service. Require behavioural equivalence and wide/deep-tree tests. |
| **P2** | True incremental USN parent/aggregate/path-index updates; bounded streaming journal reader | Largest large-tree refresh algorithmic win. Require rollover, ID-reuse, hard-link, rename, ACL and malformed-record fail-closed tests. |
| **P3** | Streaming snapshot save/load and optional read-only mapping experiment | Reduces transient memory and makes 1M-entry tests practical. Require corruption, atomic-generation and sharing tests. |
| **P4** | Search generation cache/binary feed, normalize-once matcher/ranker, top-K and debounce | Largest interactive query win without a second authoritative index. Require exhaustive recall@40 and Unicode equivalence. |
| **P5** | Explorer listing reuse, strict icon cache and in-memory thumbnail LRU touch/coalesced writes | Improves responsiveness, idle memory and write amplification. Verify offscreen/headlessly. |
| **P6** | Streaming MFT parser using synthetic/dumped images | Potentially high value but separable from production. Live raw access remains blocked pending explicit security/owner approval. |
| **P7** | Volume-specific buffer/thread/priority policy | Tune only after P0–P5 provide stable measurements on NVMe, exFAT USB and any approved HDD fixture. |

Do not start P6 live access or P7 registry/journal/filesystem changes as “quick wins.” They have higher risk and weaker evidence than the algorithmic work above.

## 5. Benchmark plan

### 5.1 Scenario matrix

| Scenario | Variants | Primary questions |
| --- | --- | --- |
| **Directory enumeration** | 64 KiB/256 KiB/1 MiB/4 MiB buffers; 1/2/4/6/8/12 workers; queue 256/2048/8192; normal/below priority | Which factor reduces wall, CPU, directory calls and p95 without increasing peak memory or foreground latency? |
| **Walk versus MFT parser** | Current walk; whole-buffer MFT parser; streaming parser on the same synthetic/dumped image; live MFT only by separate approval | Is MFT actually faster on this fixture, and what memory/ACL cost does it add? |
| **Incremental refresh** | 100k/300k/1M entries; 0/1/10/100/1000 dirty folders; create/delete/rename/move/ADS/hard-link cases | How does each phase scale with N versus changed entries? When does full-scan fallback occur? |
| **Snapshot cache** | Current whole-buffer versus streaming versus read-only mapping; process-cold/page-cache-warm and warm-resident | Where do bytes, copies, page faults and peak private/shared memory go? |
| **Search feed and matcher** | 100k/300k/1M entries; exact/prefix/substring/multi-token/fuzzy/no-match/Unicode; current versus generation cache/top-K | What are first/subsequent query p50/p95/p99, recall@40 and memory trade-offs? |
| **Interactive scheduling** | Debounce 0/50/100 ms; 1/2/4 workers; scripted typing and rapid navigation | How much obsolete CPU/I/O is avoided, and what happens to first local/file/paint latency? |
| **Explorer listings/caches** | 1k/10k/100k-entry folders; 20 rapid navigations; icon limits; preview/thumbnail 64/256 MiB caps | Time to first/full row, cancelled work, GDI/handles, cache-hit writes and idle memory. |
| **Volume matrix** | Existing C: NTFS NVMe and D: exFAT USB SSD; optional identical approved fixture on NTFS HDD/SATA SSD | Which settings transfer across filesystems/hardware, and which do not? |

### 5.2 Required metrics

- **Time:** wall, user CPU, kernel CPU; first local row/result, first file result, full listing and final offscreen paint/render.
- **Storage phases:** walk, assemble, aggregate, path-index build, snapshot save/load, USN read, dirty-map, re-list, incremental update, rebuild and feed export.
- **Work counters:** entries, directories, directory-enumeration calls, extra metadata calls, maximum shared/local queue, active directories, maximum retained chunks, records/read call and fallback count.
- **Memory:** peak/current working set, private working set, private commit, shared commit where available, page faults, thread count and GDI/handle counts. Cross-check internal byte accounting against OS counters.
- **I/O:** all six logical `IO_COUNTERS` values where available; ETW/WPR physical disk service time, queue depth and read/write bytes for hardware claims.
- **Quality:** exact entry counts and logical/allocated/physical totals; hard-link/ADS/compressed/sparse/WOF explanations; Search recall@K against exhaustive scoring; partial/failed result counts.

### 5.3 Experiment method

1. Record commit, Rust toolchain, Windows build, power plan, drive/filesystem details, fixture manifest and background load. Use synthetic queries and redact/aggregate personal paths.
2. Discard one warmup. Use seven interleaved **ABBA** repetitions for scan comparisons, 30 warm queries per scenario and five new-process loads. Randomize query order within the fixed corpus.
3. Label every run warm-resident, process-cold/page-cache-warm or system-cold. Do not mix them in one average.
4. Report median, p95, IQR, min/max, sample count, failures and outliers. Do not hide a failed or fallback run by averaging only successes.
5. Defer timing when background CPU is sustained above roughly 15% for 60 seconds or storage is actively saturated. Do not kill unrelated processes to make a run pass.
6. Apply the proposed adoption gate only after correctness passes: ≥10% median gain, ≤5% p95 regression; memory changes need about 10% lower peak private commit with ≤5% wall regression. Record any exception and its reason.

### 5.4 Correctness oracles

- Enumeration backends return equivalent visible entries and sizes, or a documented ACL/reparse/WOF/hard-link difference.
- Incremental refresh equals a full scan of the same final fixture; ambiguous/journal-gap cases force fallback.
- Snapshot/feed corruption is detected and never published as a complete new generation.
- Top-K and cached matching preserve exhaustive recall@40 and deterministic tie order.
- Cancellation leaves no live worker, handle or obsolete generation publishing results.
- Denied-folder fixtures expose no raw USN/MFT/feed names or existence outside the user's scope.

## 6. Owner-PC runbook

### 6.1 Safety and approval boundary

Default runs are local, headless/offscreen and non-elevated. Do **not** drop caches, delete/resize journals, change Defender, defragment, dismount/format, install/update comparison tools, automate a visible desktop, interrupt owner applications or terminate unrelated processes. Raw MFT/volume access, elevated WPR, fixture writes and advanced hard-link/ADS/junction/ACL cases require separate explicit approval. Keep raw snapshots, feeds, traces and fixture manifests under owner-only NTFS ACLs; publish only aggregated/redacted results and keep raw output out of Git ([storage adapter][target-storage-adapter]).

### 6.2 Use the inspected implementation, not this research branch

This research branch is based on `main` and does not contain the target applications. From the owner's existing clone, create a separate detached worktree at the inspected commit:

```powershell
$source = 'D:\LyfeOS\private\LyfeOS'
$repo = 'D:\LyfeOS\build\storage-search-live-dc87098'
git -C $source fetch origin main feature/storage-search-live
git -C $source worktree add --detach $repo dc87098424b7d6dec372543bfd3df34c0000c868
```

Use a separate target directory for an offline release build:

```powershell
$env:CARGO_TARGET_DIR = 'D:\LyfeOS\build\cargo-target-storage-research'
$env:CARGO_INCREMENTAL = '0'
$env:CARGO_NET_OFFLINE = 'true'
cargo build --release --offline --manifest-path "$repo\apps\storage\Cargo.toml" --bins
cargo build --release --offline --manifest-path "$repo\apps\search\Cargo.toml"
cargo build --release --offline --manifest-path "$repo\apps\explorer\Cargo.toml"
```

Record at minimum:

```powershell
git -C $repo rev-parse HEAD
rustc --version --verbose
cargo --version
Get-ComputerInfo | Select-Object WindowsProductName,WindowsVersion,OsBuildNumber
Get-CimInstance Win32_Processor | Select-Object Name,NumberOfCores,NumberOfLogicalProcessors
Get-CimInstance Win32_PhysicalMemory | Measure-Object Capacity -Sum
Get-Volume | Select-Object DriveLetter,FileSystem,DriveType,Size,SizeRemaining
Get-PhysicalDisk | Select-Object FriendlyName,MediaType,BusType
powercfg /getactivescheme
```

Some hardware queries can require elevation or return incomplete data; record that limitation rather than bypassing it.

### 6.3 Existing read-only starting points

Storage's CLI supports `scan`, `folder-size`, `largest` and `refresh-status`. Start with pure enumeration and avoid retaining CSV/path output:

```powershell
$storage = "$env:CARGO_TARGET_DIR\release\storage-cli.exe"
& $storage scan 'C:\Program Files' --threads 8 --priority below --queue-cap 2048 --profile --out NUL
& $storage scan 'C:\Program Files' --threads 1 --priority below --queue-cap 2048 --profile --out NUL
& $storage scan 'C:\Program Files' --threads 12 --priority below --queue-cap 2048 --profile --out NUL
```

Repeat the actual buffer/queue variants only after those knobs exist in the candidate build; the inspected revision does not expose every proposed knob. `refresh` writes a cache and change tests write fixture data, so do not run them against personal trees. Use a disposable synthetic fixture and a copied cache after separate approval. `refresh-status` is the read-only starting point.

For Search, use the existing headless tools from the target checkout:

```powershell
cargo bench --offline --manifest-path "$repo\apps\search\Cargo.toml" --bench search_bench
powershell -File "$repo\apps\search\scripts\gui-bench.ps1" -CargoTargetDir $env:CARGO_TARGET_DIR
powershell -File "$repo\apps\search\scripts\measure.ps1" -CargoTargetDir $env:CARGO_TARGET_DIR
```

`idle-feed.ps1` has required `-Binaries` and `-Fixture` parameters; do not run it without an approved synthetic fixture. After that fixture exists, pass the explicit Search binary and fixture paths, and use `-AfterDismissal` only for the approved warm-idle scenario. The script creates per-run fixture directories, so its writes are not read-only.

The historical 66-file GUI corpus is insufficient for the proposed scaling conclusions; add a synthetic 100k/300k/1M feed and fixed query corpus in the candidate benchmark change. Older reports mention `tools/bench.ps1`, but no `tools/` directory exists in the inspected tree. Do not assume that script exists or claim six I/O counters from `measure.ps1`, which samples only working set/private memory/CPU.

For Explorer, use CLI/offscreen rendering and headless tests. Scripts that post messages to real windows or perform visible-desktop automation are excluded by default.

### 6.4 Execution order

1. **P0 baseline:** verify memory arithmetic and collect process counters on the unmodified target. Repeat the reported `C:\Program Files` scenario only as a historical comparison, not as a controlled cross-tool benchmark.
2. **P1 enumeration:** run the buffer/thread/queue matrix with seven ABBA repetitions. Include one very wide directory and one deep directory in the approved synthetic fixture.
3. **P3 snapshot:** measure current save/load before testing streaming or mapping. Keep process-cold/page-cache-warm and warm-resident results separate.
4. **P2 USN:** only on an approved disposable NTFS fixture, run the dirty-folder/change-type matrix. Inject journal-gap/rollover states in tests; never delete or resize the owner's real journal to force one.
5. **P4 Search:** run the fixed query corpus against 100k/300k/1M synthetic feeds, then scripted typing/debounce tests. Report recall@40 and partial results alongside speed.
6. **P5 Explorer:** run headless listing/navigation/icon/preview scenarios. Measure handles, memory and logical writes before considering any physical-write claim.
7. **P7 volumes:** repeat like-for-like scenarios on C: and D:, recognizing that exFAT cannot exercise NTFS MFT/USN. Add HDD/SATA SSD only with an identical approved fixture.
8. **Optional system-cold:** only in a separately approved maintenance window. Otherwise write **“system-cold not measured”** in the report.

For optional ETW diagnostics, first run `wpr -profiles` and record the exact installed profiles and command used. Elevated tracing requires separate approval; do not install the Windows ADK solely for this study ([WPR][ms-wpr]).

### 6.5 Result record

Use one row per run and retain the raw local log under an ignored, owner-only directory:

```text
date_utc, commit, scenario, variant, volume, filesystem, fixture_entries,
cache_state, repetition, background_cpu, wall_ms, user_cpu_ms, kernel_cpu_ms,
p50_ms, p95_ms, peak_ws_bytes, peak_private_ws_bytes, peak_private_commit_bytes,
logical_read_ops, logical_read_bytes, logical_write_ops, logical_write_bytes,
physical_disk_source, dir_calls, max_shared_queue, max_local_queue,
max_retained_chunks, fallbacks, failures, recall_at_40, notes
```

Do not place personal paths, raw feed contents, raw MFT/USN names or sensitive traces in the PR. Summarize aggregated results and link only to appropriately redacted local artifacts.

## 7. Expected outcome and open questions

This plan should first produce trustworthy measurements and correctness gates, then incremental improvements that can be adopted independently. It should not produce a claim that MFT or Everything is universally faster, or that one thread count is optimal for every volume.

Open questions that only owner-PC measurements can answer:

- Whether larger enumeration buffers reduce calls enough to justify their memory on NVMe and HDD.
- Whether 4/6/8/12 workers improve total throughput without harming foreground response.
- How much true incremental USN refresh beats the current full-tree rebuild at realistic dirty ratios.
- Whether read-only snapshot/feed mapping reduces private commit or merely shifts cost into shared working set/page faults.
- How much generation caching improves Search p95 while preserving freshness and recall.
- Which shell/icon/preview allocations account for the reported warm-idle memory above target.
- Whether live unprivileged USN reading is supported and privacy-safe on the owner's exact Windows build; until then, retain fallback and mark it unverified.

Everything's own documentation describes NTFS indexing and use of Windows-maintained USN journals, which is useful prior art but not evidence of its memory/CPU use on this PC ([Everything indexes][everything-indexes]). If Everything is already installed, measure its whole process tree separately; do not install or start it automatically for this study.

## Sources

### Inspected repository code and reports

- [Storage parallel walk][target-walk], [tree/model/path index][target-model], [refresh engine][target-engine], [MFT parser][target-mft], [USN reader][target-usn], [snapshot cache][target-cache] and [complete-scan changes][target-changes].
- [Search bounded file scan][target-filescan], [storage feed][target-storage-feed], [source selection/engine][target-search-engine], [matcher][target-matcher], [ranking][target-rank] and [UI scheduling][target-search-ui].
- [Explorer listing/navigation][target-explorer], [shell icons][target-icons] and [preview/thumbnail cache][target-thumbs].
- [Storage phase 4][target-storage-report4], [phase 5][target-storage-report5], [phase 6][target-storage-report6], [Search live-feed report][target-search-live-feed], [storage adapter contract][target-storage-adapter], [Explorer status][target-explorer-report], [Search README][target-search-readme] and [Storage README][target-storage-readme].

### Microsoft Windows documentation and SDK evidence

- Directory enumeration: [FILE_ID_BOTH_DIR_INFO][ms-file-id-both-dir-info], [GetFileInformationByHandleEx][ms-get-file-info], [FindFirstFileExW][ms-find-first-file-ex], [FINDEX_INFO_LEVELS][ms-findex-info-levels] and [ReadDirectoryChangesW][ms-read-directory-changes].
- Change journals: [change journals][ms-change-journals], [fsutil usn][ms-fsutil-usn], [journal identifiers][ms-usn-identifier], [operation list][ms-change-journal-operations], [READ_USN_JOURNAL_DATA_V1][ms-read-usn-journal-v1], [USN_RECORD_V2][ms-usn-record-v2] and [FSCTL_ENUM_USN_DATA][ms-enum-usn-data].
- MFT and identity: [MFT overview][ms-mft], [MFT developer notes][ms-mft-developer], [MFT reservation/fragmentation][ms-mft-fragmentation], [NTFS_VOLUME_DATA_BUFFER][ms-ntfs-volume-data], [CreateFile direct-access warning][ms-createfile] and [file-ID lifetime][ms-file-id-extd-both-dir].
- Memory and tracing: [file mapping][ms-file-mapping], [PROCESS_MEMORY_COUNTERS_EX2][ms-process-memory-counters], [GetProcessIoCounters][ms-process-io-counters], [IO_COUNTERS][ms-io-counters], [GetProcessTimes][ms-get-process-times], [WPR introduction][ms-wpr] and [WPR storage-contention exercise][ms-wpr-exercise2].
- SDK/API implementation evidence: [official winioctl.h revision][winioctl-header] and [BuildXL USN caller][buildxl-usn].

### Other references

- [Rust BinaryHeap][rust-binary-heap], [AMD Ryzen 5 9600X][amd-9600x] and [Everything indexing documentation][everything-indexes].

[target-walk]: https://github.com/heylyfe/LyfeOS/blob/dc87098424b7d6dec372543bfd3df34c0000c868/apps/storage/src/walk.rs
[target-model]: https://github.com/heylyfe/LyfeOS/blob/dc87098424b7d6dec372543bfd3df34c0000c868/apps/storage/src/model.rs
[target-engine]: https://github.com/heylyfe/LyfeOS/blob/dc87098424b7d6dec372543bfd3df34c0000c868/apps/storage/src/engine.rs
[target-mft]: https://github.com/heylyfe/LyfeOS/blob/dc87098424b7d6dec372543bfd3df34c0000c868/apps/storage/src/mft.rs
[target-usn]: https://github.com/heylyfe/LyfeOS/blob/dc87098424b7d6dec372543bfd3df34c0000c868/apps/storage/src/usn.rs
[target-cache]: https://github.com/heylyfe/LyfeOS/blob/dc87098424b7d6dec372543bfd3df34c0000c868/apps/storage/src/cache.rs
[target-changes]: https://github.com/heylyfe/LyfeOS/blob/dc87098424b7d6dec372543bfd3df34c0000c868/apps/storage/src/changes.rs
[target-filescan]: https://github.com/heylyfe/LyfeOS/blob/dc87098424b7d6dec372543bfd3df34c0000c868/apps/search/src/providers/filescan.rs
[target-storage-feed]: https://github.com/heylyfe/LyfeOS/blob/dc87098424b7d6dec372543bfd3df34c0000c868/apps/search/src/storage_feed.rs
[target-search-engine]: https://github.com/heylyfe/LyfeOS/blob/dc87098424b7d6dec372543bfd3df34c0000c868/apps/search/src/engine.rs
[target-matcher]: https://github.com/heylyfe/LyfeOS/blob/dc87098424b7d6dec372543bfd3df34c0000c868/apps/search/src/matcher.rs
[target-rank]: https://github.com/heylyfe/LyfeOS/blob/dc87098424b7d6dec372543bfd3df34c0000c868/apps/search/src/rank.rs
[target-search-ui]: https://github.com/heylyfe/LyfeOS/blob/dc87098424b7d6dec372543bfd3df34c0000c868/apps/search/src/ui/app.rs
[target-explorer]: https://github.com/heylyfe/LyfeOS/blob/dc87098424b7d6dec372543bfd3df34c0000c868/apps/explorer/src/main.rs
[target-icons]: https://github.com/heylyfe/LyfeOS/blob/dc87098424b7d6dec372543bfd3df34c0000c868/apps/explorer/src/shellicons.rs
[target-thumbs]: https://github.com/heylyfe/LyfeOS/blob/dc87098424b7d6dec372543bfd3df34c0000c868/apps/explorer/src/thumbs.rs
[target-storage-report4]: https://github.com/heylyfe/LyfeOS/blob/dc87098424b7d6dec372543bfd3df34c0000c868/docs/storage/PHASE4_REPORT.md
[target-storage-report5]: https://github.com/heylyfe/LyfeOS/blob/dc87098424b7d6dec372543bfd3df34c0000c868/docs/storage/PHASE5_REPORT.md
[target-storage-report6]: https://github.com/heylyfe/LyfeOS/blob/dc87098424b7d6dec372543bfd3df34c0000c868/docs/storage/PHASE6_REPORT.md
[target-search-live-feed]: https://github.com/heylyfe/LyfeOS/blob/dc87098424b7d6dec372543bfd3df34c0000c868/apps/search/LIVE_FEED_REPORT.md
[target-storage-adapter]: https://github.com/heylyfe/LyfeOS/blob/dc87098424b7d6dec372543bfd3df34c0000c868/apps/search/STORAGE_ADAPTER.md
[target-explorer-report]: https://github.com/heylyfe/LyfeOS/blob/dc87098424b7d6dec372543bfd3df34c0000c868/docs/explorer/EXPLORER_P0P1_REPORT.md
[target-search-readme]: https://github.com/heylyfe/LyfeOS/blob/dc87098424b7d6dec372543bfd3df34c0000c868/apps/search/README.md
[target-storage-readme]: https://github.com/heylyfe/LyfeOS/blob/dc87098424b7d6dec372543bfd3df34c0000c868/apps/storage/README.md
[ms-file-id-both-dir-info]: https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-file_id_both_dir_info
[ms-get-file-info]: https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-getfileinformationbyhandleex
[ms-find-first-file-ex]: https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-findfirstfileexw
[ms-findex-info-levels]: https://learn.microsoft.com/en-us/windows/win32/api/minwinbase/ne-minwinbase-findex_info_levels
[ms-read-directory-changes]: https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-readdirectorychangesw
[ms-change-journals]: https://learn.microsoft.com/en-us/windows/win32/fileio/change-journals
[ms-fsutil-usn]: https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/fsutil-usn
[ms-usn-identifier]: https://learn.microsoft.com/en-us/windows/win32/fileio/using-the-change-journal-identifier
[ms-change-journal-operations]: https://learn.microsoft.com/en-us/windows/win32/fileio/change-journal-operations
[ms-read-usn-journal-v1]: https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-read_usn_journal_data_v1
[ms-usn-record-v2]: https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-usn_record_v2
[ms-enum-usn-data]: https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ni-winioctl-fsctl_enum_usn_data
[ms-mft]: https://learn.microsoft.com/en-us/windows/win32/fileio/master-file-table
[ms-mft-developer]: https://learn.microsoft.com/en-us/windows/win32/devnotes/master-file-table
[ms-mft-fragmentation]: https://learn.microsoft.com/en-us/troubleshoot/windows-server/backup-and-storage/ntfs-reserves-space-for-mft
[ms-ntfs-volume-data]: https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-ntfs_volume_data_buffer
[ms-createfile]: https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew
[ms-file-id-extd-both-dir]: https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntifs/ns-ntifs-_file_id_extd_both_dir_information
[ms-file-mapping]: https://learn.microsoft.com/en-us/windows/win32/memory/file-mapping
[ms-process-memory-counters]: https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-process_memory_counters_ex2
[ms-process-io-counters]: https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-getprocessiocounters
[ms-io-counters]: https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-io_counters
[ms-get-process-times]: https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getprocesstimes
[ms-wpr]: https://learn.microsoft.com/en-us/windows-hardware/test/wpt/introduction-to-wpr
[ms-wpr-exercise2]: https://learn.microsoft.com/en-us/windows-hardware/test/wpt/optimizing-performance-and-responsiveness-exercise-2
[winioctl-header]: https://github.com/microsoft/win32metadata/blob/f1ccbb0019072335b0142cc6d140127d203d034a/generation/WinSDK/RecompiledIdlHeaders/um/winioctl.h#L11573-L11576
[buildxl-usn]: https://github.com/microsoft/BuildXL/blob/09eb299c9c2056287702a36ea94f3f9e0c1db029/Public/Src/Utilities/Native/IO/Windows/FileSystem.Win.cs#L1164
[rust-binary-heap]: https://doc.rust-lang.org/std/collections/struct.BinaryHeap.html
[amd-9600x]: https://www.amd.com/en/products/processors/desktops/ryzen/9000-series/amd-ryzen-5-9600x.html
[everything-indexes]: https://www.voidtools.com/support/everything/indexes/
