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
- **ExplorerStorage:** `storage/src/explorer.rs` — writes snapshots consumed by the on-demand storage-feed tool.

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
`mtime` (unix seconds, `0` allowed), `path` (rest of line after the third tab;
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

## On-demand export

Run the following in PowerShell with an existing v3 snapshot and a private,
writable destination directory. The feed contains sensitive file names.

~~~powershell
$feed = Join-Path $env:LOCALAPPDATA 'storage-feed-v1.txt'
.\storage-feed.exe $snapshot $feed
"storage_feed=$feed"
~~~

Put the printed absolute line in Search configuration and restart Search.
Everything remains first, followed by the feed and bounded scan. Export again
after a successful snapshot refresh. No watcher or automatic invocation runs.

Version 3 has no generation field. Generation is the snapshot file's last-write
time from the same open handle, in Unix seconds. Copying with a changed timestamp
can affect freshness. Entry timestamps convert Windows FILETIME to Unix seconds.
Invalid components, inaccessible nodes and overlong records exclude their subtree.
Use only trusted local Explorer caches. Snapshot permissions govern export.
Individual live ACLs and existence are not rechecked. No rescan occurs.

Ctrl+C or Ctrl+Break requests cancellation in a console. Library callers pass
a cancellation callback to lyfe_storage::feed::export. Checks surround the
synchronous cache load, each record and publication. A failed refresh leaves
the previous feed available until stale. Remove the configuration line and
delete the feed to opt out.

## Headless verification

From repository root, build storage-cli and storage-feed from apps/storage
and lyfe-search from apps/search in release mode. Run PowerShell 7 with
apps/search/scripts/live-feed.ps1 -Package <release-directory> -StorageCli
<absolute-storage-cli.exe>. The script creates a real snapshot, verifies its
hash and generation, and checks the hidden Search process reports storage
and the expected title. It leaves the unique temporary fixture and diagnostic log.
