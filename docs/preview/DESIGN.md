# Preview design

## Status and scope

Preview is a P2 standalone app that opens a quick, read-only view of the file selected in Explorer. This document is the interface and security contract for the app. The current implementation increment contains the design, format detection, renderer trait, local parser library, isolated worker core, page-aware PDF rendering, worker-side shared syntax highlighting for code and Markdown, a compile-checked Windows sandbox backend, and a minimal optional egui window with cancellation, a versioned JSON-lines Explorer adapter, and explicit per-user Open in handoffs. The Explorer hook, production named-pipe transport/ACL, and physical UI acceptance are later integration milestones. **Nothing in this change ran on Windows.** Windows sandbox, handoff, and UI runtime verification are still required and are not claimed from Linux tests or MSVC compile-checks.

Non-goals are editing, conversion, thumbnail caching on disk, content indexing, automatic file opening, macro or formula execution, script execution, network retrieval, and archive extraction.

## Explorer interaction and IPC

### Keyboard and selection

- Explorer owns the selection and receives Space while its file list has focus. Space sends an open request for the selected file; Space while Preview is open closes it.
- Preview is a separate, on-demand top-level window. It never installs a global hotkey, injects input, or changes Explorer's selection directly.
- Left/Up requests the previous selected sibling and Right/Down requests the next one. Explorer returns the adjacent file identity, or an empty response at either end. Preview shows the new file only after that response arrives.
- Esc closes Preview, cancels the active worker, and returns focus to the Explorer file list. Navigating also cancels the previous worker before starting another.
- A request contains a generation number and file identity (path, size, and modified timestamp). A stale response is discarded if the selection or file identity changes. Reopening the same path must not display bytes from an earlier generation.

The current window implements the Preview side of these rules: Space emits an open event while idle and closes while active, Esc closes, arrows emit previous/next events, and PageUp/PageDown navigate PDF/document pages. It does not install a global hotkey, enumerate siblings, inject Explorer input, or steal focus. The Explorer-side selection hook remains later. Exact implemented messages and defaults are in [EXPLORER_IPC.md](EXPLORER_IPC.md).

### Versioned IPC

The target production transport is a current-user-only Windows named pipe, `\\.\pipe\ExplorerPreview-<session>`, with message protocol `PREVIEW-IPC/1`. Its ACL must grant only the current user and the expected Explorer/Preview executables; workers must not inherit the pipe. **That named pipe and ACL are not implemented yet.** The current increment uses a temporary 64 KiB-capped JSON-lines stdin/stdout adapter with envelope version 1. Supported incoming requests are `open`, `navigate`, `empty`, `cancel`, `close`, and `error`; outgoing events are `open`, `navigate`, `cancel`, and `close`. Invalid versions, unknown fields, oversized messages, stale request IDs, and expired generations fail closed. See [EXPLORER_IPC.md](EXPLORER_IPC.md) for the exact schema.

The window is on demand and exits when closed; no persistent resident service is intentional. The UI process opens the file on a background thread, validates its identity and regular-file type, applies the input-size cap, detects the format, and sends bytes to a worker over the protocol-v3 stdin channel. Path-based renders select a shared `Language` from the extension and send only that enum, never the filesystem path. Workers receive no Explorer IPC handle. Navigation and close signal cancellation, and the parent kills/reaps the worker. The target 60-second idle-exit policy and production disconnect handling remain integration gates.

### Window behavior

The current UI is a minimal native eframe/egui 0.35 window with the Glow backend and AccessKit, not a WebView, Chromium host, or WGPU renderer. Final controls must still use the approved Shared UI stack. The initial window is 640 by 480 logical pixels with a 320 by 240 minimum; work-area and per-monitor DPI behavior require physical verification. Colors, spacing, radii, and type sizes use the reviewed PR #18 token snapshot recorded in `apps/preview/UI_TOKENS.md`. System/light/dark/high-contrast choices are available. There is no blur, glass, persistence, perpetual animation, or decorative startup delay.

The file name, format, loading state, truncation, and errors are plain selectable labels, and AccessKit is enabled. Esc, arrows, page controls, zoom controls, and Close have visible equivalents. Contrast token tests and headless keyboard/state tests pass, but actual screen-reader announcements, 200% text scaling, OS high contrast, reduced motion, keyboard focus, and keyboard-only operation remain acceptance tests. Eframe supplies link/clipboard integration, but content creates no hyperlink; URL-like text remains inert. External handoff occurs only after an explicit **Open in…** menu click and uses a fixed per-user Setup launcher, never a default-app lookup. Rendering is on demand and hidden-viewport input is ignored; physical hidden-window cost remains unmeasured.

