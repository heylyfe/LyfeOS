
Generated from `cargo metadata --locked --format-version 1` and the target-filtered `cargo tree --edges normal,build` graphs. Exact versions and registry checksums are pinned in `Cargo.lock`. This is a dependency and license-metadata inventory, not a complete source-security audit, legal opinion, or Windows compatibility result.

## First-party path graph

| Package | Version | Declared license | Use and redistribution boundary |
|---|---:|---|---|
| `launcher` | 0.1.0 | MIT OR Apache-2.0 | Root crate; both license texts are included beside this file. |
| `design-tokens` | 0.1.0 | Undeclared | Shared palette and contrast types. Undeclared metadata is not a redistribution grant; review before binary distribution. |
| `setup-launcher` | 0.1.0 | MIT | Validates Setup active releases; Launcher keeps stable `launch.exe` targets. |
| `lyfe-search` | 0.1.0 | Undeclared | Windows-only Search API behind `SearchProvider`; no Search code is copied or edited. Review before binary distribution. |
| `daily` | 0.1.0 | Undeclared | Calculator, persistent timers, and sticky-note creation through Daily's public API. No license file is present; review before binary distribution. |
| `jarvis-core` | 0.1.0 | Undeclared | Deterministic local Core turns and pending-action confirm/deny flow. No model provider or Full Access is configured. Review before binary distribution. |
| `notifications-core` | 0.1.0 | Undeclared | Daily delivery types and the Windows toast backend required by Daily. Review before binary distribution. |
| `resource-engine` | 0.1.0 | Undeclared | Existing Notifications/Settings path dependency; Launcher adds no sensor or game integration. Review before binary distribution. |
| `settings` | 0.1.0 | MIT | Existing Notifications path dependency for shared notification policy. |
| `screenshot-config` | 0.1.0 | MIT | Existing Settings path dependency; Launcher does not call Screenshot capture APIs. |
| `clipboard-config` | 0.1.0 | MIT | Existing Settings path dependency; Launcher adds no clipboard integration. |

## Third-party normal/build graph

This is the union of the Linux and Windows `cargo tree --locked --edges normal,build` graphs. Windows-family entries are Windows-only. Development dependencies and unrelated target-specific lock entries are listed separately below.

| Package | Exact version | Declared license | Scope | Upstream |
|---|---:|---|---|---|
| `arrayvec` | 0.7.9 | MIT OR Apache-2.0 | Runtime via `rust_decimal` | https://github.com/bluss/arrayvec |
| `autocfg` | 1.5.2 | Apache-2.0 OR MIT | Build support via `rust_decimal`/`num-traits` | https://github.com/cuviper/autocfg |
| `itoa` | 1.0.19 | MIT OR Apache-2.0 | Runtime via `serde_json` | https://github.com/dtolnay/itoa |
| `memchr` | 2.8.4 | Unlicense OR MIT | Runtime via `serde_json` | https://github.com/BurntSushi/memchr |
| `num-traits` | 0.2.19 | MIT OR Apache-2.0 | Runtime via `rust_decimal` | https://github.com/rust-num/num-traits |
| `proc-macro2` | 1.0.107 | MIT OR Apache-2.0 | Build support for derives | https://github.com/dtolnay/proc-macro2 |
| `quote` | 1.0.47 | MIT OR Apache-2.0 | Build support for derives | https://github.com/dtolnay/quote |
| `rust_decimal` | 1.43.0 | MIT | Daily exact decimal calculator/conversions | https://github.com/paupino/rust-decimal |
| `serde` | 1.0.230 | MIT OR Apache-2.0 | Runtime config/recent/Daily serialization | https://github.com/serde-rs/serde |
| `serde_core` | 1.0.230 | MIT OR Apache-2.0 | Runtime via `serde` | https://github.com/serde-rs/serde |
| `serde_derive` | 1.0.230 | MIT OR Apache-2.0 | Build-time derive macros | https://github.com/serde-rs/serde |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | Runtime JSON | https://github.com/serde-rs/json |
| `syn` | 2.0.119 | MIT OR Apache-2.0 | Windows build support | https://github.com/dtolnay/syn |
| `syn` | 3.0.10 | MIT OR Apache-2.0 | Build support for derives | https://github.com/dtolnay/syn |
| `unicode-ident` | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | Build support for derives | https://github.com/dtolnay/unicode-ident |
| `windows` | 0.101.0 | MIT OR Apache-2.0 | Windows Notifications/Setup graph | https://github.com/microsoft/windows-rs |
| `windows-collections` | 0.101.0 | MIT OR Apache-2.0 | Windows runtime graph | https://github.com/microsoft/windows-rs |
| `windows-core` | 0.101.0 | MIT OR Apache-2.0 | Windows runtime graph | https://github.com/microsoft/windows-rs |
| `windows-future` | 0.101.0 | MIT OR Apache-2.0 | Windows runtime graph | https://github.com/microsoft/windows-rs |
| `windows-implement` | 0.101.0 | MIT OR Apache-2.0 | Windows build support | https://github.com/microsoft/windows-rs |
| `windows-interface` | 0.101.0 | MIT OR Apache-2.0 | Windows build support | https://github.com/microsoft/windows-rs |
| `windows-link` | 0.101.0 | MIT OR Apache-2.0 | Windows link support | https://github.com/microsoft/windows-rs |
| `windows-link` | 0.2.1 | MIT OR Apache-2.0 | Link support for `windows-sys` | https://github.com/microsoft/windows-rs |
| `windows-numerics` | 0.101.0 | MIT OR Apache-2.0 | Windows runtime graph | https://github.com/microsoft/windows-rs |
| `windows-reference` | 0.101.0 | MIT OR Apache-2.0 | Windows runtime graph | https://github.com/microsoft/windows-rs |
| `windows-result` | 0.101.0 | MIT OR Apache-2.0 | Windows runtime graph | https://github.com/microsoft/windows-rs |
| `windows-strings` | 0.101.0 | MIT OR Apache-2.0 | Windows runtime graph | https://github.com/microsoft/windows-rs |
| `windows-sys` | 0.61.2 | MIT OR Apache-2.0 | Direct documented Win32 declarations | https://github.com/microsoft/windows-rs |
| `windows-threading` | 0.101.0 | MIT OR Apache-2.0 | Windows runtime graph | https://github.com/microsoft/windows-rs |
| `windows-time` | 0.101.0 | MIT OR Apache-2.0 | Windows runtime graph | https://github.com/microsoft/windows-rs |
| `zmij` | 1.0.23 | MIT | Runtime via `serde_json` | https://github.com/dtolnay/zmij |

