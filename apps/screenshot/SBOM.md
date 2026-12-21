# Screenshot dependency SBOM

Generated 2026-12-21 from `cargo metadata --locked --format-version 1 --filter-platform <target>` for `x86_64-unknown-linux-gnu` and `x86_64-pc-windows-msvc`. Exact versions and checksums are in `Cargo.lock`. This is a dependency/license-metadata inventory, not a source security audit or a Windows compatibility result.

## First-party path graph

| Package | Version | Declared license | Why |
|---|---:|---|---|
| `screenshot` | 0.1.0 | Undeclared | Root app; repository licensing remains an owner decision. |
| `screenshot-config` | 0.1.0 | MIT | Dependency-free hotkey, mode, and save-path validation shared with Settings. |
| `settings` | 0.1.0 | MIT | Typed, persistent, reversible app preferences. |
| `notifications-core` | 0.1.0 | Undeclared | Shared policy and Windows toast delivery, including local thumbnails. |
| `notepad` | 0.1.0 | Undeclared | Existing local vault paths, filesystem abstraction, and create-new attachment writer reused by Screenshot vault export. |
| `syntax-highlight` | 0.1.0 | Undeclared | Existing Notepad path graph; no highlighter UI is added to Screenshot. |
| `design-tokens` | 0.1.0 | Undeclared | Canonical colors for the original icon, overlay, and annotation tools. |
| `clipboard-config` | 0.1.0 | MIT | Existing Settings path graph; not used for image clipboard formats. |
| `resource-engine` | 0.1.0 | Undeclared | Existing Notifications policy types; Screenshot currently supplies fixed Normal activity. |

Undeclared first-party license metadata is not a grant of redistribution rights. No first-party GPL code is linked into Screenshot.

## Third-party packages