Target budgets to measure on the supported Ryzen 5 9600X/RX 9060 XT/16 GB machine are 100 ms for small text, 500 ms for a bounded image, and 2 seconds for a bounded Office document, including worker startup. These are acceptance targets, not measured claims. No worker remains after close, and hidden windows consume no rendering thread.

### Explicit per-user handoff

**Open in… → Notepad / Media / Sketch** rechecks the current `FileIdentity`, then directly starts `%LOCALAPPDATA%\Programs\LyfeOS\<id>\launch.exe` with the file path as one argument. The IDs are `notepad`, `media`, and `sketch`. Preview uses no shell, elevation, file-association lookup, or automatic open, and performs no registry or default-app writes. Missing launchers fail visibly. Spawn success means only that the handoff started, not that a window opened.

Target apps run outside the worker sandbox and may modify the file. The identity check cannot prevent a later replacement before the target reads the path. Sketch is not implemented on `vibe/main`; Preview does not create or substitute another app for it.

## Format detection and renderer API

`apps/preview` exposes a `PreviewKind` detector and a `Renderer` trait. Detection uses a small extension allowlist plus fixed magic-byte checks; it does not decompress archives, parse XML, decode images, or evaluate content in Explorer. ZIP-based Office kinds come from the Office extension and are authenticated by required parts inside the worker. Unknown types and known types without a renderer produce an `Unsupported` preview rather than a parser call.

The trait accepts a kind, bounded bytes, and `PreviewOptions`, and returns a bounded `Preview`. `render_page` adds a zero-based page index; existing `render` callers request page zero. Path-based renders additionally select an optional shared `Language` without sending the path. `LocalRenderer` is for tests and explicitly trusted input. `ProcessRenderer` serializes worker protocol version 3, including the page index and optional language, to a disposable worker and enforces a hard external timeout and explicit cancellation. The UI uses only `render_path_page_cancellable` with `ProcessRenderer` for every untrusted file and PDF page; it never falls back to `LocalRenderer`.

Rendered output consists only of plain text, worker-produced shared syntax spans, structured lists, document pages/blocks, PDF page metadata, and straight-alpha RGBA thumbnails. Document pages represent a DOCX document, PPTX slides in presentation order, or the first XLSX sheet. Images embedded in Office files are decoded inside the worker; original Office media bytes are not returned to the UI. Each PDF navigation starts a fresh worker and renders only the requested page.

## Parser choices and licenses

All direct dependencies are exact-version crates with lockfile checksums; the crate MSRV is Rust 1.92 because of hayro and eframe. No GPL-, LGPL-, AGPL-, SSPL-, or commercial-only parser is permitted. The actual Linux and Windows normal trees contain no GPL-only package: `self_cell` is dual-licensed `Apache-2.0 OR GPL-2.0-only` and this project selects Apache-2.0. Target-specific UEFI `r-efi` is not in either current normal tree. MPL-2.0 is accepted only for the unmodified `resvg`/`usvg` crates; release packaging must include their notices, MPL text, corresponding-source offer, and unmodified source availability. MuPDF/AGPL is explicitly rejected. See `DEPENDENCIES.md` for the target-specific audit and new UI font notices.

