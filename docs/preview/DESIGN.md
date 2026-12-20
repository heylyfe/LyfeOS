# Preview design

## Status and scope

Preview is a P2 standalone app that opens a quick, read-only view of the file selected in Explorer. This document is the interface and security contract for the app. The current implementation increment contains the design, format detection, renderer trait, local parser library, isolated worker core, page-aware PDF rendering, and a compile-checked Windows sandbox backend. The Explorer hook and Preview window are later integration milestones. Windows runtime verification is still required and is not claimed from the MSVC compile-check.

Non-goals are editing, conversion, thumbnail caching on disk, content indexing, automatic file opening, macro or formula execution, script execution, network retrieval, and archive extraction.

## Explorer interaction and IPC

### Keyboard and selection

- Explorer owns the selection and receives Space while its file list has focus. Space sends an open request for the selected file; Space while Preview is open closes it.
- Preview is a separate, on-demand top-level window. It never installs a global hotkey, injects input, or changes Explorer's selection directly.
- Left/Up requests the previous selected sibling and Right/Down requests the next one. Explorer returns the adjacent file identity, or an empty response at either end. Preview shows the new file only after that response arrives.
- Esc closes Preview, cancels the active worker, and returns focus to the Explorer file list. Navigating also cancels the previous worker before starting another.
- A request contains a generation number and file identity (path, size, and modified timestamp). A stale response is discarded if the selection or file identity changes. Reopening the same path must not display bytes from an earlier generation.

### Versioned IPC

Explorer and Preview use a current-user-only Windows named pipe, `\\.\pipe\ExplorerPreview-<session>`, with message protocol `PREVIEW-IPC/1`. The pipe ACL grants only the current user and the expected Explorer/Preview executables; workers do not inherit the pipe.

Messages are length-prefixed, limited to 64 KiB, and have request IDs, cancellation, and deadline fields. Supported requests are `Open`, `NavigatePrevious`, `NavigateNext`, `Cancel`, and `Close`; responses are `Accepted`, `FileIdentity`, `Empty`, `Cancelled`, and `Error`. Invalid versions, oversized messages, unknown request IDs, and expired generations fail closed.

Preview exits after 60 seconds without an open window or active request. There is no persistent resident service. The UI process opens the file, validates that it is a regular file, applies the input-size cap, detects the format, and sends bytes to a worker over stdin. Workers receive no filesystem path and no Explorer IPC handle.

### Window behavior

The reference UI is a native, solid-surface window rather than a WebView or Chromium host; final controls must use the approved Shared UI stack. The initial window is 640 by 480 logical pixels, constrained to the current work area and per-monitor DPI. Paper and Ink carry the content, Cobalt indicates keyboard focus, and Sky marks separators. There is no blur, glass, perpetual animation, or decorative startup delay.

The file name, format, loading state, truncation, and errors are exposed to screen readers. Esc and arrow keys have visible focus equivalents. Contrast, 200% text scaling, high contrast, reduced motion, and keyboard-only operation are acceptance tests. Rendering stops while the window is hidden.

Target budgets to measure on the supported Ryzen 5 9600X/RX 9060 XT/16 GB machine are 100 ms for small text, 500 ms for a bounded image, and 2 seconds for a bounded Office document, including worker startup. These are acceptance targets, not measured claims. No worker remains after close, and hidden windows consume no rendering thread.

## Format detection and renderer API

`apps/preview` exposes a `PreviewKind` detector and a `Renderer` trait. Detection uses a small extension allowlist plus fixed magic-byte checks; it does not decompress archives, parse XML, decode images, or evaluate content in Explorer. ZIP-based Office kinds come from the Office extension and are authenticated by required parts inside the worker. Unknown types and known types without a renderer produce an `Unsupported` preview rather than a parser call.

The trait accepts a kind, bounded bytes, and `PreviewOptions`, and returns a bounded `Preview`. `render_page` adds a zero-based page index; existing `render` callers request page zero. `LocalRenderer` is for tests and explicitly trusted input. `ProcessRenderer` serializes worker protocol version 2, including the page index, to a disposable worker and enforces a hard external timeout. UI code must use `ProcessRenderer` for every untrusted file.

Rendered output consists only of plain text, structured lists, document pages/blocks, PDF page metadata, and straight-alpha RGBA thumbnails. Document pages represent a DOCX document, PPTX slides in presentation order, or the first XLSX sheet. Images embedded in Office files are decoded inside the worker; original Office media bytes are not returned to the UI. Each PDF navigation starts a fresh worker and renders only the requested page.

## Parser choices and licenses

All direct dependencies are exact-version crates with lockfile checksums; the crate MSRV is now Rust 1.92 because of hayro. No GPL, LGPL, AGPL, SSPL, or commercial-only parser is permitted in the Preview binary. MPL-2.0 is accepted only for the unmodified `resvg`/`usvg` crates; release packaging must include their notices, MPL text, corresponding-source offer, and unmodified source availability. MuPDF/AGPL is explicitly rejected.

