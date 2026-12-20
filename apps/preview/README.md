# Preview

Standalone Rust library for bounded, data-only file previews. It has no UI, shell integration, background service, Python runtime, or dependency on `apps/archive`. The implementation is clean-room; no archive extraction code is shared or reused.

## Supported previews

| Input | Output | Safety behavior |
|---|---|---|
| Text | UTF-8 `String` | UTF-8 only; optional BOM removed; control characters except tab, CR, and LF replaced with U+FFFD; output truncated on a character boundary and marked. |
| Markdown | Plain-text `String` | Raw HTML events omitted; link and image targets omitted; alt text and code retained only as text; no HTML rendering, network access, or code execution. |
| JSON | Root kind plus pretty-printed `String` | UTF-8 only; `serde_json` recursion limit remains enabled; malformed input rejected; output truncated and marked. Truncated JSON is display text, not valid JSON to reuse. |
| Images | Source format and dimensions plus RGBA8 thumbnail | PNG, JPEG, GIF, and WebP; dimension, pixel, and allocation budgets; thumbnails only downscale and never exceed the configured bounding box. GIF decodes the first frame only. |
| ZIP | Entry metadata list | Central-directory metadata only; entry contents are not decompressed or extracted. |
| TAR | Entry metadata list | Headers only; links are classified but never resolved or followed. |
| TAR.GZ | Entry metadata list | Gzip stream is read incrementally with separate compressed-input and uncompressed-stream caps; no entry is extracted. |
| 7z | Entry metadata list | Metadata only; file contents are not extracted. Encrypted headers and unsupported coders are rejected. |

Archive names are treated as untrusted display text, not paths. Absolute paths, drive/ADS colons, UNC prefixes, NULs, and `..` components across either slash direction set `unsafe_path`. Invalid UTF-8 is replaced lossily, controls are replaced with U+FFFD, and long names are truncated with `name_truncated` set. Links and special files are classified when the format exposes their type. `encrypted` is `Some(bool)` where known and `None` when the listing format does not establish it.

## Default budgets

| Option | Default |
|---|---:|
| `max_input_bytes` | 32 MiB |
| `max_text_bytes` | 1 MiB |
| `max_json_bytes` | 4 MiB |
| `max_image_dimension` | 16,384 per axis |
| `max_image_pixels` | 16,777,216 |
| `max_image_alloc_bytes` | 64 MiB |
| `max_thumbnail_dimension` | 256 per axis |
| `max_archive_entries` | 10,000 returned entries |
| `max_archive_entry_name_bytes` | 4,096 UTF-8 bytes |
| `max_archive_uncompressed_bytes` | 256 MiB for streamed TAR.GZ input |
| `timeout` | 2 seconds, cooperative |

Every returned text, JSON, Markdown, thumbnail, and archive list is bounded. `truncated` distinguishes a complete preview from a partial one. ZIP and 7z provide `total_entries` when their metadata declares it; streamed TAR and TAR.GZ return `None`.

## API

- `preview_file(path, options)` selects a kind from an allowlisted extension, rejects symlinks and non-regular files, enforces the metadata and streaming input caps, and parses the file.
- `preview_reader(kind, reader, options)` applies the same input cap and deadline to a caller-provided stream.
- `preview_bytes(kind, bytes, options)` parses an already bounded in-memory input.
- `PreviewOptions::validate()` rejects zero-sized budgets. A zero timeout is valid and expires immediately.

Binary formats are validated by their parsers rather than trusted from their extensions. Text-like formats use an extension allowlist; unknown executable and document formats are not opened implicitly.

## Required isolation for untrusted files

This crate is **not a sandbox**. It contains no `unsafe` code and never intentionally executes input, but third-party decoders run in the caller's process and may contain their own unsafe code or vulnerabilities.

The timeout is cooperative. It is checked during streaming reads and between parser operations; it cannot preempt a CPU-heavy image decode, a ZIP central-directory parse, or a 7z metadata parse. The crate does not spawn a thread that continues after a timeout. Image allocation limits are dependency-enforced and the image crate documents some limits as non-strict. ZIP and 7z can allocate parser-internal metadata before the returned-entry cap is applied, and 7z encoded headers can require metadata decompression. Source-byte caps therefore do not prove a hard bound on every parser-internal allocation.

For hostile or unknown files, call the crate only in a disposable worker process with:

- a non-elevated, least-privilege token and read-only access to the specific input;
- no network access, UI automation, shell execution, or access to unrelated user data;
- external memory/address-space and CPU limits appropriate to the host;
- an external wall-clock timer that terminates and recycles the worker on expiry;
- a bounded IPC response and plain-text/plain-RGBA rendering in the UI process;
- a fresh worker or reusable worker recycled after crashes, timeouts, and malformed input.

On Windows, use a restricted worker and an appropriate Job Object/external supervisor rather than relying on a virtual display. Kill the process for a hard timeout; do not attempt to terminate a Rust thread. Recycle after parser crashes. These process controls are integration requirements, not implemented by this library PR.

`preview_file` checks symlinks before opening, but path replacement races remain possible. A worker should open inputs in a directory it controls, avoid elevated privileges, and treat the file as untrusted even after validation.

## UI rules

Render text, Markdown, JSON, and archive names with a plain-text control, never an HTML view or a terminal that interprets escapes. Do not turn archive names into paths, open Markdown links, fetch images, or run code blocks. Render the returned RGBA buffer as image data. Keep the original file closed after the worker returns.

## Limitations

- UTF-16 and legacy encodings are not detected; invalid UTF-8 is rejected for text, Markdown, and JSON.
- Image EXIF orientation, ICC color management, animation, and formats beyond PNG/JPEG/GIF/WebP are not handled.
- Markdown formatting is intentionally flattened; omitted HTML is not an HTML sanitizer for reuse elsewhere.
- JSON duplicate-key semantics and number handling are `serde_json` defaults. Its fixed recursion limit is not configurable here.
- Archive listing does not verify content CRCs, hashes, authenticity, or declared sizes. It is not an extraction safety check.
- No Windows shell extension, UI, accessibility review, performance benchmark, or physical Windows 11 runtime validation is included yet.

## Verification

```bash
cargo test --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo fmt --check
```

See `DEPENDENCIES.md` for provenance and license notes and `Cargo.lock` for exact versions and checksums.
