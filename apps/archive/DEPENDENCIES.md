# Dependency licence audit — apps/archive

Audited 2026-12-22 (regenerated after adding the AES features and the window) against the resolved dependency trees for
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
Zlib, Unlicense, Unicode-3.0, CC0-1.0/MIT-0, or Apache-2.0 WITH LLVM-exception). All
dependencies are pure Rust; no C or assembly code is compiled, so the crate
builds for `x86_64-pc-windows-msvc` without a C toolchain.

Notes on specific licences:

- `byteorder`, `memchr`: `Unlicense OR MIT` — used under the MIT option.
- `linux-raw-sys`, `rustix`: `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR
  MIT` — permissive; LLVM exception only affects patent grant wording.
- `miniz_oxide`: `MIT OR Zlib OR Apache-2.0` — used under MIT/Apache-2.0.
- `adler2`: `0BSD OR MIT OR Apache-2.0` — used under MIT/Apache-2.0.
- `constant_time_eq`: `CC0-1.0 OR MIT-0 OR Apache-2.0` — permissive.
- `sevenz-rust2` and `lzma-rust2` are Apache-2.0; Apache-2.0 notices must be
  preserved on redistribution (see "Redistribution" below).
- Crates that appear in `cargo metadata` but in no compiled tree for our
  targets (e.g. `r-efi`, `zlib-rs`, wasm crates) are
  optional/platform-specific dependencies that are not enabled and not
  compiled; they are excluded from this audit table.

## Direct dependencies

| Crate | Version | License (SPDX) | Scope | Platforms |
|---|---|---|---|---|
| flate2 | 1.1.11 | MIT OR Apache-2.0 | direct | linux/win |
| sevenz-rust2 | 0.28.0 | Apache-2.0 | direct | linux/win |
| sha2 | 0.10.9 | MIT OR Apache-2.0 | direct | linux/win |
| tar | 0.4.47 | MIT OR Apache-2.0 | direct | linux/win |
| zip | 9.10.0 | MIT | direct | linux/win |
| design-tokens | 0.1.0 | in-tree (`crates/design-tokens`) | direct | win |

Feature choices that keep the tree minimal and pure-Rust:

- `zip`: `default-features = false`, only `deflate-flate2` (stored + deflate
  entries) and `aes-crypto` (password-protected zips, WinZip AES). No
  bzip2/lzma/zstd/xz/ppmd codecs, no C libraries.
- `flate2`: default `rust_backend` (miniz_oxide, pure Rust).
- `sevenz-rust2` (the maintained fork of `sevenz-rust`): `default-features =
  false` plus `aes256` (decode only; no bzip2/brotli/ppmd codecs). The `compress` feature is enabled **only** as a
  dev-dependency to build 7z test fixtures; it does not affect normal builds.

## Dev-only dependencies (tests, not shipped)

| Crate | Version | License (SPDX) | Scope | Platforms |
|---|---|---|---|---|
| fastrand | 2.5.0 | Apache-2.0 OR MIT | dev-only (tests) | linux/win |
| once_cell | 1.21.4 | MIT OR Apache-2.0 | dev-only (tests) | linux/win |
| tempfile | 3.27.0 | MIT OR Apache-2.0 | dev-only (tests) | linux/win |
| windows-link | 0.2.1 | MIT OR Apache-2.0 | dev-only (tests) | win |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 | dev-only (tests) | win |

## Transitive dependencies (compiled)

