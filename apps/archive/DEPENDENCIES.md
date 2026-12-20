# Dependency licence audit — apps/archive

Audited 2026-12-20 against the resolved dependency trees for
`x86_64-unknown-linux-gnu` and `x86_64-pc-windows-msvc` (normal and dev
edges), using `cargo tree -e normal,dev --target <triple>` and licence fields
from `cargo metadata`. Regenerate with:

```sh
cargo tree -e normal,dev --target x86_64-unknown-linux-gnu
cargo tree -e normal,dev --target x86_64-pc-windows-msvc
cargo metadata --format-version 1
```

**Result: no GPL, LGPL, AGPL, or other copyleft code in any compiled
dependency.** Every licence below is permissive (MIT, Apache-2.0, BSD/0BSD,
Zlib, Unlicense, Unicode-3.0, or Apache-2.0 WITH LLVM-exception). All
dependencies are pure Rust; no C or assembly code is compiled, so the crate
builds for `x86_64-pc-windows-msvc` without a C toolchain.

Notes on specific licences:

- `byteorder`, `memchr`: `Unlicense OR MIT` — used under the MIT option.
- `linux-raw-sys`, `rustix`: `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR
  MIT` — permissive; LLVM exception only affects patent grant wording.
- `miniz_oxide`: `MIT OR Zlib OR Apache-2.0` — used under MIT/Apache-2.0.
- `adler2`: `0BSD OR MIT OR Apache-2.0` — used under MIT/Apache-2.0.
- `sevenz-rust` and `lzma-rust` are Apache-2.0; Apache-2.0 notices must be
  preserved on redistribution (see "Redistribution" below).
- Crates that appear in `cargo metadata` but in no compiled tree for our
  targets (e.g. `r-efi`, `zlib-rs`, `chrono`, `serde`, wasm crates) are
  optional/platform-specific dependencies that are not enabled and not
  compiled; they are excluded from this audit table.

## Direct dependencies

| Crate | Version | License (SPDX) | Scope | Platforms |
|---|---|---|---|---|
| flate2 | 1.1.11 | MIT OR Apache-2.0 | direct | linux/win |
| sevenz-rust | 0.6.1 | Apache-2.0 | direct | linux/win |
| sha2 | 0.10.9 | MIT OR Apache-2.0 | direct | linux/win |
| tar | 0.4.47 | MIT OR Apache-2.0 | direct | linux/win |
| zip | 4.6.1 | MIT | direct | linux/win |

Feature choices that keep the tree minimal and pure-Rust:

- `zip`: `default-features = false`, only `deflate-flate2` (stored + deflate
  entries). No bzip2/lzma/zstd/xz/ppmd/aes codecs, no C libraries.
- `flate2`: default `rust_backend` (miniz_oxide, pure Rust).
- `sevenz-rust`: `default-features = false` (decode only; no bzip2/zstd/aes
  optional codecs). The `compress` feature is enabled **only** as a
  dev-dependency to build 7z test fixtures; it does not affect normal builds.

## Dev-only dependencies (tests, not shipped)

| Crate | Version | License (SPDX) | Scope | Platforms |
|---|---|---|---|---|
| fastrand | 2.5.0 | Apache-2.0 OR MIT | dev-only (tests) | linux/win |
| getrandom | 0.4.4 | MIT OR Apache-2.0 | dev-only (tests) | linux/win |
| once_cell | 1.21.4 | MIT OR Apache-2.0 | dev-only (tests) | linux/win |
| tempfile | 3.27.0 | MIT OR Apache-2.0 | dev-only (tests) | linux/win |
| windows-link | 0.2.1 | MIT OR Apache-2.0 | dev-only (tests) | win |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 | dev-only (tests) | win |

## Transitive dependencies (compiled)

| Crate | Version | License (SPDX) | Platforms |
|---|---|---|---|
| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 | linux/win |
| bit-set | 0.6.0 | MIT/Apache-2.0 | linux/win |
| bit-vec | 0.7.0 | MIT/Apache-2.0 | linux/win |
| bitflags | 2.13.2 | MIT OR Apache-2.0 | linux |
| block-buffer | 0.10.4 | MIT OR Apache-2.0 | linux/win |
| byteorder | 1.5.1 | Unlicense OR MIT | linux/win |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 | linux/win |
| cpufeatures | 0.2.17 | MIT OR Apache-2.0 | linux/win |
| crc | 3.4.0 | MIT OR Apache-2.0 | linux/win |
| crc-catalog | 2.5.0 | MIT OR Apache-2.0 | linux/win |
| crc32fast | 1.5.6 | MIT OR Apache-2.0 | linux/win |
| crypto-common | 0.1.7 | MIT OR Apache-2.0 | linux/win |
| deranged | 0.5.9 | MIT OR Apache-2.0 | linux/win |
| digest | 0.10.7 | MIT OR Apache-2.0 | linux/win |
| equivalent | 1.0.3 | Apache-2.0 OR MIT | linux/win |
| filetime | 0.2.30 | MIT/Apache-2.0 | linux/win |
| filetime_creation | 0.2.0 | MIT/Apache-2.0 | linux/win |
| generic-array | 0.14.7 | MIT | linux/win |
| hashbrown | 0.17.2 | MIT OR Apache-2.0 | linux/win |
| indexmap | 2.15.0 | Apache-2.0 OR MIT | linux/win |
| libc | 0.2.192 | MIT OR Apache-2.0 | linux |
| linux-raw-sys | 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | linux |
| lzma-rust | 0.1.7 | Apache-2.0 | linux/win |
| memchr | 2.8.4 | Unlicense OR MIT | linux/win |
| miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 | linux/win |
| nt-time | 0.8.1 | Apache-2.0 OR MIT | linux/win |
| num-conv | 0.2.2 | MIT OR Apache-2.0 | linux/win |
| powerfmt | 0.2.1 | MIT OR Apache-2.0 | linux/win |
| rustix | 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | linux |
| simd-adler32 | 0.3.10 | MIT | linux/win |
| time | 0.3.55 | MIT OR Apache-2.0 | linux/win |
| time-core | 0.1.9 | MIT OR Apache-2.0 | linux/win |
| time-macros | 0.2.32 | MIT OR Apache-2.0 | linux/win |
| typenum | 1.20.1 | MIT OR Apache-2.0 | linux/win |
| windows-sys | 0.52.0 | MIT OR Apache-2.0 | win |
| windows-targets | 0.52.6 | MIT OR Apache-2.0 | win |
| windows_x86_64_msvc | 0.52.6 | MIT OR Apache-2.0 | win |
| xattr | 1.7.0 | MIT OR Apache-2.0 | linux |

## Redistribution

This crate is `publish = false` and not distributed standalone today. If it
is ever shipped (e.g. inside an installer), preserve the licence texts and
notices of the Apache-2.0 components (`sevenz-rust`, `lzma-rust`, and any
`MIT OR Apache-2.0` crate used under Apache-2.0) and keep this file updated
per `docs/THIRD_PARTY.md`.
