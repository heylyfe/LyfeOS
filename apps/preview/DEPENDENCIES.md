# Dependency and upstream audit

## Scope and provenance

- Clean-room Rust implementation under `apps/preview`; no source was copied from QuickLook, `apps/archive`, or another preview application. The UI uses the upstream eframe/egui framework as a crate dependency. Syntax highlighting reuses the first-party `crates/syntax-highlight` and `crates/design-tokens` path crates; `syntax-highlight`'s optional Serde feature is enabled only for Preview's worker span model. **Nothing in this change ran on Windows.**
- No Git dependencies, third-party vendored source, binaries, install scripts, network services, or runtime downloads are used. The first-party PR #18 token JSON snapshot and its exact source/hash are documented in `UI_TOKENS.md`.
- Registry crate versions are pinned with `=` in `Cargo.toml`; first-party path crates are pinned by this checkout. All direct and transitive versions and registry checksums are pinned in `Cargo.lock`.
- License and repository evidence comes from `cargo metadata --locked` and target-specific `cargo tree --edges normal`. The all-target lock graph contains **473 packages**; the actual normal trees contain **327 unique Linux packages** and **250 unique Windows packages**, including build/proc-macro dependencies. WGPU, Naga, and UEFI-only `r-efi` are not in either current normal tree.
- No GPL-only, LGPL-only, AGPL, SSPL, or proprietary license was declared in those normal trees. `self_cell` 1.3.0 is **`Apache-2.0 OR GPL-2.0-only`**, and this project explicitly selects **Apache-2.0**. The only MPL-2.0 packages are `resvg` and `usvg`. This is a provenance record, not a substitute for legal or vulnerability review.

## Dependency security update (2026-12-21)

zip 2.2 → 9.10, tar 0.4.43 → 0.4.47, serde_json 1.0.132 → 1.0.157, quick-xml 0.37.5 → 0.41.0, flate2 1.0.35 → 1.1.11 (needed by zip 9) and sevenz-rust 0.6.1 → sevenz-rust2 0.28.0 clear the 15 RustSec vulnerabilities `cargo audit` reported. The package counts in the scope section above are historical and predate both this update and the new first-party path dependencies; reproduce `cargo metadata` for current totals rather than treating them as current. The remaining `cargo audit` warnings are unmaintained notices with no fix (bincode, rustybuzz, ttf-parser and the zbus/zvariant crates in the Linux UI stack).

## Direct dependencies

| Crate | Version | Declared license | Upstream | Use and feature decision |
|---|---:|---|---|---|
| `bincode` | 1.3.3 | MIT | https://github.com/servo/bincode | Versioned worker IPC with fixed-width encoding, trailing-byte rejection, and response limits. |
| `design-tokens` | 0.1.0 (in-repo) | MIT OR Apache-2.0 (repo) | `crates/design-tokens` | Shared syntax-scope colors for light, dark, and high-contrast UI themes. |
| `syntax-highlight` | 0.1.0 (in-repo) | MIT OR Apache-2.0 (repo) | `crates/syntax-highlight` | Shared linear lexers and span types inside the worker; Preview enables its optional `serde` feature for protocol v4. Default features remain unchanged for other consumers. |
| `flate2` | 1.1.11 | MIT OR Apache-2.0 | https://github.com/rust-lang/flate2-rs | TAR.GZ and OOXML deflate streaming; pure-Rust backend. |
| `fontdb` | 0.22.0 | MIT | https://github.com/RazrFalcon/fontdb | Trusted system-font loading; `fs`/`std` only, no fontconfig or memmap. Files are converted to in-memory sources before lockdown. |
| `hayro` | 0.10.0 | Apache-2.0 OR MIT | https://github.com/LaurenzV/hayro | Pure-Rust CPU PDF page rasterizer and Unicode glyph extraction through the existing `hayro-interpret` `Device` API; embedded fonts/CMaps, requested page rasterized, all page text bounded, annotations excluded. Rust 1.92 MSRV. See the PDF audit below. |
| `image` | 0.25.6 | MIT OR Apache-2.0 | https://github.com/image-rs/image | PNG/JPEG/GIF/WebP decode and thumbnails; only those formats enabled. Patch update from 0.25.5 is required by eframe 0.35 and is covered by the full hostile suite. |
| `pulldown-cmark` | 0.12.2 | MIT | https://github.com/raphlinus/pulldown-cmark | Markdown event stream flattened to inert display text while omitting raw HTML and link/image targets; shared highlighting follows in the worker. |
| `quick-xml` | 0.41.0 | MIT | https://github.com/tafia/quick-xml | Streaming OOXML parser; DTDs rejected and depth/part sizes capped. Since 0.38 entity references arrive as separate events; Preview resolves only character references and the five predefined XML entities. |
| `resvg` | 0.44.0 | **MPL-2.0** | https://github.com/RazrFalcon/resvg | SVG rasterization; default features off except `text`. No memmap, fontconfig, or raster-image href feature. |
| `roxmltree` | 0.20.0 | MIT OR Apache-2.0 | https://github.com/RazrFalcon/roxmltree | SVG XML parse with DTD disabled and a node limit. |
| `serde` | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde | Worker model serialization. |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | https://github.com/serde-rs/json | Bounded JSON parse and display formatting. |
| `sevenz-rust2` | 0.28.0 | Apache-2.0 | https://github.com/hasenbanck/sevenz-rust2 | 7z metadata reader (maintained fork of `sevenz-rust`, which is unmaintained and has RUSTSEC-2026-0245); library default features off. |
| `tar` | 0.4.47 | MIT OR Apache-2.0 | https://github.com/alexcrichton/tar-rs | Streaming TAR metadata reader. |
| `zip` | 9.10.0 | MIT | https://github.com/zip-rs/zip2.git | Archive metadata and OOXML deflate parts (`deflate-flate2` only); no encryption features. |
| `eframe` | 0.35.0 | MIT OR Apache-2.0 | https://github.com/emilk/egui/tree/main/crates/eframe | Optional `ui` feature only; egui 0.35, Glow 0.17, winit 0.30.13, AccessKit, default fonts, and X11 on Linux. Default features/WGPU/WebView/persistence are off. Worker builds omit this dependency. |
| `sha2` | 0.10.9 | MIT OR Apache-2.0 | https://github.com/RustCrypto/hashes | Optional UI-only integrity test for the reviewed PR #18 token snapshot. |
| `libc` | 0.2.192 | MIT OR Apache-2.0 | https://github.com/rust-lang/libc | Linux syscall constants only; Linux target dependency. |
| `rlimit` | 0.10.2 | MIT | https://github.com/Nugine/rlimit/ | Linux address-space and CPU limits; Linux target dependency. |
| `seccompiler` | 0.5.0 | Apache-2.0 OR BSD-3-Clause | https://github.com/rust-vmm/seccompiler | Linux seccomp-BPF allowlist; Linux target dependency. |
| `windows-sys` | 0.52.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs | Windows Job Object, restricted token, explicit handle list, process mitigations, and AppContainer; Windows target dependency. |

