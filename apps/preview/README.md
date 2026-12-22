# Preview

Bounded, data-only previews for the P2 Preview app. The Explorer interaction, target named-pipe protocol, window behavior, parser licenses, and integration gates are specified in [docs/preview/DESIGN.md](../../docs/preview/DESIGN.md). The implemented versioned JSON request format is in [EXPLORER_IPC.md](../../docs/preview/EXPLORER_IPC.md), and PR #18 token provenance is in [UI_TOKENS.md](UI_TOKENS.md).

**Windows verification status: nothing ran on Windows for this change.** Linux tests and MSVC compile-checks do not prove window creation, app handoff, accessibility, DPI, or sandbox behavior. Follow [the owner test steps](../../docs/preview/OWNER-TEST.md) on a physical Windows 11 PC.

This increment provides format detection, a page-aware renderer trait, local parsers, isolated Linux and compile-checked Windows workers, PDF page rendering and text extraction, and a minimal optional egui window. The window uses `ProcessRenderer` only, with asynchronous cancellation and stale-generation checks. The Explorer hook and production named-pipe transport are **not** implemented; a bounded JSON-lines stdin/stdout adapter is provided for isolated testing. Windows sandbox and physical UI runtime verification are still required. No code or dependency is reused from `apps/archive`.

## Supported previews

| Input | Output | Safety behavior |
|---|---|---|
| Text and code | UTF-8 text plus shared syntax spans for known extensions | Controls except tab/CR/LF are replaced; output is truncated on character boundaries. Highlighting runs in the worker; code is never compiled or executed. |
| CSV | Plain-text rows | No formula evaluation or spreadsheet automation. |
| Markdown | Highlighted display text and shared syntax spans | Raw HTML and link/image targets are omitted; heading/fence markers remain inert text, list items get a bullet or number, and fenced code uses the shared highlighter. |
| JSON | Root kind and pretty text | Bounded input/output; recursion limit remains enabled. |
| PNG/JPEG/GIF/WebP | Dimensions and straight-alpha RGBA8 thumbnail | Dimension, pixel, and allocation caps; downscale only; GIF first frame. |
| SVG | Dimensions and straight-alpha RGBA8 thumbnail | DTD disabled, node/dimension caps, all image hrefs disabled, scripts ignored, trusted in-memory system fonts only. |
| DOCX | One document page with text/image blocks | Required OOXML parts only; paragraph text and supported embedded images. VBA and field instructions are ignored. |
| PPTX | Up to 100 slide pages in presentation order | Text and supported images per slide; notes, macros, and external content are ignored. |
| XLSX | Every sheet with text rows and drawing images, up to 100 | Shared/inline strings and cached values only; formulas are not evaluated; chart sheets are skipped. If a later sheet is over a limit, the sheets before it still show. |
| ZIP/TAR/TAR.GZ/7z | Bounded entry metadata list | No extraction; unsafe names are flagged and sanitized. |
| PDF | Zero-based page index, total pages, bounded RGBA thumbnail, and bounded UTF-8 text for every page | Hayro 0.10.0 renders only the requested page and extracts Unicode glyphs in a fresh worker; annotations, JavaScript, links, forms, and attachments are not executed or opened. Pages without extractable text are identified as possibly scanned. |
| Unknown types | `Unsupported` fallback | No automatic external open and no silent in-process fallback. |

Office output contains `DocumentPage` values with `DocumentBlock::Text` and `DocumentBlock::Image` values. Embedded media is decoded inside the worker; original Office media bytes are not returned. Unsupported or corrupt embedded images produce bounded warnings, while resource-limit and timeout failures fail closed. PDF output contains `PdfPreview`, with one UTF-8 string per page in `text` and a document-wide `text_truncated` flag; page navigation uses `render_page`/`preview_bytes_page` and worker protocol version 4.

## Detection and renderer API