| Capability | Choice | License and obligations |
|---|---|---|
| PNG/JPEG/GIF/WebP | `image` 0.25.5, limited features | MIT OR Apache-2.0; retain notices. GIF is first-frame only. |
| SVG parse/raster | `resvg`/`usvg` 0.44.0, `roxmltree` 0.20, `fontdb` 0.22, `tiny-skia` 0.11 | resvg/usvg MPL-2.0; roxmltree MIT OR Apache-2.0; fontdb MIT; tiny-skia BSD-3-Clause. Preserve MPL source and notice obligations. |
| OOXML ZIP | `zip` 2.2 with deflate only, `flate2` 1.0.35 Rust backend | MIT; MIT OR Apache-2.0. No extraction to disk. |
| OOXML XML | `quick-xml` 0.37.5 streaming reader | MIT. DTDs and custom entity references are rejected; depth and part sizes are capped. |
| Markdown/JSON | `pulldown-cmark` 0.12.2, `serde_json` 1.0.132 | MIT; MIT OR Apache-2.0. Output is plain display text. |
| Archive lists | `tar` 0.4.43, `sevenz-rust` 0.6.1, `zip` 2.2 | MIT OR Apache-2.0; Apache-2.0; MIT. Metadata only. |
| Worker IPC | `serde` 1.0, `bincode` 1.3.3 with response limits | MIT OR Apache-2.0; MIT. |
| Linux sandbox | `seccompiler` 0.5, `rlimit` 0.10.2, `libc` 0.2 | Apache-2.0 OR BSD-3-Clause; MIT; MIT OR Apache-2.0. |
| Windows sandbox | `windows-sys` 0.52.0, Job Objects/restricted token/dynamic WFP | MIT OR Apache-2.0. Unsafe FFI is confined to `src/windows_sandbox/`; runtime verification is mandatory. |
| PDF | `hayro` 0.10.0, pure-Rust CPU rasterizer, embedded fonts/CMaps | Apache-2.0 OR MIT; retain applicable notices and upstream `NOTICE.md`. Requested pages only, annotations excluded, glyph caching disabled. See [PDF_ENGINE_AUDIT.md](PDF_ENGINE_AUDIT.md) for alternatives, exact measured size, and security limitations. |

SVG uses `roxmltree` directly with DTD disabled and a node cap before `usvg::Tree::from_xmltree`. All string/image href resolvers are disabled, including file, HTTP, data, nested SVG, and SVGZ references. Scripts and `foreignObject` are never executed. Only vector content and text using preloaded, trusted system fonts are rendered. Font files are converted to in-memory sources before Linux lockdown; fontconfig and memory-mapped font files are not used.

PDF uses hayro only inside the disposable worker. The interpreter is configured with `RenderContent::PAGE`, so annotations and links are not rendered or opened. Only embedded font and CMap resolvers are enabled; there is no filesystem or network resolver. JavaScript, forms, attachments, embedded files, and external actions are never invoked. Invalid, encrypted, unsupported, or over-budget documents use the error/fallback view. Hayro has known robustness issues; the process boundary is mandatory and the audit records the exact regressions tested.

DOCX, PPTX, and XLSX are clean-room streaming OOXML readers, not Office automation. They read only required document, slide, sheet, relationship, shared-string, drawing, and media parts. Relationship targets must remain inside the package; external targets, macros, ActiveX, OLE objects, embedded scripts, and VBA projects are ignored. XLSX formulas are never evaluated; only cached cell values are displayed as text.

## Worker isolation and budgets

### Process boundary

Each navigation starts a fresh worker with stdin/stdout IPC, null stderr, a fixed protocol version, and no inherited Explorer handles. The parent caps request and response sizes, polls the child, kills it on wall-clock expiry, and reaps it. A malformed response, crash, timeout, or cap violation fails closed and discards partial output.

On Linux the worker applies `RLIMIT_AS` and `RLIMIT_CPU`, preloads trusted in-memory fonts, then installs a seccomp-BPF allowlist before reading untrusted input. The allowlist permits only the runtime, memory, stdin/stdout, and exit syscalls needed by the parsers; socket, open/openat/openat2, filesystem mutation, process creation, and IPC-creation syscalls are denied. A built-in diagnostic mode verifies that file reads and socket creation fail after lockdown.

On Windows the parent now starts each worker suspended with a restricted/LUA primary token, a kill-on-close Job Object, an explicit three-handle allowlist, and dynamic per-worker WFP block filters. Job limits cover memory, user-mode CPU, one active process, terminate-on-expiry, and UI restrictions; no breakaway is allowed. The parent verifies assignment and exact limits before resume, and the worker re-checks its job and non-elevated token before reading input. Any failure fails closed. The backend is compile-checked but **not runtime-verified**; the owner must complete [WINDOWS_SANDBOX.md](WINDOWS_SANDBOX.md). The restricted token is not AppContainer or a complete filesystem sandbox, and the default desktop is inherited; those limitations are explicit rather than hidden.