Important transitive parser crates include `usvg` 0.44.0 (**MPL-2.0**), `tiny-skia` 0.11.4 (BSD-3-Clause), `rustybuzz` 0.18.0 (MIT), `svgtypes` 0.15.3 (Apache-2.0 OR MIT), `kurbo` 0.11.3 (Apache-2.0 OR MIT), `simplecss` 0.2.2 (Apache-2.0 OR MIT), and `zopfli` 0.8.4 (Apache-2.0). PDF adds hayro sub-crates (Apache-2.0 OR MIT), `vello_cpu`/`vello_common` 0.4.0 (Apache-2.0 OR MIT), `kurbo` 0.13.2 (Apache-2.0 OR MIT), `pic-scale` 0.7.17 (BSD-3-Clause OR Apache-2.0), and `fearless_simd` 1.3.0 (Apache-2.0 OR MIT), all locked with checksums.

UI transitives include `egui`/`egui-winit`/`egui_glow` 0.35.0 (MIT OR Apache-2.0), `glow` 0.17.0 (MIT OR Apache-2.0 OR Zlib), `glutin` 0.32.3 (Apache-2.0), `glutin-winit` 0.5.0 (MIT), `winit` 0.30.13 (Apache-2.0), `accesskit` 0.24.1 and `accesskit_windows` 0.32.1 (MIT OR Apache-2.0), `accesskit_winit` 0.32.2 (Apache-2.0), `arboard` 3.7.0 and `webbrowser` 1.2.8 (MIT OR Apache-2.0). Eframe forces clipboard/link integration in `egui-winit`; Preview creates no content hyperlink, and a headless test rejects URL-like text producing output commands. External handoff is a separate explicit Open in action using direct process creation, not an eframe link command. Linux AccessKit also brings Wayland/zbus packages; those are not in the Windows normal tree.

`epaint_default_fonts` 0.35.0 declares **`(MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0`**. Binary redistribution must retain the applicable egui, OFL, and Ubuntu font copyright/license notices and font license texts. No new font files are downloaded separately; the crate's locked default-font package supplies them.

`sevenz-rust2` enables `compress` (with default features off, so no bzip2) only as a dev-dependency for fixture generation. Test builds unify that encoder; normal library builds do not enable it.

## MPL and redistribution obligations

`resvg` and `usvg` are used as unmodified crates under MPL-2.0. This is file-level copyleft, not GPL, but it still requires compliance. Before any binary release:

- include the MPL-2.0 text and all upstream copyright/license notices;
- provide the corresponding unmodified `resvg`/`usvg` source and a valid source-availability mechanism;
- preserve any required source-offer and executable-notice obligations;
- re-audit if either crate is modified, replaced, or linked into a larger distributed work.

Other notable license choices in the lockfile include BSD-3-Clause (`tiny-skia`, `seccompiler` option), 0BSD (`adler2` option), Zlib (`bytemuck`/`miniz_oxide` options), Unlicense (several options), BSL-1.0 (`ryu` option), LLVM-exception (`linux-raw-sys`/`rustix` options), and Unicode-3.0 (`unicode-ident`). Choose and retain the applicable notices for each selected branch.

