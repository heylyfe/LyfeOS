# Storage Feed Adapter

## Purpose

`storage_feed.rs` lets LyfeOS Search consume file/folder results from the
Explorer app's snapshot without linking the Explorer crate or building a
duplicate index. Search streams a versioned, read-only text feed on each
query and persists nothing.

## Explorer dependency (exact)

- **Repo:** `D:\LyfeOS\private\LyfeOS` (read-only research checkout)
- **Branch:** `feature/explorer-p0p1`
- **Crate:** `apps/storage`
- **Snapshot cache:** `storage/src/cache.rs` — magic `LFSNAP01`, version 3,
  CRC-checked, internal format. Not stable for external consumers.
- **ExplorerStorage:** `storage/src/explorer.rs` — has **no public, versioned,
  read-only export** as of this writing.

Because the cache format is internal and CRC-checked, Search must not parse
it directly. Instead, Explorer exports a simple text feed that Search reads.

## Feed contract (version 1)

UTF-8 text, one record per line. First line is mandatory.

```text
LYFE-STORAGE-FEED 1
generation 1766161234            # optional unix seconds; else file mtime is used
root C:\Users\me                 # optional, informational only
entry f\t1234\t1766160000\tC:\Users\me\Documents\report.pdf
entry d\t0\t1766160000\tC:\Users\me\Documents
```

| Line | Meaning |
|------|---------|
| `LYFE-STORAGE-FEED <n>` | Mandatory header. `n != 1` → `UnsupportedVersion(n)`. |
| `generation <unix_secs>` | Optional snapshot generation time. Used for staleness. |
| `root <path>` | Optional, informational. Ignored by Search. |
| `entry <kind>\t<size>\t<mtime>\t<path>` | One file (`f`) or directory (`d`). |
| `# ...` | Comment. Skipped. |
| anything else | Unknown metadata. Skipped. |

**Entry fields** are tab-separated: `kind` (`f` or `d`), `size` (u64),
`mtime` (unix seconds, `0` allowed), `path` (rest of line after the 4th tab;
may contain spaces). Malformed entries are skipped and counted in `skipped`.

**Line cap:** one line is capped at 64 KiB. Longer lines are skipped and
counted in `skipped`.

**Staleness:** `age = now - generation` (or file mtime when `generation` is
absent). If `max_age` is `Some` and `age > max_age`, `open()` returns
`Stale { age_secs }`.

**CRLF** line endings are accepted.

## Versioning policy

- Breaking changes to the feed format **bump `FEED_VERSION`**.
- Consumers **reject unknown versions** with `UnsupportedVersion(n)` — they
  never try to parse a format they do not recognize.
- Non-breaking additions (new optional metadata lines, comments) do not
  require a version bump; consumers skip unknown lines.

## Failure modes

| Failure | Error | Search behavior |
|---------|-------|-----------------|
| Feed file missing | `Io` | Fall back to bounded scan |
| Permission denied | `Io` | Fall back to bounded scan |
| Path is a directory | `Io` | Fall back to bounded scan |
| Stale (age > max_age) | `Stale { age_secs }` | Fall back to bounded scan |
| Unsupported version | `UnsupportedVersion(n)` | Fall back to bounded scan |
| Malformed header | `Malformed(...)` | Fall back to bounded scan |
| Query cancelled | `Cancelled` | Discard partial hits, return nothing |

In all failure cases Search falls back to its existing bounded, cancellable
directory scan. The feed is an optimization, never a requirement.

## No elevation, no duplicate index

- **No elevation.** The feed is a plain file read. No admin rights, no
  service, no registry or driver changes.
- **No duplicate index.** Search streams the feed on each query and persists
  nothing. The authoritative index remains Explorer's snapshot cache.

## How Explorer could export the feed

Without changing its active checkout, Explorer can add a new tool or
subcommand in its own worktree (on `feature/explorer-p0p1`) that:

1. Opens the snapshot cache read-only (`LFSNAP01` v3).
2. Verifies the CRC.
3. Writes the text feed atomically (temp file + rename) to a well-known path,
   e.g. `%LOCALAPPDATA%\LyfeOS\storage-feed-v1.txt`.
4. Includes a `generation <unix_secs>` line from the snapshot's own timestamp.

This keeps the binary cache format internal while giving Search a stable,
versioned contract.

## Test evidence

Run from `apps/search`:

```text
CARGO_TARGET_DIR='D:\LyfeOS\build\cargo-target-d' CARGO_INCREMENTAL='0' cargo test --lib
```

Result: **111 passed; 0 failed** (20 of those are `storage_feed::tests::*`).

Tests cover: valid feed returns matches with paths; wrong version rejected;
missing header rejected; generation-based staleness; stale check passes when
fresh; malformed entries skipped and counted; cancellation; limit cap; limit
clamped to >= 1; exact filename boost ranks first; folder entries have
`Source::Folder`; file subtitle contains size and parent; open on directory
returns `Io`; open on missing file returns `Io`; CRLF lines accepted; empty
query returns empty; duplicate paths deduped; no generation uses file mtime;
paths with spaces parsed correctly; hit ID uses lowercased path.