| Crate | Version | License (SPDX) | Platforms |
|---|---|---|---|
| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 | linux/win |
| aes | 0.9.4 | MIT OR Apache-2.0 | linux/win |
| bitflags | 2.13.2 | MIT OR Apache-2.0 | linux |
| block-buffer | 0.10.4 | MIT OR Apache-2.0 | linux/win |
| block-buffer | 0.12.3 | MIT OR Apache-2.0 | linux/win |
| block-padding | 0.4.2 | MIT OR Apache-2.0 | linux/win |
| cbc | 0.2.1 | MIT OR Apache-2.0 | linux/win |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 | linux/win |
| cipher | 0.5.3 | MIT OR Apache-2.0 | linux/win |
| cmov | 0.5.4 | Apache-2.0 OR MIT | linux/win |
| const-oid | 0.10.3 | Apache-2.0 OR MIT | linux/win |
| constant_time_eq | 0.6.2 | CC0-1.0 OR MIT-0 OR Apache-2.0 | linux/win |
| cpubits | 0.1.1 | MIT OR Apache-2.0 | linux/win |
| cpufeatures | 0.2.17 | MIT OR Apache-2.0 | linux/win |
| cpufeatures | 0.3.2 | MIT OR Apache-2.0 | linux/win |
| crc32fast | 1.5.6 | MIT OR Apache-2.0 | linux/win |
| crypto-common | 0.1.7 | MIT OR Apache-2.0 | linux/win |
| crypto-common | 0.2.2 | MIT OR Apache-2.0 | linux/win |
| ctutils | 0.4.9 | Apache-2.0 OR MIT | linux/win |
| digest | 0.10.7 | MIT OR Apache-2.0 | linux/win |
| digest | 0.11.3 | MIT OR Apache-2.0 | linux/win |
| equivalent | 1.0.3 | Apache-2.0 OR MIT | linux/win |
| filetime | 0.2.30 | MIT/Apache-2.0 | linux/win |
| generic-array | 0.14.7 | MIT | linux/win |
| getrandom | 0.4.4 | MIT OR Apache-2.0 | linux/win |
| hashbrown | 0.17.2 | MIT OR Apache-2.0 | linux/win |
| hmac | 0.13.0 | MIT OR Apache-2.0 | linux/win |
| hybrid-array | 0.4.16 | MIT OR Apache-2.0 | linux/win |
| indexmap | 2.15.0 | Apache-2.0 OR MIT | linux/win |
| inout | 0.2.6 | MIT OR Apache-2.0 | linux/win |
| itoa | 1.0.19 | MIT OR Apache-2.0 | win |
| libc | 0.2.192 | MIT OR Apache-2.0 | linux |
| linux-raw-sys | 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | linux |
| lzma-rust2 | 0.26.1 | Apache-2.0 | linux/win |
| memchr | 2.8.4 | Unlicense OR MIT | linux/win |
| miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 | linux/win |
| pbkdf2 | 0.13.0 | MIT OR Apache-2.0 | linux/win |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 | linux/win |
| quote | 1.0.47 | MIT OR Apache-2.0 | linux/win |
| rustix | 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | linux |
| serde_core | 1.0.230 | MIT OR Apache-2.0 | win |
| serde_json | 1.0.157 | MIT OR Apache-2.0 | win |
| sha1 | 0.11.0 | MIT OR Apache-2.0 | linux/win |
| sha2 | 0.11.3 | MIT OR Apache-2.0 | linux/win |
| simd-adler32 | 0.3.10 | MIT | linux/win |
| syn | 2.0.119 | MIT OR Apache-2.0 | linux/win |
| typed-path | 0.13.0 | MIT OR Apache-2.0 | linux/win |
| typenum | 1.20.1 | MIT OR Apache-2.0 | linux/win |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | linux/win |
| windows-link | 0.101.0 | MIT OR Apache-2.0 | win |
| windows-sys | 0.101.0 | MIT OR Apache-2.0 | win |
| xattr | 1.7.0 | MIT OR Apache-2.0 | linux |
| zeroize | 1.9.2 | Apache-2.0 OR MIT | linux/win |
| zeroize_derive | 1.5.0 | Apache-2.0 OR MIT | linux/win |
| zmij | 1.0.23 | MIT | win |

## Redistribution

This crate is `publish = false` and not distributed standalone today. If it
is ever shipped (e.g. inside an installer), preserve the licence texts and
notices of the Apache-2.0 components (`sevenz-rust2`, `lzma-rust2`, and any
`MIT OR Apache-2.0` crate used under Apache-2.0) and keep this file updated
per `docs/THIRD_PARTY.md`.

## Security advisories (cargo audit, 2026-12-20)

`zip` 4.6.1 and `sevenz-rust` 0.6.1 were flagged by RustSec: zip
RUSTSEC-2026-0367/0368/0369/0429/0545/0548 (fixed in zip 9) and sevenz-rust
RUSTSEC-2026-0245 (path traversal in `decompress_impl`) and -0246
(unmaintained, no fix). Archive was not exposed through its own code: it never
calls `zip`'s `extract()`, `ZipStreamReader` or AES, nor `sevenz_rust::decompress*`;
it reads entries itself and writes through its own validated plan. The crates
were upgraded anyway (zip 9.10, sevenz-rust2 0.28) so the shipped tree carries
no known advisory; `cargo audit` now reports none.