- `PreviewKind::from_path` applies the extension allowlist.
- `detect_format(path, bytes)` adds fixed magic checks without decompressing or decoding content. ZIP-based Office kinds still require valid required parts in the worker.
- `Renderer` accepts a kind, bounded bytes, and `PreviewOptions` and returns a bounded `Preview`; `render_page` adds a zero-based page index.
- `LocalRenderer`, `preview_bytes`, `preview_reader`, and `preview_file` parse in process. They are for tests and explicitly trusted input, **not hostile files in the UI process**.
- `ProcessRenderer` sends a version 4 request to `preview-worker`, enforces a hard wall-clock kill/reap, supports explicit cancellation, and decodes only bounded responses. Path-based renders send only an optional shared `Language` enum, never the file path.
- `render_path` validates a regular file, applies the input cap, detects its kind, and calls the selected renderer; `render_path_page` adds page navigation, and `render_path_page_cancellable` is the UI's `ProcessRenderer`-only path.

```rust
let renderer = preview::ProcessRenderer::new("preview-worker");
let options = preview::PreviewOptions::default();
let preview = preview::render_path(&renderer, "document.docx", &options)?;
```

Unknown types return `Preview::Unsupported`. Malformed input, sandbox failure, crashes, and timeouts return errors for the UI's fallback view.

## Minimal egui window

Build the worker without GUI dependencies and the optional UI separately, then place both executables in the same directory:

```bash
cargo build --locked --bin preview-worker
cargo build --locked --features ui --bin preview
cargo run --locked --features ui --bin preview
```

The UI uses eframe/egui 0.35 with the Glow backend and AccessKit, not WGPU or a WebView. It starts at 960 × 720 logical pixels: one line at the top with the file's name, **Open in**, Find and a menu, and the file in the rest of the window. Pictures and PDF pages are rendered up to 2,048 pixels, pictures fit the window, page and zoom buttons float at the bottom, CSV and XLSX show as tables, Markdown headings are large, and code has line numbers. Windows' Segoe UI is read from the Fonts folder when it is there. Space emits an open request while idle and closes while active; Esc closes; Left/Up and Right/Down ask Explorer for adjacent files; PageUp/PageDown change PDF/document pages; `+`/`-` zoom images and PDF pages; `0` resets zoom. `Ctrl+F` finds text on every page or sheet, ignoring case: Enter goes to the next match, Shift+Enter to the previous one, Esc closes it. Select text and press `Ctrl+C` to copy it, or use **Copy all text** in the ••• menu for the page or sheet that is showing (cells are separated by tabs, so they paste into a spreadsheet as cells). PDF page text appears below the page image as selectable text, including accented characters; `Ctrl+F` highlights matches and next/previous navigation loads another page when needed. A PDF with no extractable text says plainly that it may be scanned. Give a file as an argument or drop one on the window to preview it without Explorer. Visible buttons provide the same open, file-navigation, page, and zoom actions; the theme is in the ••• menu and the title bar closes the window.

## Explicit Open in handoff

The **Open in** menu offers **Notepad**, **Media**, and **Sketch**. A click rechecks the file identity and directly starts the fixed per-user Setup launcher with the file as one argument:

- `%LOCALAPPDATA%\Programs\LyfeOS\notepad\launch.exe`
- `%LOCALAPPDATA%\Programs\LyfeOS\media\launch.exe`
- `%LOCALAPPDATA%\Programs\LyfeOS\sketch\launch.exe`

Preview uses no command shell, file-association lookup, elevation, or automatic open, and performs no registry or default-app writes. A missing launcher produces an error; Preview never falls back to the default app. The target app runs outside the worker sandbox and may edit the file, so use a disposable copy for owner testing. Sketch is not present on `vibe/main`; this change does not create it, and its action reports the missing per-user launcher until an owner-approved Sketch app accepting a file argument is installed under the `sketch` component ID.

