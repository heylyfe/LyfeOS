# Dependency and upstream audit

## Scope and provenance

- Clean-room Rust implementation under `apps/preview`; no source was copied from QuickLook, `apps/archive`, or another preview application.
- No Git dependencies, vendored source, binaries, install scripts, network services, or runtime downloads are used.
- Exact crate versions are pinned with `=` in `Cargo.toml`; all direct and transitive versions and checksums are pinned in `Cargo.lock`.
- License and repository evidence below comes from `cargo metadata --locked` for the locked graph. The metadata run covered 102 packages including development and target-specific packages.
- No GPL, LGPL, AGPL, SSPL, or proprietary license was declared in the locked metadata. This is a provenance record, not a substitute for legal review.

## Direct dependencies

| Crate | Version | Declared license | Upstream | Use and feature decision |
|---|---:|---|---|---|
| `flate2` | 1.0.35 | MIT OR Apache-2.0 | https://github.com/rust-lang/flate2-rs | TAR.GZ streaming; default features off, pure-Rust backend. |
| `image` | 0.25.5 | MIT OR Apache-2.0 | https://github.com/image-rs/image | PNG/JPEG/GIF/WebP decode and thumbnails; default features off, only those four formats enabled. |
| `pulldown-cmark` | 0.12.2 | MIT | https://github.com/raphlinus/pulldown-cmark | Event stream flattened to plain text; default features off. |
| `sevenz-rust` | 0.6.1 | Apache-2.0 | https://github.com/dyz1990/sevenz-rust | 7z metadata reader; default features off for the library, so no encoder or optional encryption coders. |
| `serde_json` | 1.0.132 | MIT OR Apache-2.0 | https://github.com/serde-rs/json | Bounded JSON parse and display formatting; recursion limit left enabled. |
| `tar` | 0.4.43 | MIT OR Apache-2.0 | https://github.com/alexcrichton/tar-rs | Streaming TAR metadata reader. |
| `zip` | 2.2.0 | MIT | https://github.com/zip-rs/zip2.git | Raw central-directory entry metadata; default features off, with no compression or encryption feature enabled. |

`sevenz-rust` enables its `compress` feature only as a dev-dependency so tests can generate 7z fixtures. Cargo feature unification includes that encoder in test builds; normal library builds do not enable it.

## Transitive dependency and redistribution notes

The normal graph consists of Rust parser/codec crates, data-structure crates, procedural macros, and platform FFI crates. No C or C++ compression/decoder library is built. `libc`, `rustix`, `linux-raw-sys`, and Windows target crates retain their normal operating-system interface roles.

Notable non-MIT/Apache license choices in the locked metadata:

| Packages | Declared license evidence |
|---|---|
| `adler2` | 0BSD OR MIT OR Apache-2.0 |
| `bytemuck` | Zlib OR Apache-2.0 OR MIT |
| `byteorder`, `byteorder-lite`, `memchr` | Unlicense OR MIT |
| `linux-raw-sys`, `rustix` | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| `miniz_oxide` | MIT OR Zlib OR Apache-2.0 |
| `ryu` | Apache-2.0 OR BSL-1.0 |
| `unicode-ident` | (MIT OR Apache-2.0) AND Unicode-3.0 |
| `zune-core`, `zune-jpeg` | MIT OR Apache-2.0 OR Zlib |
| `lzma-rust`, `sevenz-rust` | Apache-2.0 |
| `color_quant`, `generic-array`, `pulldown-cmark`, `simd-adler32`, `zip` | MIT |

Other locked packages declare MIT, Apache-2.0, or dual MIT/Apache-2.0 terms. Exact package versions, sources, and checksums are in `Cargo.lock`; license expressions and repository URLs can be reproduced with:

```bash
cargo metadata --format-version 1 --locked
cargo tree --locked --edges normal
```

When redistributing binary builds, retain the applicable copyright and license notices for the chosen license branches, including Apache-2.0 notice obligations and the Unicode-3.0 terms where applicable. No third-party source is vendored in this PR.

## Security and maintenance review

- Own crate: `#![forbid(unsafe_code)]`; no subprocess, shell, dynamic library loading, network, extraction, or evaluation API.
- Dependencies: third-party parsers remain in-process attack surface and can contain unsafe code. Their security response history and upstream commit-level review have not been independently audited here.
- Resource controls: source caps and cooperative deadlines are implemented, but parser-internal allocation and CPU limits are not hard isolation. See `README.md` for the required external worker controls.
- Maintenance: exact old versions are intentional for reproducible review, not a claim that they are the latest releases. Update deliberately with tests, license review, and a new lockfile audit.
- Validation still needed: `cargo audit` or equivalent vulnerability matching, upstream maintainer/security-response review, Windows 11 runtime testing, fuzzing, and measured memory/CPU baselines.