## Development-only and other-target lock entries

These 44 package versions are in the complete lockfile but not in either Launcher Linux/Windows normal/build tree above. They come from test graphs or other targets of existing first-party dependencies. `tempfile` is Launcher's direct test dependency; the WASI/WebAssembly entries are not Windows or Linux runtime dependencies.

| Package | Exact version | Declared license | Upstream |
|---|---:|---|---|
| `bitflags` | 2.13.2 | MIT OR Apache-2.0 | https://github.com/bitflags/bitflags |
| `borsh` | 1.9.0 | MIT OR Apache-2.0 | https://github.com/near/borsh-rs |
| `borsh-derive` | 1.9.0 | Apache-2.0 | https://github.com/near/borsh-rs |
| `bumpalo` | 3.20.4 | MIT OR Apache-2.0 | https://github.com/fitzgen/bumpalo |
| `bytes` | 1.12.2 | MIT | https://github.com/tokio-rs/bytes |
| `cfg_aliases` | 0.2.2 | MIT | https://github.com/katharostech/cfg_aliases |
| `cfg-if` | 1.0.5 | MIT OR Apache-2.0 | https://github.com/rust-lang/cfg-if |
| `equivalent` | 1.0.3 | Apache-2.0 OR MIT | https://github.com/indexmap-rs/equivalent |
| `errno` | 0.3.15 | MIT OR Apache-2.0 | https://github.com/lambda-fairy/rust-errno |
| `fastrand` | 2.5.0 | Apache-2.0 OR MIT | https://github.com/smol-rs/fastrand |
| `getrandom` | 0.2.17 | MIT OR Apache-2.0 | https://github.com/rust-random/getrandom |
| `getrandom` | 0.3.4 | MIT OR Apache-2.0 | https://github.com/rust-random/getrandom |
| `getrandom` | 0.4.4 | MIT OR Apache-2.0 | https://github.com/rust-random/getrandom |
| `hashbrown` | 0.17.2 | MIT OR Apache-2.0 | https://github.com/rust-lang/hashbrown |
| `indexmap` | 2.15.0 | Apache-2.0 OR MIT | https://github.com/indexmap-rs/indexmap |
| `libc` | 0.2.192 | MIT OR Apache-2.0 | https://github.com/rust-lang/libc |
| `linux-raw-sys` | 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | https://github.com/sunfishcode/linux-raw-sys |
| `once_cell` | 1.21.4 | MIT OR Apache-2.0 | https://github.com/matklad/once_cell |
| `ppv-lite86` | 0.2.21 | MIT OR Apache-2.0 | https://github.com/cryptocorrosion/cryptocorrosion |
| `proc-macro-crate` | 3.5.0 | MIT OR Apache-2.0 | https://github.com/bkchr/proc-macro-crate |
| `rand` | 0.8.8 | MIT OR Apache-2.0 | https://github.com/rust-random/rand |
| `rand` | 0.9.5 | MIT OR Apache-2.0 | https://github.com/rust-random/rand |
| `rand_chacha` | 0.3.1 | MIT OR Apache-2.0 | https://github.com/rust-random/rand |
| `rand_chacha` | 0.9.0 | MIT OR Apache-2.0 | https://github.com/rust-random/rand |
| `rand_core` | 0.6.4 | MIT OR Apache-2.0 | https://github.com/rust-random/rand |
| `rand_core` | 0.9.5 | MIT OR Apache-2.0 | https://github.com/rust-random/rand |
| `r-efi` | 5.3.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later | https://github.com/r-efi/r-efi |
| `r-efi` | 7.2.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later | https://github.com/r-efi/r-efi |
| `rustix` | 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | https://github.com/bytecodealliance/rustix |
| `rustversion` | 1.0.23 | MIT OR Apache-2.0 | https://github.com/dtolnay/rustversion |
| `tempfile` | 3.27.0 | MIT OR Apache-2.0 | https://github.com/Stebalien/tempfile |
| `toml_datetime` | 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 | https://github.com/toml-rs/toml |
| `toml_edit` | 0.25.22+spec-1.1.0 | MIT OR Apache-2.0 | https://github.com/toml-rs/toml |
| `toml_parser` | 1.1.7+spec-1.1.0 | MIT OR Apache-2.0 | https://github.com/toml-rs/toml |
| `wasi` | 0.11.1+wasi-snapshot-preview1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | https://github.com/bytecodealliance/wasi |
| `wasip2` | 1.0.4+wasi-0.2.12 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | https://github.com/bytecodealliance/wasi-rs |
| `wasm-bindgen` | 0.2.130 | MIT OR Apache-2.0 | https://github.com/wasm-bindgen/wasm-bindgen |
| `wasm-bindgen-macro` | 0.2.130 | MIT OR Apache-2.0 | https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/macro |
| `wasm-bindgen-macro-support` | 0.2.130 | MIT OR Apache-2.0 | https://github.com/wasm-bindgen/wasm-bindgen/tree/main/crates/macro-support |
| `wasm-bindgen-shared` | 0.2.130 | MIT OR Apache-2.0 | https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/shared |
| `winnow` | 1.0.5 | MIT | https://github.com/winnow-rs/winnow |
| `wit-bindgen` | 0.57.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | https://github.com/bytecodealliance/wit-bindgen |
| `zerocopy` | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT | https://github.com/google/zerocopy |
| `zerocopy-derive` | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT | https://github.com/google/zerocopy |