| Capability | Choice | License and obligations |
|---|---|---|
| PNG/JPEG/GIF/WebP | `image` 0.25.6, limited features | MIT OR Apache-2.0; retain notices. GIF is first-frame only. Patch update required by eframe 0.35; hostile tests rerun. |
| SVG parse/raster | `resvg`/`usvg` 0.44.0, `roxmltree` 0.20, `fontdb` 0.22, `tiny-skia` 0.11 | resvg/usvg MPL-2.0; roxmltree MIT OR Apache-2.0; fontdb MIT; tiny-skia BSD-3-Clause. Preserve MPL source and notice obligations. |
| OOXML ZIP | `zip` 9.10 with deflate only, `flate2` 1.1.11 Rust backend | MIT; MIT OR Apache-2.0. No extraction to disk. |
| OOXML XML | `quick-xml` 0.41.0 streaming reader | MIT. DTDs and custom entity references are rejected; depth and part sizes are capped. |
| Markdown/JSON | `pulldown-cmark` 0.12.2, `serde_json` 1.0.157 | MIT; MIT OR Apache-2.0. Markdown becomes inert display text; JSON is bounded pretty text. |
| Code/Markdown highlighting | in-repo `syntax-highlight` 0.1.0 with optional `serde`; `design-tokens` 0.1.0 | MIT OR Apache-2.0. Linear shared lexers run in the worker; optional Serde derives only the existing language/span types; UI colors come from shared syntax tokens. |
| Archive lists | `tar` 0.4.47, `sevenz-rust2` 0.28.0, `zip` 9.10 | MIT OR Apache-2.0; Apache-2.0; MIT. Metadata only. |
| Worker IPC | `serde` 1.0, `bincode` 1.3.3 with response limits | MIT OR Apache-2.0; MIT. |
| Optional native UI | `eframe`/`egui` 0.35.0, Glow, AccessKit; no WGPU | MIT OR Apache-2.0; AccessKit Windows is MIT OR Apache-2.0 and AccessKit winit is Apache-2.0. Bundled fonts carry OFL-1.1 and Ubuntu-font-1.0 notices. UI feature only; worker builds omit it. |
| Linux sandbox | `seccompiler` 0.5, `rlimit` 0.10.2, `libc` 0.2 | Apache-2.0 OR BSD-3-Clause; MIT; MIT OR Apache-2.0. |
| Windows sandbox | `windows-sys` 0.52.0, Job Objects/restricted token/dynamic WFP | MIT OR Apache-2.0. Unsafe FFI is confined to `src/windows_sandbox/`; runtime verification is mandatory. |
| PDF | `hayro` 0.10.0, pure-Rust CPU rasterizer, embedded fonts/CMaps | Apache-2.0 OR MIT; retain applicable notices and upstream `NOTICE.md`. Requested pages only, annotations excluded, glyph caching disabled. See [PDF_ENGINE_AUDIT.md](PDF_ENGINE_AUDIT.md) for alternatives, exact measured size, and security limitations. |

SVG uses `roxmltree` directly with DTD disabled and a node cap before `usvg::Tree::from_xmltree`. Numeric root dimensions are capped before font work. All string/image href resolvers are disabled, including file, HTTP, data, nested SVG, and SVGZ references. Scripts and `foreignObject` are never executed. Only vector content and text using preloaded, trusted system fonts are rendered. Font files are converted to in-memory sources before Linux lockdown; Windows loads a bounded core set of Arial, Courier New, Segoe UI, and Times New Roman faces in one pass, and only SVG workers pay this initialization cost; other families use the available fallback faces. Fontconfig and memory-mapped font files are not used. Trusted one-time font initialization is outside the cooperative parser deadline but remains inside the external worker wall timeout.

PDF uses hayro only inside the disposable worker. The interpreter is configured with `RenderContent::PAGE`, so annotations and links are not rendered or opened. Only embedded font and CMap resolvers are enabled; there is no filesystem or network resolver. JavaScript, forms, attachments, embedded files, and external actions are never invoked. Invalid, encrypted, unsupported, or over-budget documents use the error/fallback view. Hayro has known robustness issues; the process boundary is mandatory and the audit records the exact regressions tested.

DOCX, PPTX, and XLSX are clean-room streaming OOXML readers, not Office automation. They read only required document, slide, sheet, relationship, shared-string, drawing, and media parts. Relationship targets must remain inside the package; external targets, macros, ActiveX, OLE objects, embedded scripts, and VBA projects are ignored. XLSX formulas are never evaluated; only cached cell values are displayed as text.

## Worker isolation and budgets

### Process boundary

Each navigation starts a fresh worker with stdin/stdout IPC, null stderr, a fixed protocol version, and no inherited Explorer handles. The parent caps request and response sizes, polls the child, kills it on wall-clock expiry or explicit UI cancellation, and reaps it. A malformed response, crash, timeout, cancellation, or cap violation fails closed and discards partial output. The UI also checks generation/file/page identity and validates worker image dimensions and RGBA lengths before texture allocation.

On Linux the worker applies `RLIMIT_AS` and `RLIMIT_CPU`, preloads trusted in-memory fonts for SVG requests, then installs a seccomp-BPF allowlist before reading untrusted input. The allowlist permits only the runtime, memory, stdin/stdout, and exit syscalls needed by the parsers; socket, open/openat/openat2, filesystem mutation, process creation, and IPC-creation syscalls are denied. A built-in diagnostic mode verifies that file reads and socket creation fail after lockdown.

