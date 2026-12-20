# Dependency and upstream audit

## Scope and provenance

- Clean-room Rust implementation under `apps/preview`; no source was copied from QuickLook, `apps/archive`, or another preview application.
- No Git dependencies, vendored source, binaries, install scripts, network services, or runtime downloads are used.
- Exact crate versions are pinned with `=` in `Cargo.toml`; all direct and transitive versions and checksums are pinned in `Cargo.lock`.
- License and repository evidence comes from `cargo metadata --locked`. The current graph contains **196 packages**, including development and target-specific packages.
- No GPL, LGPL, AGPL, SSPL, or proprietary license was declared in the locked metadata. The only MPL-2.0 packages are `resvg` and `usvg`. This is a provenance record, not a substitute for legal or vulnerability review.

## Direct dependencies

| Crate | Version | Declared license | Upstream | Use and feature decision |
|---|---:|---|---|---|
| `bincode` | 1.3.3 | MIT | https://github.com/servo/bincode | Versioned worker IPC with fixed-width encoding, trailing-byte rejection, and response limits. |
| `flate2` | 1.0.35 | MIT OR Apache-2.0 | https://github.com/rust-lang/flate2-rs | TAR.GZ and OOXML deflate streaming; pure-Rust backend. |
| `fontdb` | 0.22.0 | MIT | https://github.com/RazrFalcon/fontdb | Trusted system-font loading; `fs`/`std` only, no fontconfig or memmap. Files are converted to in-memory sources before lockdown. |
| `hayro` | 0.10.0 | Apache-2.0 OR MIT | https://github.com/LaurenzV/hayro | Pure-Rust CPU PDF page rasterizer; embedded fonts/CMaps, requested page only, annotations excluded. Rust 1.92 MSRV. See the PDF audit below. |
| `image` | 0.25.5 | MIT OR Apache-2.0 | https://github.com/image-rs/image | PNG/JPEG/GIF/WebP decode and thumbnails; only those formats enabled. |
| `pulldown-cmark` | 0.12.2 | MIT | https://github.com/raphlinus/pulldown-cmark | Markdown event stream flattened to plain text. |
| `quick-xml` | 0.37.5 | MIT | https://github.com/tafia/quick-xml | Streaming OOXML parser; DTDs rejected and depth/part sizes capped. |
| `resvg` | 0.44.0 | **MPL-2.0** | https://github.com/RazrFalcon/resvg | SVG rasterization; default features off except `text`. No memmap, fontconfig, or raster-image href feature. |
| `roxmltree` | 0.20.0 | MIT OR Apache-2.0 | https://github.com/RazrFalcon/roxmltree | SVG XML parse with DTD disabled and a node limit. |
| `serde` | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde | Worker model serialization. |
| `serde_json` | 1.0.132 | MIT OR Apache-2.0 | https://github.com/serde-rs/json | Bounded JSON parse and display formatting. |
| `sevenz-rust` | 0.6.1 | Apache-2.0 | https://github.com/dyz1990/sevenz-rust | 7z metadata reader; library default features off. |
| `tar` | 0.4.43 | MIT OR Apache-2.0 | https://github.com/alexcrichton/tar-rs | Streaming TAR metadata reader. |
| `zip` | 2.2.0 | MIT | https://github.com/zip-rs/zip2.git | Archive metadata and OOXML deflate parts; no encryption features. |
| `libc` | 0.2.192 | MIT OR Apache-2.0 | https://github.com/rust-lang/libc | Linux syscall constants only; Linux target dependency. |
| `rlimit` | 0.10.2 | MIT | https://github.com/Nugine/rlimit/ | Linux address-space and CPU limits; Linux target dependency. |
| `seccompiler` | 0.5.0 | Apache-2.0 OR BSD-3-Clause | https://github.com/rust-vmm/seccompiler | Linux seccomp-BPF allowlist; Linux target dependency. |
| `windows-sys` | 0.52.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs | Windows Job Object, restricted token, explicit handle list, process mitigations, and dynamic WFP filters; Windows target dependency. |