No third-party source or binary is vendored in this PR. Exact packages, sources, and checksums are in `Cargo.lock`; reproduce the audit with:

```bash
cargo metadata --format-version 1 --locked --features ui
cargo tree --locked --features ui --target x86_64-pc-windows-msvc --edges normal --prefix none --format '{p}|{l}|{r}'
cargo tree --locked --features ui --target x86_64-unknown-linux-gnu --edges normal --prefix none --format '{p}|{l}|{r}'
```

Use the target-specific normal trees for binary license decisions; unfiltered metadata also records inactive target/optional packages and is not evidence that they are linked.

## PDF decision

`hayro` 0.10.0 is adopted under **Apache-2.0 OR MIT**, with embedded fonts/CMaps and no external PDFium runtime. PDF find/copy adds **no new dependency**: it uses the Unicode `Device` API in the already locked `hayro-interpret` 0.10.0 from https://github.com/LaurenzV/hayro under **Apache-2.0 OR MIT**. Extraction is experimental and content-order based, and remains inside the same disposable worker. At the PDF increment `f654a96`, the exact optimized Linux worker measurement was **9,588,608 bytes**, up from **3,625,848 bytes** at baseline `0866cb8`: a **5,962,760-byte (5.687 MiB) delta**. These are historical `x86_64-unknown-linux-gnu` measurements with rustc 1.100.1 and the recorded size-optimized flags, not a final Windows size. The later UI increment updates `image` to 0.25.6. Its frozen final worker is **9,725,208 bytes** (SHA-256 `59de1d2652dbbf7ce93feface0c923ff1d37099dbc6d349f91b7cc87d37b57ab`), **136,600 bytes** above the PDF increment, and the separate optional UI executable is **13,833,888 bytes** (SHA-256 `67d769c0858e154a7c74b36727d7620f1f546747db823ae6aa40b0a6076d43c6`). Both use the same Linux size-optimized flags; the UI-minus-worker difference of 4,108,680 bytes is not a pure GUI-cost claim because feature unification and code layout differ. The optimized worker parent self-test passed and `ldd` showed no X11/Wayland/OpenGL linkage. Windows executable sizes remain unmeasured.

PDFium/BSD-3-Clause and `pdfium-render`/MIT OR Apache-2.0 were reviewed but not adopted: they require an external native C++ runtime and third-party DLL provenance. No PDFium binary was downloaded or sized. The pure-Rust `pdf` 0.10.0 crate is a parser, not a complete rasterizer. MuPDF/AGPL is rejected.

Hayro has no SECURITY.md or published GitHub advisories at review time, and its README explicitly says timeouts/OOM remain possible. Public issues document prior hangs, stack exhaustion, and overflows. The lockfile's kurbo 0.13.2 passes the negative-dash regression; the post-0.10.0 inline-image issue still crashes the disposable worker in the containment test. No RustSec-clean or vulnerability-free claim is made; `cargo audit` was not installed or run.

Full sources, issue links, exact hashes/flags, NOTICE obligations, alternatives, and test evidence are in [docs/preview/PDF_ENGINE_AUDIT.md](../../docs/preview/PDF_ENGINE_AUDIT.md). Release packaging must retain the selected license branches and hayro `NOTICE.md` attributions.

## Security and maintenance review

- Own crate: `#![deny(unsafe_code)]`, with a targeted allowance only in `src/windows_sandbox/` for Win32 FFI. Worker process creation is confined to `ProcessRenderer`, the platform backend, and the worker binary. Explicit Open in handoff uses `std::process::Command` only in the UI's `open.rs`, with fixed per-user executables and one file argument; parsers have no shell, dynamic-loading, network, extraction, or evaluation API.
- Linux workers add rlimits and seccomp before reading input. Windows workers use a restricted/LUA token, job limits, an explicit handle list, and an AppContainer without capabilities. Third-party parsers still require those process boundaries and can contain unsafe code. Hayro is never approved for untrusted input in `LocalRenderer` or the UI process.
- The Windows backend is compile-checked locally and exercised by PR CI; PR #23 records the observed results. It fails closed on API/self-test errors and must pass [the owner runbook](../../docs/preview/WINDOWS_SANDBOX.md) before untrusted use on the owner's PC. The AppContainer replaced firewall filters on 2026-12-22 and has not run on Windows. It can still read shared program folders.
- The optional UI receives only bounded worker output, never invokes `LocalRenderer`, and revalidates image dimensions/RGBA lengths and highlight-span coverage/UTF-8 boundaries before allocation or drawing. It uses labels rather than content hyperlinks. Open in targets are outside the worker sandbox and require physical security review; UI text shaping and AccessKit also still require physical accessibility review.
- Exact versions are intentional for reproducible review, not a claim that they are the latest releases. The `image` 0.25.5 → 0.25.6 patch was required by eframe 0.35 and deliberately retested. Future updates require tests and a new license/security audit.
- `cargo audit` is not installed and was not run. Upstream maintainer/security-response review, fuzzing, Windows runtime testing, and measured memory/CPU baselines remain required.