| Package | Version | Declared license | Targets | Upstream and why |
|---|---:|---|---|---|
| `aho-corasick` | 1.1.5 | Unlicense OR MIT | Both | [BurntSushi/aho-corasick](https://github.com/BurntSushi/aho-corasick); multi-pattern search activated by Notepad's `regex-automata` dependency. |
| `adler2` | 2.0.1 | 0BSD OR MIT OR Apache-2.0 | Both | [oyvindln/adler2](https://github.com/oyvindln/adler2); Adler-32 used transitively by PNG/flate2. |
| `bitflags` | 2.13.2 | MIT OR Apache-2.0 | Both | [bitflags/bitflags](https://github.com/bitflags/bitflags); feature flags in the resolved graph. |
| `cfg-if` | 1.0.5 | MIT OR Apache-2.0 | Both | [rust-lang/cfg-if](https://github.com/rust-lang/cfg-if); conditional compilation in compression dependencies. |
| `crc32fast` | 1.5.6 | MIT OR Apache-2.0 | Both | [srijs/rust-crc32fast](https://github.com/srijs/rust-crc32fast); PNG chunk CRCs. |
| `fdeflate` | 0.3.7 | MIT OR Apache-2.0 | Both | [image-rs/fdeflate](https://github.com/image-rs/fdeflate); DEFLATE used by `png`. |
| `flate2` | 1.1.11 | MIT OR Apache-2.0 | Both | [rust-lang/flate2-rs](https://github.com/rust-lang/flate2-rs); PNG compression. |
| `font8x8` | 0.3.1 | MIT | Both | [saibatizoku/font8x8-rs](https://gitlab.com/saibatizoku/font8x8-rs); minimal annotation glyphs. Crate code is MIT; `src/lib.rs` identifies the 8×8 font as public domain. Retain the MIT notice. |
| `itoa` | 1.0.19 | MIT OR Apache-2.0 | Both | [dtolnay/itoa](https://github.com/dtolnay/itoa); integer formatting for `serde_json`. |
| `memchr` | 2.8.4 | Unlicense OR MIT | Both | [BurntSushi/memchr](https://github.com/BurntSushi/memchr); byte searching for `serde_json`. |
| `miniz_oxide` | 0.8.9 | MIT OR Zlib OR Apache-2.0 | Both | [Frommi/miniz_oxide](https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide); compression backend. |
| `miniz_oxide` | 0.9.1 | MIT OR Zlib OR Apache-2.0 | Both | [Frommi/miniz_oxide](https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide); second resolved compression backend version. |
| `png` | 0.18.1 | MIT OR Apache-2.0 | Both | [image-rs/image-png](https://github.com/image-rs/image-png); lazy PNG encoding and decode verification tests. |
| `regex` | 1.13.2 | MIT OR Apache-2.0 | Both | [rust-lang/regex](https://github.com/rust-lang/regex); existing Notepad search dependency activated by the first-party vault path graph. |
| `regex-automata` | 0.4.19 | MIT OR Apache-2.0 | Both | [rust-lang/regex](https://github.com/rust-lang/regex/tree/master/regex-automata); regex engine activated by Notepad. |
| `regex-syntax` | 0.8.12 | MIT OR Apache-2.0 | Both | [rust-lang/regex](https://github.com/rust-lang/regex/tree/master/regex-syntax); regex parser activated by Notepad. |
| `proc-macro2` | 1.0.107 | MIT OR Apache-2.0 | Both | [dtolnay/proc-macro2](https://github.com/dtolnay/proc-macro2); derive-macro support. |
| `quote` | 1.0.47 | MIT OR Apache-2.0 | Both | [dtolnay/quote](https://github.com/dtolnay/quote); derive-macro support. |
| `serde` | 1.0.230 | MIT OR Apache-2.0 | Both | [serde-rs/serde](https://github.com/serde-rs/serde); Settings and Notifications persistence. |
| `serde_core` | 1.0.230 | MIT OR Apache-2.0 | Both | [serde-rs/serde](https://github.com/serde-rs/serde); `serde` implementation support. |
| `serde_derive` | 1.0.230 | MIT OR Apache-2.0 | Both | [serde-rs/serde](https://github.com/serde-rs/serde); persistence derives. |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | Both | [serde-rs/json](https://github.com/serde-rs/json); shared Settings/Notifications JSON. |
| `simd-adler32` | 0.3.10 | MIT | Both | [mcountryman/simd-adler32](https://github.com/mcountryman/simd-adler32); PNG Adler-32 implementation. |
| `syn` | 3.0.10 | MIT OR Apache-2.0 | Both | [dtolnay/syn](https://github.com/dtolnay/syn); derive-macro parsing. |
| `syn` | 2.0.119 | MIT OR Apache-2.0 | Windows | [dtolnay/syn](https://github.com/dtolnay/syn); Windows binding derive support. |
| `unicode-ident` | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | Both | [dtolnay/unicode-ident](https://github.com/dtolnay/unicode-ident); derive identifiers. Unicode-3.0 notice obligations apply. |
| `zlib-rs` | 0.6.10 | Zlib | Both | [trifectatechfoundation/zlib-rs](https://github.com/trifectatechfoundation/zlib-rs); resolved DEFLATE implementation. |
| `zmij` | 1.0.23 | MIT | Both | [dtolnay/zmij](https://github.com/dtolnay/zmij); float formatting for `serde_json`. |
| `windows` | 0.101.0 | MIT OR Apache-2.0 | Windows | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); direct local `Windows.Media.Ocr.OcrEngine`, `SoftwareBitmap`, and buffer APIs for offline OCR, plus Notifications toast/presence APIs through `notifications-core`. Uses installed user-profile recognizer languages; no OCR model or language pack is bundled or downloaded. |
| `windows-collections` | 0.101.0 | MIT OR Apache-2.0 | Windows | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); `windows` support crate. |
| `windows-core` | 0.101.0 | MIT OR Apache-2.0 | Windows | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); COM/WinRT support. |
| `windows-future` | 0.101.0 | MIT OR Apache-2.0 | Windows | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); async support for Windows APIs. |
| `windows-implement` | 0.101.0 | MIT OR Apache-2.0 | Windows | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); interface implementation macros. |
| `windows-interface` | 0.101.0 | MIT OR Apache-2.0 | Windows | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); interface support. |
| `windows-link` | 0.101.0 | MIT OR Apache-2.0 | Windows | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); import-library linking. |
| `windows-link` | 0.2.1 | MIT OR Apache-2.0 | Windows | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); `windows-sys` 0.61.2 linking. |
| `windows-numerics` | 0.101.0 | MIT OR Apache-2.0 | Windows | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); numeric support. |
| `windows-reference` | 0.101.0 | MIT OR Apache-2.0 | Windows | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); API reference support. |
| `windows-result` | 0.101.0 | MIT OR Apache-2.0 | Windows | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); HRESULT support. |
| `windows-strings` | 0.101.0 | MIT OR Apache-2.0 | Windows | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); string support. |
| `windows-sys` | 0.61.2 | MIT OR Apache-2.0 | Windows | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); direct documented GDI, DPI, hotkey, overlay, and clipboard declarations. |
| `windows-threading` | 0.101.0 | MIT OR Apache-2.0 | Windows | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); threading support. |
| `windows-time` | 0.101.0 | MIT OR Apache-2.0 | Windows | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); date/time support for toast expiry. |

No GPL, LGPL, AGPL, or SSPL expression appears in either resolved third-party graph. Crates are not vendored. A binary distribution must retain the applicable license and notice texts, including `font8x8` and Unicode-3.0 notices. Run advisory and source-security reviews before release; no such clean-bill claim is made here.

## Reproduce the inventory

```sh
cd apps/screenshot
cargo metadata --locked --format-version 1 --filter-platform x86_64-unknown-linux-gnu
cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc
cargo deny --manifest-path Cargo.toml check --config ../../deny.toml
```