The temporary adapter reads versioned Explorer envelopes from stdin JSON lines and writes Preview events to stdout JSON lines. It does not hook Explorer or enumerate directories. See [EXPLORER_IPC.md](../../docs/preview/EXPLORER_IPC.md) for exact messages and generation rules. The production named pipe and ACL remain integration work.

Every file and PDF page render runs on a background thread through `render_path_page_cancellable` and worker protocol version 4. `LocalRenderer` is never used by the window. Navigation and close signal cancellation, the parent kills/reaps the worker, and stale results are discarded. Worker-provided image dimensions, RGBA lengths, highlight spans, and PDF text page counts are checked again before UI allocation or drawing. Text, archive entries, errors, and file names remain selectable labels; content links are inert. External handoff occurs only through the explicit Open in menu.

Colors, spacing, radii, and type sizes use the reviewed PR #18 token snapshot documented in [UI_TOKENS.md](UI_TOKENS.md). Syntax colors come from the shared `design-tokens` crate. System/light/dark/high-contrast choices are available. Physical font fallback, screen-reader, DPI, 200% scaling, and performance validation remain owner gates.

## Worker isolation

On Linux each render starts a fresh `preview-worker` with no path, Explorer handle, or inherited user-file handle. The parent sends a small version 4 bincode header containing the kind, optional language enum, page, and options, followed by raw input bytes over stdin. It receives bounded output, including shared highlight spans for code and Markdown, over stdout.

The worker applies `RLIMIT_AS` and `RLIMIT_CPU` and installs a seccomp-BPF allowlist **before reading untrusted input**. SVG requests also load only trusted system-font directories into in-memory font sources before lockdown; other request kinds skip font initialization. File opening, filesystem mutation, sockets, process creation, and unrelated IPC syscalls are denied. User-writable font directories, fontconfig, and memory-mapped fonts are not used.

The parent writes and reads on scoped threads while polling the child. It kills and reaps on timeout or explicit UI cancellation, caps responses, rejects trailing or malformed data, and discards partial output. The `--self-test` diagnostic verifies the configured rlimits and proves that file reads, process creation, and socket creation fail after lockdown.

PDF uses hayro only after this lockdown. Page content alone is interpreted for both rasterization and Unicode glyph extraction; annotations are excluded and only embedded font/CMap resolvers are available. Extracted text across all pages shares the `max_text_bytes` budget and stops on UTF-8 boundaries. The cooperative deadline cannot interrupt hayro, so the external kill/reap and rlimits are mandatory. See [the PDF engine audit](../../docs/preview/PDF_ENGINE_AUDIT.md) for known upstream issues and containment tests.

On Windows the parent now uses a suspended restricted-token spawn, a kill-on-close Job Object with memory/CPU/one-process/UI limits, an explicit stdin/stdout/NUL handle list, and an AppContainer with no capabilities, which blocks the network and the owner's files without administrator rights. Parent and worker both verify the job before untrusted input. Each worker runs on its own desktop that is never shown. SVG workers load a bounded core set of trusted Windows fonts into memory in one pass; other kinds skip font initialization. Any failure fails closed. The AppContainer version is compile-checked only and has not run on Windows; follow [the Windows owner runbook](../../docs/preview/WINDOWS_SANDBOX.md), including `preview-worker.exe --parent-self-test` and the real Windows worker tests, before untrusted use on the owner's PC. The AppContainer can still read shared Windows and Program Files folders.

## Default budgets

