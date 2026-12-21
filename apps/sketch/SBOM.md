# Sketch dependency SBOM

Generated from `cargo metadata --locked --format-version 1 --filter-platform <target>` for `x86_64-unknown-linux-gnu` and `x86_64-pc-windows-msvc`. Exact versions and checksums are in `Cargo.lock`. This is a dependency/license-metadata inventory, not a source security audit, legal opinion, or Windows compatibility result.

## Direct decisions

- `png =0.18.1`: PNG open/export and OpenRaster layers; the same pin already used by Screenshot.
- `zip =9.10.0`, default features off, only `deflate-flate2`: OpenRaster zip container. No AES, bzip2, LZMA, Zstandard, XZ, PPMD, or deflate64 feature is enabled. Bumped from 9.0.0 on vibe/main because RUSTSEC-2026-0548 (`ZipStreamReader` local-header names; Sketch only uses `ZipArchive`) flagged 9.0.0; 9.10.0 is the pin Preview already uses. Zip 9.10.0 declares Rust 1.89, so the requested manifest `rust-version = "1.85"` is not a working compiler minimum; README states Rust 1.88+.
- `tiny-skia =0.12.0`, default features off except `std`: anti-aliased line/rectangle/ellipse/polyline rasterisation only. Its `png-format` and `simd` features are disabled. The BSD-3-Clause notice is preserved in `NOTICES.md`.
- `windows-sys =0.61.2`: Windows-only documented pointer, GDI, DPI, dialog, and window declarations.
- `serde =1.0.230` with `derive` and `serde_json =1.0.157`: required for small brush JSON files and recovery metadata. These are the only additions beyond the suggested crates and the required first-party Settings/design-token reuse.
- No UI framework and no other direct dependency was added.

## Licence and notice rules used below

Sketch elects **MIT** where a package offers MIT as an alternative. MIT requires retention of its copyright and permission notice. Apache-2.0 requires its license and any NOTICE; BSD requires copyright/conditions/disclaimer retention and BSD-3-Clause also requires the non-endorsement condition; Zlib requires notice retention and alteration marking; Unicode-3.0 requires its copyright/license notices. `AND` expressions apply in full. Crates are unmodified. Exact upstream notices are collected in `NOTICES.md`; upstream links below identify the source of each notice.

The runtime binary uses only MIT, MIT-0, Apache-2.0, or BSD license choices. `unicode-ident` has a Unicode-3.0 AND expression but is **build-only**, like the other proc-macro crates; it is not linked into `sketch.exe`. Its notice is still recorded for source/build redistribution. If the owner intends the allowed-license list to govern build tools as well as the binary, that transitive build dependency needs explicit review rather than an assumption.

## First-party path graph

| Package | Version | Declared licence | Why |
|---|---:|---|---|
| `sketch` | 0.1.0 | Undeclared | Root app; repository licensing remains an owner decision. |
| `settings` | 0.1.0 | MIT | Typed persistent per-user preferences and shared appearance theme. |
| `design-tokens` | 0.1.0 | Undeclared | Canonical Paper/Ink/Cobalt colours and light/dark/high-contrast roles. Undeclared metadata is not a redistribution grant. |
| `clipboard-config` | 0.1.0 | MIT | Existing Settings path graph; Sketch does not use clipboard formats. |
| `screenshot-config` | 0.1.0 | MIT | Existing Settings path graph; Sketch does not reuse Screenshot capture policy. |

## Third-party and build packages

“Runtime” means linked into the app on the listed target. “Build” means proc-macro/build support and not linked into `sketch.exe`. “Both” means present in the resolved Linux and Windows metadata graphs. Every row records its upstream, exact version, licence, obligation/notices, and reason for inclusion.