### Default limits

| Resource | Default |
|---|---:|
| Compressed/input file | 32 MiB |
| Text, Markdown, JSON, CSV, or code output | 1 MiB each preview |
| JSON parser input | 4 MiB |
| Raster image axis / pixels / decoder allocation | 16,384 / 16,777,216 / 64 MiB |
| SVG XML nodes | 100,000 |
| Thumbnail | 256 by 256, RGBA8, downscale only |
| Archive entries returned | 10,000 |
| TAR.GZ uncompressed stream | 256 MiB |
| Office central-directory entries | 10,000 |
| Office total extracted part bytes | 64 MiB |
| Any one Office XML part | 4 MiB |
| XML nesting depth | 64 |
| Office extracted text | 1 MiB total |
| Office pages/slides | 100 |
| Office images | 16 total, 8 MiB compressed bytes each |
| PDF pages / source page axis | 1,000 / 16,384 (conservative image-dimension cap) |
| PDF output | Requested page only, existing thumbnail/pixel/allocation caps |
| Worker memory | 512 MiB (Linux address space; Windows job/process commit) |
| Worker CPU / parent wall clock | 5 seconds user-mode CPU on Windows / 5 seconds |
| Worker response IPC | 32 MiB |

Every compressed read has both declared-size and actual-streaming checks. A high compression ratio, truncated stream, CRC failure, excess entries, excess XML nodes/depth, or output cap fails closed or returns an explicitly truncated preview. Irrelevant Office parts are not decompressed. Caps are defense in depth, not a substitute for process isolation.

## Format behavior and fallback

| Format | Preview behavior |
|---|---|
| PNG, JPEG, GIF, WebP | Bounded RGBA thumbnail and dimensions. |
| SVG | Bounded vector/text rasterization; DTD, scripts, external references, and embedded image hrefs disabled. |
| PDF | Zero-based requested page, total page count, and bounded straight-alpha RGBA thumbnail; previous/next page uses a fresh worker. JavaScript, links, annotations, forms, and attachments are not executed or opened. |
| DOCX | Paragraph text and supported embedded images in document order. |
| PPTX | Up to 100 slides in presentation order, with text and supported images. |
| XLSX | First sheet only, cached cell values as plain-text rows and supported drawing images; formulas are not evaluated. |
| Text/code | UTF-8 plain text with controls sanitized and output truncated safely. Code is never compiled or run. |
| Markdown | Plain text; raw HTML, link targets, and image targets omitted. |
| JSON | Bounded pretty-printed display text. |
| CSV | Plain-text rows; formulas are never evaluated and spreadsheet execution is not invoked. |
| ZIP/TAR/TAR.GZ/7z | Bounded entry-name list only; unsafe paths are flagged and nothing is extracted. |

For an unsupported type, missing renderer, malformed file, timeout, or sandbox failure, Preview shows the file name, type, size, a concise reason, and Close. An optional **Open externally** button requires a new explicit click and is disabled by policy for active content. There is no automatic shell open, content execution, or silent fallback to an in-process parser.

## Hostile-file and integration tests

The core test suite includes valid round trips and hostile cases for malformed/truncated ZIPs, false relationship targets, traversal and external relationships, XML DTD/entities/depth, required-part decompression bombs, compression-ratio and actual-stream caps, huge raster dimensions, huge SVG dimensions/nodes, embedded SVG references, corrupt images, excess slides/images/text, and worker response corruption. PDF tests cover multipage navigation, active-content exclusion, malformed/truncated files, huge page boxes and aspect ratios, page/pixel caps, huge inline images, inline-image stack exhaustion, and the locked-Kurbo negative-dash regression. Tests must prove that macros, formulas, scripts, and archive entries are not executed or written.

Linux tests run the real worker and verify hard timeout/reaping, memory limits, response caps, and denied file/socket/process syscalls. The same parent-mode self-test and real-worker test targets compile for Windows and must be executed by the owner using [WINDOWS_SANDBOX.md](WINDOWS_SANDBOX.md). `x86_64-pc-windows-msvc` compile-checks all library, worker, and test targets; it is not a Windows runtime or sandbox validation. Before Explorer integration, Windows Job Object/WFP runtime tests, named-pipe ACL tests, keyboard/focus/screen-reader/DPI tests, navigation cancellation tests, and measured performance budgets are mandatory.

## Delivery milestones

1. **Current core increment:** this design, detector/renderer API, bounded local parsers, Linux isolated worker, image/SVG/text/OOXML extractors, page-aware hayro PDF rendering, hostile tests, dependency audit, exact size measurement, and the compile-checked Windows restricted-token/Job Object/WFP backend with owner runbook.
2. **Windows runtime gate:** the owner executes the self-test, real-worker tests, and manual resource checks on her PC; failures remain fail-closed.
3. **Explorer/UI integration:** named-pipe ACL and versioning, Space/Esc/arrows, cancellation, accessible native window, fallback UI, and performance measurements.
