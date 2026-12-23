# archive

Safe archive extraction, zip creation and integrity checking for LyfeOS, with
a window on Windows. Standalone Rust
crate (`publish = false`), no Python runtime, no new CLI dependencies, and no
copyleft dependencies — see [DEPENDENCIES.md](DEPENDENCIES.md) for the full
licence audit.

**Windows verification status: nothing ran on Windows.** The agent ran the
tests on Linux only. An MSVC compile-check does not execute Windows code. Use
the [owner PC steps](../../docs/OWNER-PC-CLIPBOARD-ARCHIVE.md) for manual
Windows validation.

Supported formats: **zip** (stored and deflate entries), **tar**, **tar.gz**,
**gz** (one file),
**7z** (LZMA/LZMA2 and copy codecs). Format is detected from magic bytes, not
the file extension. Password-protected zip (AES and the old cipher) and 7z
open with their password. New archives are always plain zip.

## Window

`archive.exe` on its own, or with one archive, opens the window. Drop an
archive on it (or **Open archive**) to see what is inside, type the password if
it asks for one, then **Extract to**. Drop files and folders (or **Add files**,
**Add folder**), then **Save zip**. Work runs in the background; **Stop**
cancels it. When more than one file is already there, it offers to do the same
for all of them. Ran under Wine only.

## Daily-use CLI

From `apps/archive`:

```sh
cargo run --locked -- extract "backup.zip" "D:\LyfeOS\restored"
```

Or run the built binary directly:

```powershell
.\target\release\archive.exe extract "backup.zip" "D:\LyfeOS\restored"
```

`archive create "new.zip" "D:\photos" notes.txt` makes a zip. It never replaces
an existing file, skips links and leaves the originals alone. A locked archive
asks for its password, which shows while you type it.

The CLI prints distinct **Hashing archive**, **Planning archive**, **Plan
ready**, **Extracting**, and **Completed** states. Entry progress includes the
current entry name, entry number, entry bytes, total bytes, and percentages
when totals are known.

- Type `cancel` and press Enter to stop. Input is polled during hashing,
  streaming, and overwrite prompts. A cancel typed during metadata planning is
  handled when that phase completes.
- Cancellation removes a partially written new file or temporary replacement.
  Files completed earlier remain in place.
- If an output exists, the CLI asks before touching it. Type `yes` to replace,
  `no` to keep the existing file and skip the entry, or `cancel` to stop.
  Closed input fails safely; it never means yes.
- An approved replacement is written to a sibling temporary file, synced, and
  renamed only after success. Cancellation or an I/O failure before the commit
  preserves the original and removes the temporary file.

## Library usage

```rust
use archive::{extract_archive, verify_archive_digest, ExtractionOptions};
use std::path::Path;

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

`extract_archive_with_control` accepts an `ExtractionControl` implementation
for progress, cancellation, and overwrite responses. Progress callbacks return
`ArchiveError::Cancelled` to stop. `OverwriteBehavior::Replace` calls
`confirm_overwrite` before replacing a regular file; without a confirmation
implementation it fails with `OverwriteConfirmationRequired` and preserves the
existing file.

## Security model

- **Path traversal protection** — every entry name is validated before a
  single byte is written. Absolute paths (`/x`, `C:\x`, `\\server\x`), `..`
  components, `:` (drive letters and NTFS alternate data streams), NUL bytes,
  non-UTF-8 names, Windows device names, and trailing dots/spaces are rejected.
  Both `/` and `\` are treated as separators on all platforms.
- **Symlink-escape protection** — link entries (symlinks, hardlinks, 7z
  reparse points) are never created on disk. Pre-existing symlinks inside the
  destination are refused, parent directories are created component-by-component
  without following symlinks, and canonical paths are verified to stay inside
  the destination.
- **Destination validation** — the destination must be a directory and must
  not itself be a symlink (`DestinationNotDirectory` / `DestinationSymlink`).
- **Safe overwrite** — existing output files fail library extraction by default
  (`OverwriteBehavior::Error`). `Skip` keeps existing files. `Replace` requires
  explicit confirmation and still refuses symlinks and non-regular files.
  Confirmed replacements use `create_new` temporary files and a final rename;
  existing files are never truncated open.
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
  on the fly; whole archives/entries are never buffered in memory. Hashing and
  extraction emit progress through the same control interface.

## Default decisions

- Library overwrite policy: **error** (fail rather than clobber). The daily-use
  CLI instead asks per existing file and never treats closed input as approval.
- Symlink policy: **skip and report** (never create links); `SymlinkPolicy::Error`
  aborts instead. There is no "allow" policy.
- Zip compression methods: **stored + deflate only**; bzip2/lzma/zstd/xz/ppmd
  are rejected with clear errors.
- 7z: **LZMA/LZMA2/copy only**; BCJ2 and other codecs are rejected.
- Passwords are used for reading only, never stored, and hidden from debug
  output. The formats cannot always tell a wrong password from damage, so one
  error covers both. Nothing encrypted is written: making locked zips was not
  asked for.
- Special files (devices, fifos, sockets, tar sparse entries) are **skipped
  and reported**, never created.
- Archived permissions and timestamps are **not preserved** (files `0644`,
  dirs `0755` on Unix; no exec bits ever).
- Entry names must be **UTF-8**.

## Limitations

- TOCTOU: canonical-path checks and same-directory replacement narrow symlink
  races but cannot eliminate them against a concurrent local attacker with
  write access to the destination. Extract into a freshly created directory
  you control.
- Cancellation during metadata planning is handled at the next progress event
  after planning; hashing and streaming are polled every 64 KiB.
- tar sparse files and PAX global headers are skipped (reported as
  `SpecialFile`).
- **Nothing ran on Windows.** Linux tests and an MSVC compile-check do not
  prove Windows console input, rename, ACL, path, or clipboard behavior.

## Tests

```sh
cargo test --locked --all-targets
cargo check --locked --target x86_64-pc-windows-msvc --all-targets
```

`tests/hostile.rs` covers zip-slip, absolute paths, ADS names, symlink and
hardlink entries, pre-existing-symlink escapes, zip bombs (streaming cap and
declared-ratio cap), entry-count caps, corrupt/truncated archives, CRC
corruption, and overwrite refusal without confirmation.
`tests/roundtrip.rs` covers normal extraction for all four formats, SHA-256
known vectors, per-entry digests, a 32 MiB streamed entry, and exec-bit
stripping. `tests/control.rs` covers progress sequences, hashing and streaming
cancellation, partial cleanup, declined/approved overwrite, and cancellation
during an approved replacement. `tests/cli.rs` runs the actual CLI and checks
visible progress, yes/no responses, cancellation, and closed-input safety.

See the [owner PC steps](../../docs/OWNER-PC-CLIPBOARD-ARCHIVE.md) for the
manual Windows checklist. Those steps are instructions for the owner, not
claim of work performed by the agent.
