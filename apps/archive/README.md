# archive

Safe archive extraction and integrity checking for LyfeOS. Standalone Rust
crate (`publish = false`), no Python runtime, no copyleft dependencies — see
[DEPENDENCIES.md](DEPENDENCIES.md) for the full licence audit.

Supported formats: **zip** (stored and deflate entries), **tar**, **tar.gz**,
**7z** (LZMA/LZMA2 and copy codecs). Format is detected from magic bytes, not
the file extension.

## Security model

- **Path traversal protection** — every entry name is validated before a
  single byte is written. Absolute paths (`/x`, `C:\x`, `\\server\x`),
  `..` components, `:` (drive letters and NTFS alternate data streams), NUL
  bytes, and non-UTF-8 names are rejected with `ArchiveError::InvalidEntryPath`.
  Both `/` and `\` are treated as separators on all platforms.
- **Symlink-escape protection** — link entries (symlinks, hardlinks, 7z
  reparse points) are never created on disk. Pre-existing symlinks inside the
  destination are refused, parent directories are created component-by-component
  without following symlinks, and canonical paths are verified to stay inside
  the destination.
- **Destination validation** — the destination must be a directory and must
  not itself be a symlink (`DestinationNotDirectory` / `DestinationSymlink`).
- **Safe overwrite** — existing output files fail the extraction by default
  (`OverwriteBehavior::Error`). `Skip` keeps existing files; `Replace` opt-in
  still refuses symlinks and non-regular files (`UnsafeOverwrite`). Files are
  always created with `create_new`, never truncated open.
- **Zip-bomb protection** — `ExtractionLimits` caps entry count (100 000),
  per-entry size (1 GiB), total written bytes (8 GiB), and compression ratio
  (1000:1, checked up front when the archive declares both sizes). Limits are
  enforced again while streaming; partial files are deleted on failure.
- **Corrupt-archive handling** — malformed input maps to clear
  `ArchiveError::CorruptArchive` / `ChecksumMismatch` variants; zip CRC32 and
  7z CRC checks are verified while streaming. Errors, never panics.
- **Never execute** — the crate only writes file data. On Unix, extracted
  files are created with mode `0644` and directories `0755` regardless of
  archived permissions, so nothing extracted is executable. There is no API
  that runs extracted content.
- **Streaming** — entries are copied in 64 KiB chunks with SHA-256 computed
  on the fly; whole archives/entries are never buffered in memory.

## Usage

```rust
use archive::{extract_archive, verify_archive_digest, ExtractionOptions};
use std::path::Path;

// Optional: pin the archive to a known SHA-256 before extracting.
verify_archive_digest(Path::new("backup.zip"), "<64 hex chars>")?;

let report = extract_archive(
    Path::new("backup.zip"),
    Path::new("D:\\LyfeOS\\restored"),
    &ExtractionOptions::default(),
)?;
println!("archive sha256: {}", report.archive_sha256);
for entry in &report.entries {
    println!("{}  {}", entry.sha256, entry.path.display());
}
```

## Default decisions

- Overwrite policy: **error** (fail rather than clobber).
- Symlink policy: **skip and report** (never create links); `SymlinkPolicy::Error`
  aborts instead. There is no "allow" policy.
- Zip compression methods: **stored + deflate only**; bzip2/lzma/zstd/xz/ppmd
  and encrypted entries are rejected with clear errors.
- 7z: **unencrypted LZMA/LZMA2/copy only**; encrypted headers, BCJ2, and
  other codecs are rejected.
- Special files (devices, fifos, sockets, tar sparse entries) are **skipped
  and reported**, never created.
- Archived permissions and timestamps are **not preserved** (files `0644`,
  dirs `0755` on Unix; no exec bits ever).
- Entry names must be **UTF-8**.

## Limitations

- TOCTOU: canonical-path checks narrow symlink races but cannot eliminate
  them against a concurrent local attacker with write access to the
  destination. Extract into a freshly created directory you control.
- Windows device names (`CON`, `NUL`, ...) and trailing dots/spaces are not
  filtered; the OS rejects or normalises them, which surfaces as an I/O error
  or a name collision caught by the overwrite policy.
- tar sparse files and PAX global headers are skipped (reported as
  `SpecialFile`).
- Tests run on Linux; the crate is compile-checked for
  `x86_64-pc-windows-msvc` (`cargo check --target x86_64-pc-windows-msvc
  --all-targets`) but not executed on Windows yet.

## Tests

```sh
cargo test                                                    # Linux
cargo check --target x86_64-pc-windows-msvc --all-targets     # Windows compile check
```

`tests/hostile.rs` covers zip-slip, absolute paths, ADS names, symlink and
hardlink entries, pre-existing-symlink escapes, zip bombs (streaming cap and
declared-ratio cap), entry-count caps, corrupt/truncated archives, CRC
corruption, and all overwrite behaviours. Hostile fixtures are built by
patching valid archives at the byte level so they are genuinely malicious.
`tests/roundtrip.rs` covers normal extraction for all four formats, SHA-256
known vectors, per-entry digests, a 32 MiB streamed entry, and exec-bit
stripping.