| Option | Default |
|---|---:|
| `max_input_bytes` | 32 MiB |
| `max_text_bytes` | 1 MiB each text preview; 1 MiB total PDF text per response |
| `max_json_bytes` | 4 MiB |
| `max_image_dimension` | 16,384 per axis |
| `max_image_pixels` | 16,777,216 |
| `max_image_alloc_bytes` | 64 MiB |
| `max_thumbnail_dimension` | 256 per axis; the window asks for 2,048, or 640 inside Office files |
| `max_svg_nodes` | 100,000 |
| `max_archive_entries` | 10,000 |
| `max_archive_entry_name_bytes` | 4,096 |
| `max_archive_uncompressed_bytes` | 256 MiB for TAR.GZ |
| `max_office_uncompressed_bytes` | 64 MiB total extracted parts |
| `max_office_xml_bytes` | 4 MiB per XML/relationship part |
| `max_office_xml_depth` | 64 |
| `max_office_text_bytes` | 1 MiB total |
| `max_office_pages` | 100 |
| `max_office_images` | 16 |
| `max_office_image_bytes` | 8 MiB compressed bytes each |
| `max_pdf_pages` | 1,000 |
| `max_worker_memory_bytes` | 512 MiB (Linux address space; Windows job/process commit) |
| `worker_cpu_seconds` | 5 seconds (user-mode CPU for Windows job limits) |
| `worker_timeout` | 5 seconds wall clock |
| `max_worker_response_bytes` | 32 MiB |
| `timeout` | 2 seconds, cooperative parser deadline |

Office reads check declared sizes, actual streaming bytes, total extracted bytes, and a 1000:1 ratio for entries over 1 MiB. A raw central-directory pass rejects duplicate names, count/bounds mismatches, multi-disk archives, and ZIP64 Office files before `ZipArchive` can normalize them. Only required parts are decompressed.

## No-execution rules

- OOXML VBA, ActiveX, OLE objects, external relationships, embedded scripts, and field instructions are ignored. Relationships are normalized as package data and must remain inside the package.
- XLSX formulas and CSV formulas are never evaluated. Only cached values or plain text are shown.
- SVG scripts, `foreignObject`, file/HTTP/data/nested-SVG/SVGZ image references, and external fonts are not executed or fetched.
- Markdown is flattened to inert display text and highlighted in the worker; raw HTML and link/image targets are omitted. Code is highlighted, never compiled. Archive entries are never written to disk.
- PDF JavaScript, links, annotations, forms, attachments, embedded files, and external actions are never executed or opened; only page content is rasterized and read for Unicode text with embedded resolvers.
- Unsupported content is never automatically opened in another application. The explicit Open in menu is the only external handoff and never invokes a default-app lookup.

## Limitations

- Text, Markdown, JSON, CSV, and OOXML XML are UTF-8 only; legacy text encodings and UTF-16 XML are rejected.
- SVG embedded raster images and nested SVG images are disabled in this increment. Text depends on available trusted system fonts.
- Office rendering extracts text and supported images, not exact layout, styling, charts, SmartArt, or pagination. EMF/WMF and other unsupported embedded images are skipped with warnings.
- XLSX reads only the first worksheet. PPTX skips notes and non-slide content.
- PDF rendering is a bounded page thumbnail, not a full viewer: forms, annotations, links, attachments, and JavaScript remain unsupported. Unicode extraction is experimental and content-order based; selectable text appears below the image rather than over positioned glyphs, and all page text is extracted again on each page render up to the shared budget. Hayro has known robustness issues and a measured 5,962,760-byte Linux worker delta; see the engine audit before any release.
- The minimal egui window and JSON-lines request adapter are present, but the Explorer hook, production named-pipe ACL, physical keyboard/focus behavior, exact font fallback, screen readers, DPI, 200% scaling, and performance benchmarks remain integration milestones. Windows sandbox code must pass the owner runtime runbook before untrusted use; read access to shared program folders remains a documented limitation.
- Open in targets are ordinary per-user apps outside the worker sandbox. Spawn success does not prove that a window opened, and the file can change after Preview's identity check but before the target reads it. Sketch is unavailable until separately installed; no Sketch runtime behavior is claimed.

See [DEPENDENCIES.md](DEPENDENCIES.md) for exact versions, licenses, MPL obligations, and the security-audit status. `Cargo.lock` pins all versions and checksums.
