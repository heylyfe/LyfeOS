# Media dependency SBOM

Generated 2026-12-21 from `cargo metadata --locked --format-version 1` and target-filtered metadata for `x86_64-unknown-linux-gnu` and `x86_64-pc-windows-msvc`. `Cargo.lock` contains 61 packages including first-party paths. Filtered metadata contains 48 Linux packages and 61 Windows packages; all 61 locked packages occur in the Windows graph. Exact checksums are in `Cargo.lock`.

This is a dependency and declared-license metadata inventory, not a line-by-line source security audit, legal opinion, or Windows compatibility result. Crates are not vendored. A distribution must retain applicable copyright, license, and notice texts, including Unicode-3.0 where applicable.

## First-party path graph

| Package | Version | Declared licence | Upstream / why |
|---|---:|---|---|
| `media` | 0.1.0 | Undeclared | This root app; repository licensing remains an owner decision. |
| `design-tokens` | 0.1.0 | Undeclared | [crates/design-tokens](../../crates/design-tokens); canonical light/dark/high-contrast colors and contrast checks for Media's solid surfaces and generated icon. Undeclared first-party metadata is not a redistribution grant. |

## Direct third-party selection

- [`image =0.25.9`](https://github.com/image-rs/image), **MIT OR Apache-2.0**: pure-Rust BMP/GIF/JPEG/PNG/WebP decoding and crop/rotate/resize/PNG-save pixel editing. Default features are disabled; AVIF and unrelated formats are not enabled.
- [`kamadak-exif =0.6.1`](https://github.com/kamadak/exif-rs), **BSD-2-Clause**: bounded EXIF field/orientation reading without a native library.
- [`lofty =0.24.0`](https://github.com/Serial-ATA/lofty-rs), **MIT OR Apache-2.0**, default features disabled: pure-Rust audio tags (title, artist, album) and on-demand cover art. Audio-property scanning is disabled; no network or native tag library is used.
- [`windows` and `windows-core =0.101.0`](https://github.com/microsoft/windows-rs), **MIT OR Apache-2.0**, Windows only: documented Win32, GDI, clipboard, hotkey, COM, Media Foundation, and System Media Transport Controls declarations. Windows supplies codecs and the system media overlay; none are bundled.
- [`serde =1.0.230`](https://github.com/serde-rs/serde) with `derive` and [`serde_json =1.0.157`](https://github.com/serde-rs/json), **MIT OR Apache-2.0**: versioned, bounded video-resume and playback/settings JSON serialization.
- `design-tokens` is the only path dependency. No UI framework, ffmpeg/mpv worker, native codec, Python package, network client, or telemetry SDK is used.

## All locked third-party packages

“Both” means present in the current Linux and Windows filtered graphs. “Windows” means present only in the Windows filtered graph. “Build” identifies proc-macro/build-only support packages.

| Package | Version | Declared licence | Target | Upstream and why |
|---|---:|---|---|---|
| `adler2` | 2.0.1 | 0BSD OR MIT OR Apache-2.0 | Both | [oyvindln/adler2](https://github.com/oyvindln/adler2); Adler-32 for PNG/compression. |
| `autocfg` | 1.5.2 | Apache-2.0 OR MIT | Both (build) | [cuviper/autocfg](https://github.com/cuviper/autocfg); compiler capability probes for `num-traits` and image color/math support. |
| `bitflags` | 2.13.2 | MIT OR Apache-2.0 | Both | [bitflags/bitflags](https://github.com/bitflags/bitflags); feature flags in the resolved image graph. |
| `bytemuck` | 1.25.2 | Zlib OR Apache-2.0 OR MIT | Both | [Lokathor/bytemuck](https://github.com/Lokathor/bytemuck); checked plain-data conversion for image/color processing. |
| `byteorder` | 1.5.1 | Unlicense OR MIT | Both | [BurntSushi/byteorder](https://github.com/BurntSushi/byteorder); endian reads for `lofty` tag parsers. |
| `byteorder-lite` | 0.1.0 | Unlicense OR MIT | Both | [image-rs/byteorder-lite](https://github.com/image-rs/byteorder-lite); endian reads/writes for image decoders. |
| `cfg-if` | 1.0.5 | MIT OR Apache-2.0 | Both | [rust-lang/cfg-if](https://github.com/rust-lang/cfg-if); conditional compilation in dependencies. |
| `color_quant` | 1.1.0 | MIT | Both | [image-rs/color_quant](https://github.com/image-rs/color_quant); color quantization used by the GIF/image graph. |
| `crc32fast` | 1.5.6 | MIT OR Apache-2.0 | Both | [srijs/rust-crc32fast](https://github.com/srijs/rust-crc32fast); PNG chunk CRC validation. |
| `data-encoding` | 2.11.1 | MIT | Both | [ia0/data-encoding](https://github.com/ia0/data-encoding); basis data encoding used by `lofty` metadata parsers. |
| `fdeflate` | 0.3.7 | MIT OR Apache-2.0 | Both | [image-rs/fdeflate](https://github.com/image-rs/fdeflate); specialized DEFLATE support for PNG. |
| `flate2` | 1.1.11 | MIT OR Apache-2.0 | Both | [rust-lang/flate2-rs](https://github.com/rust-lang/flate2-rs); PNG compression/decompression. |
| `gif` | 0.14.2 | MIT OR Apache-2.0 | Both | [image-rs/image-gif](https://github.com/image-rs/image-gif); GIF decoding, including first-frame selection. |
| `image` | 0.25.9 | MIT OR Apache-2.0 | Both | [image-rs/image](https://github.com/image-rs/image); direct bounded image decoding, format detection, and quick-edit pixel operations. |
| `image-webp` | 0.2.5 | MIT OR Apache-2.0 | Both | [image-rs/image-webp](https://github.com/image-rs/image-webp); pure-Rust WebP decoder selected by `image`. |
| `itoa` | 1.0.19 | MIT OR Apache-2.0 | Both | [dtolnay/itoa](https://github.com/dtolnay/itoa); integer formatting for `serde_json`. |
| `kamadak-exif` | 0.6.1 | BSD-2-Clause | Both | [kamadak/exif-rs](https://github.com/kamadak/exif-rs); direct EXIF metadata and orientation parser. |
| `lofty` | 0.24.0 | MIT OR Apache-2.0 | Both | [Serial-ATA/lofty-rs](https://github.com/Serial-ATA/lofty-rs); direct pure-Rust title/artist/album tag and cover-art reader. |
| `lofty_attr` | 0.12.0 | MIT OR Apache-2.0 | Both (build) | [Serial-ATA/lofty-rs](https://github.com/Serial-ATA/lofty-rs); proc-macro support resolved by `lofty`. |
| `log` | 0.4.35 | MIT OR Apache-2.0 | Both | [rust-lang/log](https://github.com/rust-lang/log); logging facade resolved by `lofty`; Media installs no logger or telemetry sink. |
| `memchr` | 2.8.4 | Unlicense OR MIT | Both | [BurntSushi/memchr](https://github.com/BurntSushi/memchr); byte searching in JSON/image dependencies. |
| `miniz_oxide` | 0.8.9 | MIT OR Zlib OR Apache-2.0 | Both | [Frommi/miniz_oxide](https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide); DEFLATE backend directly used by `png` 0.18.1. |
| `miniz_oxide` | 0.9.1 | MIT OR Zlib OR Apache-2.0 | Both | [Frommi/miniz_oxide](https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide); second locked backend used through `flate2`. |
| `moxcms` | 0.7.11 | BSD-3-Clause OR Apache-2.0 | Both | [awxkee/moxcms](https://github.com/awxkee/moxcms); color management required by `image` 0.25.9. |
| `mutate_once` | 0.1.2 | BSD-2-Clause | Both | [kamadak/mutate_once-rs](https://github.com/kamadak/mutate_once-rs); write-once interior mutability used by `kamadak-exif`. |
| `num-traits` | 0.2.19 | MIT OR Apache-2.0 | Both | [rust-num/num-traits](https://github.com/rust-num/num-traits); numeric abstractions for image and color math. |
| `ogg_pager` | 0.7.2 | MIT OR Apache-2.0 | Both | [Serial-ATA/lofty-rs](https://github.com/Serial-ATA/lofty-rs); Ogg page reading used by `lofty`. |
| `png` | 0.18.1 | MIT OR Apache-2.0 | Both | [image-rs/image-png](https://github.com/image-rs/image-png); PNG decoder selected by `image`. |
| `paste` | 1.0.15 | MIT OR Apache-2.0 | Both (build) | [dtolnay/paste](https://github.com/dtolnay/paste); proc-macro identifier support resolved by `lofty`. |
| `proc-macro2` | 1.0.107 | MIT OR Apache-2.0 | Both (build) | [dtolnay/proc-macro2](https://github.com/dtolnay/proc-macro2); token support for serde and Windows binding macros. |
| `pxfm` | 0.1.30 | BSD-3-Clause OR Apache-2.0 | Both | [awxkee/pxfm](https://github.com/awxkee/pxfm); floating-point math used by `moxcms`. |
| `quick-error` | 2.0.1 | MIT/Apache-2.0 | Both | [tailhook/quick-error](https://github.com/tailhook/quick-error); error derivation for `image-webp`. |
| `quote` | 1.0.47 | MIT OR Apache-2.0 | Both (build) | [dtolnay/quote](https://github.com/dtolnay/quote); quoting support for serde and Windows binding macros. |
| `serde` | 1.0.230 | MIT OR Apache-2.0 | Both | [serde-rs/serde](https://github.com/serde-rs/serde); direct derive/serialization support for the versioned resume/settings stores. |
| `serde_core` | 1.0.230 | MIT OR Apache-2.0 | Both | [serde-rs/serde](https://github.com/serde-rs/serde); core traits used by `serde`/`serde_json` for resume data and design tokens. |
| `serde_derive` | 1.0.230 | MIT OR Apache-2.0 | Both (build) | [serde-rs/serde](https://github.com/serde-rs/serde); derive macros for resume/settings serialization. |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | Both | [serde-rs/json](https://github.com/serde-rs/json); direct resume/settings JSON and embedded design-token parsing. |
| `simd-adler32` | 0.3.10 | MIT | Both | [mcountryman/simd-adler32](https://github.com/mcountryman/simd-adler32); Adler-32 implementation used by PNG. |
| `syn` | 2.0.119 | MIT OR Apache-2.0 | Windows (build) | [dtolnay/syn](https://github.com/dtolnay/syn); parsing for Windows interface/implement macros. |
| `syn` | 3.0.10 | MIT OR Apache-2.0 | Both (build) | [dtolnay/syn](https://github.com/dtolnay/syn); parsing for `serde_derive`. |
| `unicode-ident` | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | Both (build) | [dtolnay/unicode-ident](https://github.com/dtolnay/unicode-ident); identifier validation for serde and Windows macros. Unicode-3.0 notice obligations apply. |
| `weezl` | 0.1.12 | MIT OR Apache-2.0 | Both | [image-rs/weezl](https://github.com/image-rs/weezl); LZW compression/decompression for GIF. |
| `windows` | 0.101.0 | MIT OR Apache-2.0 | Windows | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); direct Win32/GDI/Media Foundation APIs. |
| `windows-collections` | 0.101.0 | MIT OR Apache-2.0 | Windows | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); collection support resolved by `windows`. |
| `windows-core` | 0.101.0 | MIT OR Apache-2.0 | Windows | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); direct COM/BSTR/interface/error support. |
| `windows-future` | 0.101.0 | MIT OR Apache-2.0 | Windows | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); async support resolved by `windows`. |
| `windows-implement` | 0.101.0 | MIT OR Apache-2.0 | Windows (build) | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); implementation macro for the Media Engine callback. |
| `windows-interface` | 0.101.0 | MIT OR Apache-2.0 | Windows (build) | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); interface macro support. |
| `windows-link` | 0.101.0 | MIT OR Apache-2.0 | Windows (build/link) | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); Windows import-library linking. |
| `windows-numerics` | 0.101.0 | MIT OR Apache-2.0 | Windows | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); numeric support resolved by `windows`. |
| `windows-reference` | 0.101.0 | MIT OR Apache-2.0 | Windows | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); API reference metadata/support resolved by `windows`. |
| `windows-result` | 0.101.0 | MIT OR Apache-2.0 | Windows | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); HRESULT/error support. |
| `windows-strings` | 0.101.0 | MIT OR Apache-2.0 | Windows | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); Windows string support. |
| `windows-threading` | 0.101.0 | MIT OR Apache-2.0 | Windows | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); threading support resolved by `windows`. |
| `windows-time` | 0.101.0 | MIT OR Apache-2.0 | Windows | [microsoft/windows-rs](https://github.com/microsoft/windows-rs); date/time support resolved by the Windows graph. |
| `zlib-rs` | 0.6.10 | Zlib | Both | [trifectatechfoundation/zlib-rs](https://github.com/trifectatechfoundation/zlib-rs); memory-safe DEFLATE implementation in the compression graph. |
| `zmij` | 1.0.23 | MIT | Both | [dtolnay/zmij](https://github.com/dtolnay/zmij); float formatting for `serde_json`. |
| `zune-core` | 0.5.5 | MIT OR Apache-2.0 OR Zlib | Both | [etemesi254/zune-image](https://github.com/etemesi254/zune-image); core utilities for the JPEG decoder. |
| `zune-jpeg` | 0.5.17 | MIT OR Apache-2.0 OR Zlib | Both | [etemesi254/zune-image](https://github.com/etemesi254/zune-image/tree/dev/crates/zune-jpeg); JPEG decoder selected by `image`. |

No GPL, LGPL, AGPL, or SSPL expression appears in the locked metadata. No `dav1d`, `ravif`, `rav1e`, `zenavif`, `av1oxide`, `oxideav-av1`, ffmpeg, or mpv package is resolved. Licence metadata alone is not a security/maintenance guarantee. **`cargo-deny` and `cargo-audit` are not installed in the sandbox, so those licence/advisory scans were not run.** Run advisory and source-security reviews before release.

## Evaluated but not integrated

| Candidate | Version / licence status | Decision and reason |
|---|---|---|
| `image` AVIF routes | `image` 0.25.9 is MIT OR Apache-2.0; optional routes were not resolved | Not enabled. `avif` adds `ravif`/`rgb`; `avif-native` adds `dav1d`/`mp4parse`, requiring separate native, MPL, and BSD provenance/obligation review. |
| [zenavif](https://github.com/imazen/zenavif) | No version selected; upstream declares AGPL-3.0 or commercial | Rejected for the main binary's no-copyleft requirement. |
| [oxideav-av1](https://github.com/OxideAV/oxideav-av1) | No version selected; licence, source, and conformance claims not independently audited | Deferred. No pinned release or completed provenance/conformance review existed for this PR; upstream completeness claims are not relied on. |
| [av1oxide](https://github.com/hakantr/av1oxide) | No version selected; licence, source, and conformance claims not independently audited | Deferred pending an independent audit; upstream performance claims are not relied on and nothing was added speculatively. |
| [ffmpeg](https://ffmpeg.org/) / [mpv](https://mpv.io/) | No version or worker selected; licences vary by build/configuration and commonly include LGPL/GPL components | Not used. Media Foundation keeps codecs in Windows and avoids a second process or bundled codec licence complexity. |

Rejected candidates are not dependencies and no source/binary from them is redistributed.

## Reproduce the inventory

```sh
cd apps/media
cargo metadata --locked --format-version 1
cargo metadata --locked --format-version 1 --filter-platform x86_64-unknown-linux-gnu
cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc
cargo tree --locked --target all --edges normal,build,dev
```