| Package | Version | Target | Declared licence | Upstream | Obligations and notices | Why used |
|---|---:|---|---|---|---|---|
| `adler2` | 2.0.1 | Both | 0BSD OR MIT OR Apache-2.0 | [oyvindln/adler2](https://github.com/oyvindln/adler2) | MIT elected; retain MIT notice in `NOTICES.md`. | Adler-32 for resolved DEFLATE backends. |
| `arrayref` | 0.3.9 | Both | BSD-2-Clause | [droundy/arrayref](https://github.com/droundy/arrayref) | Retain BSD copyright/conditions/disclaimer. | Fixed-size array references in tiny-skia. |
| `arrayvec` | 0.7.9 | Both | MIT OR Apache-2.0 | [bluss/arrayvec](https://github.com/bluss/arrayvec) | MIT elected; retain notice. | Bounded arrays in tiny-skia-path. |
| `bitflags` | 2.13.2 | Both | MIT OR Apache-2.0 | [bitflags/bitflags](https://github.com/bitflags/bitflags) | MIT elected; retain notice. | Feature flags in compression/graph crates. |
| `bytemuck` | 1.25.2 | Both | Zlib OR Apache-2.0 OR MIT | [Lokathor/bytemuck](https://github.com/Lokathor/bytemuck) | MIT elected; retain notice. | Checked pixel-slice conversions in tiny-skia. |
| `cfg-if` | 1.0.5 | Both | MIT OR Apache-2.0 | [rust-lang/cfg-if](https://github.com/rust-lang/cfg-if) | MIT elected; retain notice. | Conditional compilation in dependencies. |
| `constant_time_eq` | 0.6.2 | Both | CC0-1.0 OR MIT-0 OR Apache-2.0 | [cesarb/constant_time_eq](https://codeberg.org/cesarb/constant_time_eq) | MIT-0 elected; no attribution required, notice kept anyway. | Zip 9.10 dependency (password comparison code; no AES feature enabled). |
| `crc32fast` | 1.5.6 | Both | MIT OR Apache-2.0 | [srijs/rust-crc32fast](https://github.com/srijs/rust-crc32fast) | MIT elected; retain notice. | PNG and zip chunk CRCs. |
| `equivalent` | 1.0.3 | Both | Apache-2.0 OR MIT | [indexmap-rs/equivalent](https://github.com/indexmap-rs/equivalent) | MIT elected; retain notice. | Key equivalence for indexmap. |
| `fdeflate` | 0.3.7 | Both | MIT OR Apache-2.0 | [image-rs/fdeflate](https://github.com/image-rs/fdeflate) | MIT elected; retain notice. | DEFLATE implementation in the resolved PNG graph. |
| `flate2` | 1.1.11 | Both | MIT OR Apache-2.0 | [rust-lang/flate2-rs](https://github.com/rust-lang/flate2-rs) | MIT elected; retain notice. | Deflate-only zip compression and PNG compression. |
| `getrandom` | 0.4.4 | Both | MIT OR Apache-2.0 | [rust-random/getrandom](https://github.com/rust-random/getrandom) | MIT elected; retain notice. | Zip 9.10 dependency. |
| `hashbrown` | 0.17.2 | Both | MIT OR Apache-2.0 | [rust-lang/hashbrown](https://github.com/rust-lang/hashbrown) | MIT elected; retain notice. | Hash storage used by indexmap. |
| `indexmap` | 2.15.0 | Both | Apache-2.0 OR MIT | [indexmap-rs/indexmap](https://github.com/indexmap-rs/indexmap) | MIT elected; retain notice. | Ordered/indexed zip entries. |
| `itoa` | 1.0.19 | Both | MIT OR Apache-2.0 | [dtolnay/itoa](https://github.com/dtolnay/itoa) | MIT elected; retain notice. | Integer formatting for serde_json. |
| `libc` | 0.2.192 | Linux | MIT OR Apache-2.0 | [rust-lang/libc](https://github.com/rust-lang/libc) | MIT elected; retain notice. | `getrandom` on Linux. |
| `log` | 0.4.35 | Both | MIT OR Apache-2.0 | [rust-lang/log](https://github.com/rust-lang/log) | MIT elected; retain notice. No logger or telemetry is installed. | tiny-skia logging facade. |
| `memchr` | 2.8.4 | Both | Unlicense OR MIT | [BurntSushi/memchr](https://github.com/BurntSushi/memchr) | MIT elected; retain MIT notice. | Byte searching in JSON/zip support. |
| `miniz_oxide` | 0.8.9 | Both | MIT OR Zlib OR Apache-2.0 | [Frommi/miniz_oxide](https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide) | MIT elected; retain notice. | Resolved DEFLATE backend version. |
| `miniz_oxide` | 0.9.1 | Both | MIT OR Zlib OR Apache-2.0 | [Frommi/miniz_oxide](https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide) | MIT elected; retain notice. | Second resolved DEFLATE backend version. |
| `png` | 0.18.1 | Both | MIT OR Apache-2.0 | [image-rs/image-png](https://github.com/image-rs/image-png) | MIT elected; retain notice. | PNG decode/encode and OpenRaster layers. |
| `proc-macro2` | 1.0.107 | Build | MIT OR Apache-2.0 | [dtolnay/proc-macro2](https://github.com/dtolnay/proc-macro2) | MIT elected; retain notice for build/source redistribution. | Serde derive support; not linked into the app. |
| `quote` | 1.0.47 | Build | MIT OR Apache-2.0 | [dtolnay/quote](https://github.com/dtolnay/quote) | MIT elected; retain notice for build/source redistribution. | Proc-macro token generation. |
| `rustversion` | 1.0.23 | Build | MIT OR Apache-2.0 | [dtolnay/rustversion](https://github.com/dtolnay/rustversion) | MIT elected; retain notice. | Build-only, via `constant_time_eq`. |
| `serde` | 1.0.230 | Both | MIT OR Apache-2.0 | [serde-rs/serde](https://github.com/serde-rs/serde) | MIT elected; retain notice. | Brush and recovery serialisation; Settings reuse. |
| `serde_core` | 1.0.230 | Both | MIT OR Apache-2.0 | [serde-rs/serde](https://github.com/serde-rs/serde) | MIT elected; retain notice. | Serde implementation support. |
| `serde_derive` | 1.0.230 | Build | MIT OR Apache-2.0 | [serde-rs/serde](https://github.com/serde-rs/serde) | MIT elected; retain notice for build/source redistribution. | Derive macros; not linked into the app. |
| `serde_json` | 1.0.157 | Both | MIT OR Apache-2.0 | [serde-rs/json](https://github.com/serde-rs/json) | MIT elected; retain notice. | Brush JSON and recovery metadata. |
| `simd-adler32` | 0.3.10 | Both | MIT | [mcountryman/simd-adler32](https://github.com/mcountryman/simd-adler32) | Retain MIT notice. | SIMD Adler-32 in resolved compression graph. |
| `strict-num` | 0.1.1 | Both | MIT | [RazrFalcon/strict-num](https://github.com/RazrFalcon/strict-num) | Retain MIT notice. | Numeric conversions in tiny-skia-path. |
| `syn` | 2.0.119 | Build | MIT OR Apache-2.0 | [dtolnay/syn](https://github.com/dtolnay/syn) | MIT elected; retain notice. | Build-only, via `zeroize_derive`. |
| `syn` | 3.0.10 | Build | MIT OR Apache-2.0 | [dtolnay/syn](https://github.com/dtolnay/syn) | MIT elected; retain notice for build/source redistribution. | Derive parsing; not linked into the app. |
| `tiny-skia` | 0.12.0 | Both | BSD-3-Clause | [linebender/tiny-skia](https://github.com/linebender/tiny-skia) | Retain Google/Yevhenii Reizner copyright, BSD conditions/disclaimer, and non-endorsement term in `NOTICES.md`. | Anti-aliased shapes only. |
| `tiny-skia-path` | 0.12.0 | Both | BSD-3-Clause | [linebender/tiny-skia](https://github.com/linebender/tiny-skia/tree/master/path) | Same BSD-3-Clause notice preserved in `NOTICES.md`. | Path geometry for those shapes. |
| `typed-path` | 0.13.0 | Both | MIT OR Apache-2.0 | [chipsenkbeil/typed-path](https://github.com/chipsenkbeil/typed-path) | MIT elected; retain notice. | Platform-independent zip entry paths. |
| `unicode-ident` | 1.0.27 | Build | (MIT OR Apache-2.0) AND Unicode-3.0 | [dtolnay/unicode-ident](https://github.com/dtolnay/unicode-ident) | MIT election plus Unicode-3.0 notices retained for build/source redistribution; not linked into the app. | Proc-macro identifiers. |
| `windows-link` | 0.2.1 | Windows runtime | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) | MIT elected; retain notice. | Import-library linking for windows-sys. |
| `windows-sys` | 0.61.2 | Windows runtime | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) | MIT elected; retain notice. | Documented Win32 pointer/GDI/DPI/dialog/window APIs. |
| `zeroize` | 1.9.2 | Both | Apache-2.0 OR MIT | [RustCrypto/utils](https://github.com/RustCrypto/utils) | MIT elected; retain notice. | Zip 9.10 dependency. |
| `zeroize_derive` | 1.5.0 | Build | Apache-2.0 OR MIT | [RustCrypto/utils](https://github.com/RustCrypto/utils) | MIT elected; retain notice. | Build-only proc-macro for `zeroize`. |
| `zip` | 9.10.0 | Both | MIT | [zip-rs/zip2](https://github.com/zip-rs/zip2) | Retain MIT notice. | OpenRaster zip with deflate only. |
| `zmij` | 1.0.23 | Both | MIT | [dtolnay/zmij](https://github.com/dtolnay/zmij) | Retain MIT notice. | Float formatting for serde_json. |

No GPL, LGPL, AGPL, or SSPL expression appears in the resolved metadata. No crate source is vendored into this repository. `NOTICES.md` must accompany binary redistribution. Advisory scanning and source-security review are separate release gates; no clean-bill claim is made here.

## Reproduce the inventory

```sh
cd apps/sketch
cargo metadata --locked --format-version 1 --filter-platform x86_64-unknown-linux-gnu
cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc
cargo tree --locked
cargo tree --locked --target x86_64-pc-windows-msvc
cargo deny --manifest-path Cargo.toml check --config ../../deny.toml
```