Important transitive parser crates include `usvg` 0.44.0 (**MPL-2.0**), `tiny-skia` 0.11.4 (BSD-3-Clause), `rustybuzz` 0.18.0 (MIT), `svgtypes` 0.15.3 (Apache-2.0 OR MIT), `kurbo` 0.11.3 (Apache-2.0 OR MIT), `simplecss` 0.2.2 (Apache-2.0 OR MIT), and `zopfli` 0.8.4 (Apache-2.0). PDF adds hayro sub-crates (Apache-2.0 OR MIT), `vello_cpu`/`vello_common` 0.4.0 (Apache-2.0 OR MIT), `kurbo` 0.13.2 (Apache-2.0 OR MIT), `pic-scale` 0.7.17 (BSD-3-Clause OR Apache-2.0), and `fearless_simd` 1.3.0 (Apache-2.0 OR MIT), all locked with checksums.

`sevenz-rust` enables `compress` only as a dev-dependency for fixture generation. Test builds unify that encoder; normal library builds do not enable it.

## MPL and redistribution obligations

`resvg` and `usvg` are used as unmodified crates under MPL-2.0. This is file-level copyleft, not GPL, but it still requires compliance. Before any binary release:

- include the MPL-2.0 text and all upstream copyright/license notices;
- provide the corresponding unmodified `resvg`/`usvg` source and a valid source-availability mechanism;
- preserve any required source-offer and executable-notice obligations;
- re-audit if either crate is modified, replaced, or linked into a larger distributed work.

Other notable license choices in the lockfile include BSD-3-Clause (`tiny-skia`, `seccompiler` option), 0BSD (`adler2` option), Zlib (`bytemuck`/`miniz_oxide` options), Unlicense (several options), BSL-1.0 (`ryu` option), LLVM-exception (`linux-raw-sys`/`rustix` options), and Unicode-3.0 (`unicode-ident`). Choose and retain the applicable notices for each selected branch.

No third-party source or binary is vendored in this PR. Exact packages, sources, and checksums are in `Cargo.lock`; reproduce the audit with:

```bash
cargo metadata --format-version 1 --locked
cargo tree --locked --edges normal
```

## PDF decision

`hayro` 0.10.0 is adopted under **Apache-2.0 OR MIT**, with embedded fonts/CMaps and no external PDFium runtime. The exact optimized Linux worker measurement is **9,588,608 bytes**, up from **3,625,848 bytes** at baseline `0866cb8`: a **5,962,760-byte (5.687 MiB) delta**. These are `x86_64-unknown-linux-gnu` measurements with rustc 1.100.1 and the recorded size-optimized flags, not a final Windows size.

PDFium/BSD-3-Clause and `pdfium-render`/MIT OR Apache-2.0 were reviewed but not adopted: they require an external native C++ runtime and third-party DLL provenance. No PDFium binary was downloaded or sized. The pure-Rust `pdf` 0.10.0 crate is a parser, not a complete rasterizer. MuPDF/AGPL is rejected.

Hayro has no SECURITY.md or published GitHub advisories at review time, and its README explicitly says timeouts/OOM remain possible. Public issues document prior hangs, stack exhaustion, and overflows. The lockfile's kurbo 0.13.2 passes the negative-dash regression; the post-0.10.0 inline-image issue still crashes the disposable worker in the containment test. No RustSec-clean or vulnerability-free claim is made; `cargo audit` was not installed or run.

Full sources, issue links, exact hashes/flags, NOTICE obligations, alternatives, and test evidence are in [docs/preview/PDF_ENGINE_AUDIT.md](../../docs/preview/PDF_ENGINE_AUDIT.md). Release packaging must retain the selected license branches and hayro `NOTICE.md` attributions.

## Security and maintenance review

- Own crate: `#![deny(unsafe_code)]`, with a targeted allowance only in `src/windows_sandbox/` for Win32 FFI. Process creation is confined to `ProcessRenderer`, the platform backend, and the worker binary; parsers have no shell, dynamic-loading, network, extraction, or evaluation API.
- Linux workers add rlimits and seccomp before reading input. Windows workers use a restricted/LUA token, job limits, an explicit handle list, and dynamic WFP filters. Third-party parsers still require those process boundaries and can contain unsafe code. Hayro is never approved for untrusted input in `LocalRenderer` or the UI process.
- The Windows backend is compile-checked but not runtime-verified. It fails closed on API/self-test errors and must pass [the owner runbook](../../docs/preview/WINDOWS_SANDBOX.md) before untrusted use. Restricted-token file permissions and the inherited desktop remain explicit limitations.
- Exact older versions are intentional for reproducible review, not a claim that they are the latest releases. Update deliberately with tests and a new license/security audit.
- `cargo audit` is not installed and was not run. Upstream maintainer/security-response review, fuzzing, Windows runtime testing, and measured memory/CPU baselines remain required.
