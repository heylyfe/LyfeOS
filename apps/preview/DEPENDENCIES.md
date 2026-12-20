# Dependency and upstream audit

## Scope and provenance

- Clean-room Rust implementation under `apps/preview`; no source was copied from QuickLook, `apps/archive`, or another preview application.
- No Git dependencies, vendored source, binaries, install scripts, network services, or runtime downloads are used.
- Exact crate versions are pinned with `=` in `Cargo.toml`; all direct and transitive versions and checksums are pinned in `Cargo.lock`.
- License and repository evidence comes from `cargo metadata --locked`. The current graph contains **142 packages**, including development and target-specific packages.
- No GPL, LGPL, AGPL, SSPL, or proprietary license was declared in the locked metadata. The only MPL-2.0 packages are `resvg` and `usvg`. This is a provenance record, not a substitute for legal or vulnerability review.

## Direct dependencies

| Crate | Version | Declared license | Upstream | Use and feature decision |
|---|---:|---|---|---|
| `bincode` | 1.3.3 | MIT | https://github.com/servo/bincode | Versioned worker IPC with fixed-width encoding, trailing-byte rejection, and response limits. |
| `flate2` | 1.0.35 | MIT OR Apache-2.0 | https://github.com/rust-lang/flate2-rs | TAR.GZ and OOXML deflate streaming; pure-Rust backend. |
| `fontdb` | 0.22.0 | MIT | https://github.com/RazrFalcon/fontdb | Trusted system-font loading; `fs`/`std` only, no fontconfig or memmap. Files are converted to in-memory sources before lockdown. |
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

Important transitive parser crates include `usvg` 0.44.0 (**MPL-2.0**), `tiny-skia` 0.11.4 (BSD-3-Clause), `rustybuzz` 0.18.0 (MIT), `svgtypes` 0.15.3 (Apache-2.0 OR MIT), `kurbo` 0.11.3 (Apache-2.0 OR MIT), `simplecss` 0.2.2 (Apache-2.0 OR MIT), and `zopfli` 0.8.4 (Apache-2.0).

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

No PDF engine is included, so this increment adds **0 bytes of PDF engine**. PDFium (BSD-3-Clause) is only a candidate for a separately approved later audit. Its exact binary size, redistributable notices, sandbox behavior, and runtime dependencies must be measured and recorded before adoption. MuPDF/AGPL is rejected.

## Security and maintenance review

- Own crate: `#![forbid(unsafe_code)]`. Process creation is confined to `ProcessRenderer` and the worker binary; parsers have no shell, dynamic-loading, network, extraction, or evaluation API.
- Linux workers add rlimits and seccomp before reading input. Third-party parsers still require that process boundary and can contain unsafe code.
- Non-Linux `ProcessRenderer` fails closed until the Windows restricted-token/Job Object/WFP backend is implemented and tested.
- Exact older versions are intentional for reproducible review, not a claim that they are the latest releases. Update deliberately with tests and a new license/security audit.
- `cargo audit` is not installed and was not run. Upstream maintainer/security-response review, fuzzing, Windows runtime testing, and measured memory/CPU baselines remain required.