On Windows the parent now starts each worker suspended with a restricted/LUA primary token, a kill-on-close Job Object, an explicit three-handle allowlist, and dynamic per-worker WFP block filters. Job limits cover memory, user-mode CPU, one active process, terminate-on-expiry, and UI restrictions; no breakaway is allowed. The parent verifies assignment and exact limits before resume, and the worker re-checks its job and non-elevated token before reading input. Any failure fails closed. The backend is compile-checked locally and exercised on `windows-latest` by the PR-local workflow; PR #23 records the observed results. CI does not replace the owner runbook in [WINDOWS_SANDBOX.md](WINDOWS_SANDBOX.md). The restricted token is not AppContainer or a complete filesystem sandbox. An empty `lpDesktop` selects a noninteractive window station/desktop instead of inheriting the parent's interactive desktop; it is not a dedicated per-worker desktop, and restricted-token file permissions remain explicit limitations.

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
| Text/code | UTF-8 text with controls sanitized and output truncated safely. Known code extensions return shared syntax spans produced in the worker; unknown languages stay plain. Code is never compiled or run. |
| Markdown | Shared-highlighted inert display text; raw HTML, link targets, and image targets omitted. Heading/fence markers remain text and fenced code is highlighted by language. |
| JSON | Bounded pretty-printed display text. |
| CSV | Plain-text rows; formulas are never evaluated and spreadsheet execution is not invoked. |
| ZIP/TAR/TAR.GZ/7z | Bounded entry-name list only; unsafe paths are flagged and nothing is extracted. |

For an unsupported type, missing renderer, malformed file, timeout, or sandbox failure, Preview shows the file name, type, size, a concise reason, and Close. **Open in…** always requires a new explicit click, rechecks file identity, and uses only the fixed per-user launchers documented above. There is no automatic shell open, default-app fallback, content execution, or silent fallback to an in-process parser.

## Hostile-file and integration tests

The core test suite includes valid round trips and hostile cases for malformed/truncated ZIPs, false relationship targets, traversal and external relationships, XML DTD/entities/depth, required-part decompression bombs, compression-ratio and actual-stream caps, huge raster dimensions, huge SVG dimensions/nodes, embedded SVG references, corrupt images, excess slides/images/text, and worker response corruption. PDF tests cover multipage navigation, active-content exclusion, malformed/truncated files, huge page boxes and aspect ratios, page/pixel caps, huge inline images, inline-image stack exhaustion, and the locked-Kurbo negative-dash regression. Tests must prove that macros, formulas, scripts, and archive entries are not executed or written.

The current Linux suite has 91 passing tests with the UI feature enabled and 73 without it. It runs the real worker and verifies hard timeout and explicit-cancellation kill/reaping, memory limits, response caps, denied file/socket/process syscalls, and worker-side code/Markdown highlight spans. Headless UI tests cover versioned messages, Space/Esc/arrows, stale generations, fallback state, token hash/contrast including every syntax scope, texture bounds/zoom, highlight-span validation, absence of link-opening output for URL-like text, and fake-only per-user handoffs with stale-identity rejection. The same parent-mode self-test and real-worker test targets compile for Windows and must also be executed by the owner using [WINDOWS_SANDBOX.md](WINDOWS_SANDBOX.md) and [OWNER-TEST.md](OWNER-TEST.md). `x86_64-pc-windows-msvc` compile-checks all library, worker, UI, and test targets; it is not a Windows runtime, sandbox, handoff, or accessibility validation. Before Explorer integration, Windows Job Object/WFP runtime tests, named-pipe ACL tests, physical keyboard/focus/screen-reader/DPI tests, navigation cancellation tests, external handoffs, and measured performance budgets are mandatory.

## Delivery milestones

1. **Current core/UI increment:** this design, detector/renderer API, bounded local parsers, Linux isolated worker, image/SVG/text/OOXML extractors, page-aware hayro PDF rendering, worker-side shared code/Markdown highlighting, compile-checked Windows restricted-token/Job Object/WFP backend with owner runbook, minimal egui window, explicit cancellation and per-user Open in handoffs, PR #18 token snapshot plus shared syntax colors, versioned JSON-lines Explorer adapter, and physical-PC acceptance steps.
2. **Windows runtime gate:** the owner executes the sandbox self-test, real-worker tests, manual resource checks, and physical UI/accessibility checks on her PC; failures remain fail-closed.
3. **Explorer production integration:** named-pipe ACL and length prefix, Explorer Space/selection hook, focus return, disconnect/idle behavior, final Shared UI controls, and performance measurements.
