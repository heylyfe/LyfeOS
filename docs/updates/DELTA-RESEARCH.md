# Delta update research and design

## Decision

Use a small, clean-room, per-file content-defined chunker (`updater-cdc-v1`) with SHA-256 chunk descriptors and a signed delta sidecar. Reuse unchanged files and identical old chunks, download only missing ranges, and use the existing verified full-file download when missing ranges cost at least the whole file or chunk download/assembly fails. The embedding caller must select the full release when a sidecar is absent or fails verification; no high-level sidecar-fetch fallback is implemented yet. Do not import any of the researched projects in this change.

This is a functional reference implementation, not a bandwidth benchmark or a claim of production readiness. The current `OldFile` API holds file data in memory for deterministic tests. A production integrator must replace that with bounded streaming I/O, free-space checks, and a persistent cache-size limit before enabling delta updates for large applications. `Updater::update` continues to use the existing full-download path until that integration is reviewed.

## Upstream research

| Project | Primary source and observed revision | Licence evidence | Relevance and decision |
| --- | --- | --- | --- |
| bsdiff | Original project: https://www.daemonology.net/bsdiff/ . Embeddable C implementation: https://github.com/mendsley/bsdiff , commit `b817e9491cf7b8699c8462ef9e2657ca4ccd7667` | https://github.com/mendsley/bsdiff/blob/master/LICENSE — BSD-2-Clause; original copyright 2003–2005 Colin Percival and 2012 Matthew Endsley | Binary diff/patch, not content-defined chunking. The original documents high memory use and bzip2 use. Useful as a comparison point, but patch generation/application would add native-code and malformed-patch attack surface. Not imported. |
| zstd dictionaries | https://github.com/facebook/zstd (now redirected to `meta/zstd`), commit `6b69fd7c7df1e3568d25217e1f1ca14e128c5718`; manual: https://github.com/facebook/zstd/blob/dev/doc/zstd_manual.html | https://github.com/facebook/zstd/blob/dev/LICENSE — BSD-3-Clause; https://github.com/facebook/zstd/blob/dev/COPYING — GPL-2.0; README states “BSD OR GPLv2” | Dictionary training can improve compression for families of similar small payloads. Optional future compression layer only: sign and version the dictionary, pin decoder compatibility, and retain an uncompressed full fallback. No zstd dependency or dictionary is added here. |
| casync | https://github.com/systemd/casync , commit `b4b7e5606f785572b78a43626a27a45fe3df2fbd` (commit date 2023-06-04); design: https://github.com/systemd/casync/blob/main/README.md | https://github.com/systemd/casync/blob/main/LICENSE.LGPL2.1 — LGPL 2.1 text; `src/cachunker.c` declares `SPDX-License-Identifier: LGPL-2.1+`, meaning LGPL-2.1-or-later | Directly relevant design evidence: variable content-defined chunks, strong hashes, chunk indexes, HTTP chunk stores, and reuse across versions. Its buzhash and cross-file serialization are not copied. LGPL obligations and the old observed maintenance head require explicit review before any adoption. Not imported. |
| Courgette | Official directory: https://chromium.googlesource.com/chromium/src/courgette/ ; observed head short ID `b4920ae`, pinned-view URL https://chromium.googlesource.com/chromium/src/+/b4920ae/courgette/ | Chromium source headers use a BSD-style licence; Chromium LICENSE is BSD-3-Clause: https://chromium.googlesource.com/chromium/src/+/main/LICENSE and mirror https://github.com/chromium/chromium/blob/main/LICENSE . Courgette `third_party` notices must be reviewed separately, including its bundled licence texts | Executable-aware binary diffing and assembly adjustment, especially relevant to PE files, not general content-defined chunking. It would require format parsers and careful malformed-input testing. No Courgette code is imported; resolve a full commit and all third-party notices before any future evaluation. |

No performance figures from upstream are treated as LyfeOS measurements. No upstream code, binaries, dictionaries, or licence-restricted fixtures are included in Git.

## Signed sidecar format

`app-delta-v1` is a canonical JSON envelope containing `delta` and an Ed25519 `signature`. The signed `DeltaManifest` contains:

- `format`, the full release’s 64-character lowercase hex `release_id`, `application`, and semantic `version`;
- files strictly sorted by path, each with the full file’s path, size, SHA-256, and full-download URL;
- `algorithm: updater-cdc-v1`, validated min/avg/max chunk sizes, and chunks containing new-file offset, length, SHA-256, and HTTPS URL.

`verify_delta` requires the sidecar signature and checks the full release binding: release ID, application, version, complete file set, paths, sizes, whole-file hashes, and URLs must match the already verified `app-release-v1` manifest. This prevents a valid delta for one release being applied to another. Sidecars are limited to 4 MiB and 65,536 total chunks. Unknown fields, non-canonical JSON, duplicate or unsorted files, invalid paths, overlapping chunks, non-HTTPS URLs, and invalid hashes are rejected.

The sidecar is separate so existing full manifests remain valid and older clients can ignore it and use the full download. A production release index must also be signed; `app-release-index-v1` provides signed stable/beta candidates and a monotonic sequence for the embedding app to persist.

## Chunking and planning

The clean-room chunker uses a deterministic gear-table rolling hash. A boundary is considered after `min_size`, with an average-size mask, and is forced at `max_size`. Default sizes are 64 KiB minimum, 256 KiB average, and 1 MiB maximum; tests use smaller deterministic values. Chunk boundaries depend on content rather than only fixed offsets, so insertions can preserve later chunks.

Planning performs these checks:

1. Hash the caller-supplied old file data before reuse. Proving that those bytes belong to the verified active release remains the embedding caller’s responsibility.
2. Reuse a whole file only when its actual size and SHA-256 equal the new signed file.
3. Chunk old data with the new file’s signed parameters and match chunks by both length and SHA-256.
4. Download only missing ranges. If metadata is missing or missing ranges cost at least the whole file, select full download instead.
5. Assemble chunks in signed offset order and verify the complete file’s signed size and SHA-256 before renaming it into staging.

The initial implementation chunks per file rather than across file boundaries. Cross-file deduplication is a future option after cache identity, retention, and streaming behavior are designed; it is not claimed here.

## Resume, retry, and fallback

Completed chunks are stored by their verified SHA-256 under the integrator-supplied cache root. Every cache hit is read and re-hashed. A corrupt cache entry is deleted and fetched again. Incomplete `.part` and assembly files are never trusted and are removed on failure. Completed chunks and fully assembled outputs survive an interrupted call. A later call re-hashes an existing output and skips it only when its signed size and whole-file hash match; an invalid existing output is rejected rather than overwritten. Resume is at completed-chunk/file granularity, not a byte offset within an interrupted chunk.

`DownloadOptions` allows 1–4 attempts per missing chunk, defaulting to 2. `fallback_on_error` defaults to true. A full fallback uses the existing `ReleaseSource`, restarts the whole file, enforces its signed size, and verifies its whole-file SHA-256 before output. A bad chunk or bad full response is never accepted. Cache roots must be on the same volume as staging, protected by ACLs, and subjected to free-space and cache-size checks by the integrator.

Functional tests cover deterministic chunking, reuse after insertions, signed-sidecar tampering, completed-chunk resume, resume after an earlier file was fully output, corrupt caches, automatic retry, full fallback, bad full hashes, and unchanged-file reuse. They do not measure compression ratio, network savings, memory use, or Windows filesystem behavior.