For dual/multi-licensed packages, the distribution may choose a listed permissive option; this inventory does not choose a license on the owner's behalf. In particular, both `r-efi` entries offer MIT or Apache-2.0 alternatives to their LGPL option and are not in the filtered Linux/Windows normal/build graphs. Unicode-3.0 and all selected license notices must be retained in applicable redistributions.

## Direct upstream pins and rationale

Registry versions and `Cargo.lock` checksums pin the exact crate contents. Downloaded packages also provided these source revisions:

| Crate | Upstream source revision | Why used |
|---|---|---|
| `arrayvec 0.7.9` | https://github.com/bluss/arrayvec/tree/f1a57539648565150cace9873f86240a7186aa0e | Locked `rust_decimal` runtime transitive dependency. |
| `autocfg 1.5.2` | https://github.com/cuviper/autocfg/tree/f6fab9e9151633c787c03d2ad36f27260efd74a8 | Locked build support for the decimal graph. |
| `num-traits 0.2.19` | https://github.com/rust-num/num-traits/tree/7ec3d41d39b28190ec1d42db38021107b3951f3a | Locked numeric traits used by `rust_decimal`. |
| `rust_decimal 1.43.0` | https://github.com/paupino/rust-decimal/tree/8592462ca2d928ea46e6358e530a5c7d4b38f7d6 | Daily's exact decimal arithmetic; reused rather than adding a second calculator. |
| `serde 1.0.230` | https://github.com/serde-rs/serde/tree/0233d417233589e5429d6235cacdb93d738d543a | Typed local config, recents, and existing first-party records. |
| `serde_json 1.0.157` | https://github.com/serde-rs/json/tree/fb0e0849a5f39efdf2847519d762fd130ec9f290 | Bounded local JSON; no network service. |
| `windows-sys 0.61.2` | https://github.com/microsoft/windows-rs/tree/32c3144490c016fe496a0aed769bce60987a2e9d | Documented Win32 hotkey, window, list-view, GDI, DPI, shell, and window-discovery declarations. |
| `windows 0.101.0` | https://github.com/microsoft/windows-rs/tree/ac9f713f12ba61f08ad93636c7b5d602988b8320 | Existing Setup/Notifications Windows dependency graph. |
| `tempfile 3.27.0` | https://github.com/Stebalien/tempfile/tree/5c8fa12eb584931b4f1bccfde87eb72fbfa7dc61 | Test-only temporary Setup layouts and config/recent fixtures; not shipped. |

No upstream launcher application, calculator, assistant, icon set, or proprietary asset is copied or rebranded. First-party Daily and JARVIS APIs are reused to avoid parallel action implementations. Crates are not vendored and no binaries are committed.

No GPL, LGPL, or AGPL package appears in the filtered Linux or Windows normal/build graphs. The complete lockfile's other-target `r-efi` entries have LGPL alternatives as documented above. This is license-metadata evidence, not a security-advisory scan or complete license compliance certification. Run source/security and notice reviews before any binary release.

## Reproduce

```sh
cd apps/launcher
cargo metadata --locked --format-version 1
cargo metadata --locked --format-version 1 --filter-platform x86_64-unknown-linux-gnu
cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc
cargo tree --locked --edges normal,build --target x86_64-unknown-linux-gnu
cargo tree --locked --edges normal,build --target x86_64-pc-windows-msvc
```
