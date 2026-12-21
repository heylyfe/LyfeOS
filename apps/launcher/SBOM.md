# Launcher dependency SBOM

Generated from `cargo metadata --locked --format-version 1` and the target-filtered Linux/Windows graphs. Exact versions and registry checksums are pinned in `Cargo.lock`. This is a dependency and license-metadata inventory, not a complete source-security audit, legal opinion, or Windows compatibility result.

## First-party path graph

| Package | Version | Declared license | Use and redistribution boundary |
|---|---:|---|---|
| `launcher` | 0.1.0 | MIT OR Apache-2.0 | Root crate; both license texts are included beside this file. |
| `design-tokens` | 0.1.0 | Undeclared | Shared palette and contrast types through the in-repo public API. Undeclared metadata is not a redistribution grant; review before binary distribution. |
| `setup-launcher` | 0.1.0 | MIT | Validates Setup's active release through `setup_launcher::resolve`; Launcher keeps the stable `launch.exe` target. |
| `lyfe-search` | 0.1.0 | Undeclared | Windows-only `SearchService` API behind Launcher's `SearchProvider` trait. No Search code is copied or edited; review its undeclared license before binary distribution. |

## Third-party runtime and build packages

| Package | Exact version | Declared license | Scope | Upstream |
|---|---:|---|---|---|
| `itoa` | 1.0.19 | MIT OR Apache-2.0 | Runtime, via `serde_json` | https://github.com/dtolnay/itoa |
| `memchr` | 2.8.4 | Unlicense OR MIT | Runtime, via `serde_json` | https://github.com/BurntSushi/memchr |
| `proc-macro2` | 1.0.107 | MIT OR Apache-2.0 | Build support for derives | https://github.com/dtolnay/proc-macro2 |
| `quote` | 1.0.47 | MIT OR Apache-2.0 | Build support for derives | https://github.com/dtolnay/quote |
| `serde` | 1.0.230 | MIT OR Apache-2.0 | Runtime config/recent serialization | https://github.com/serde-rs/serde |
| `serde_core` | 1.0.230 | MIT OR Apache-2.0 | Runtime, via `serde` | https://github.com/serde-rs/serde |
| `serde_derive` | 1.0.230 | MIT OR Apache-2.0 | Build-time derive macros | https://github.com/serde-rs/serde |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | Runtime JSON | https://github.com/serde-rs/json |
| `syn` | 2.0.119 | MIT OR Apache-2.0 | Windows build support | https://github.com/dtolnay/syn |
| `syn` | 3.0.10 | MIT OR Apache-2.0 | Build support for derives | https://github.com/dtolnay/syn |
| `unicode-ident` | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | Build support for derives | https://github.com/dtolnay/unicode-ident |
| `zmij` | 1.0.23 | MIT | Runtime, via `serde_json` | https://github.com/dtolnay/zmij |
| `windows` | 0.101.0 | MIT OR Apache-2.0 | Windows runtime graph via `setup-launcher` | https://github.com/microsoft/windows-rs |
| `windows-collections` | 0.101.0 | MIT OR Apache-2.0 | Windows runtime graph | https://github.com/microsoft/windows-rs |
| `windows-core` | 0.101.0 | MIT OR Apache-2.0 | Windows runtime graph | https://github.com/microsoft/windows-rs |
| `windows-future` | 0.101.0 | MIT OR Apache-2.0 | Windows runtime graph | https://github.com/microsoft/windows-rs |
| `windows-implement` | 0.101.0 | MIT OR Apache-2.0 | Windows build support | https://github.com/microsoft/windows-rs |
| `windows-interface` | 0.101.0 | MIT OR Apache-2.0 | Windows runtime graph | https://github.com/microsoft/windows-rs |
| `windows-link` | 0.101.0 | MIT OR Apache-2.0 | Windows link support | https://github.com/microsoft/windows-rs |
| `windows-numerics` | 0.101.0 | MIT OR Apache-2.0 | Windows runtime graph | https://github.com/microsoft/windows-rs |
| `windows-reference` | 0.101.0 | MIT OR Apache-2.0 | Windows runtime graph | https://github.com/microsoft/windows-rs |
| `windows-result` | 0.101.0 | MIT OR Apache-2.0 | Windows runtime graph | https://github.com/microsoft/windows-rs |
| `windows-strings` | 0.101.0 | MIT OR Apache-2.0 | Windows runtime graph | https://github.com/microsoft/windows-rs |
| `windows-threading` | 0.101.0 | MIT OR Apache-2.0 | Windows runtime graph | https://github.com/microsoft/windows-rs |
| `windows-time` | 0.101.0 | MIT OR Apache-2.0 | Windows runtime graph | https://github.com/microsoft/windows-rs |
| `windows-sys` | 0.61.2 | MIT OR Apache-2.0 | Direct Windows API declarations | https://github.com/microsoft/windows-rs |
| `windows-link` | 0.2.1 | MIT OR Apache-2.0 | Link support for `windows-sys` | https://github.com/microsoft/windows-rs |

## Development-only and other-target lock entries

These packages are not in the Launcher Linux/Windows runtime graph. They are recorded because they appear in target-filtered development graphs or the complete lockfile.

| Package | Exact version | Declared license | Scope | Upstream |
|---|---:|---|---|---|
| `bitflags` | 2.13.2 | MIT OR Apache-2.0 | Linux dev graph via `rustix` | https://github.com/bitflags/bitflags |
| `cfg-if` | 1.0.5 | MIT OR Apache-2.0 | Dev graph | https://github.com/rust-lang/cfg-if |
| `errno` | 0.3.15 | MIT OR Apache-2.0 | Linux dev graph | https://github.com/lambda-fairy/rust-errno |
| `fastrand` | 2.5.0 | Apache-2.0 OR MIT | Dev graph via `tempfile` | https://github.com/smol-rs/fastrand |
| `getrandom` | 0.4.4 | MIT OR Apache-2.0 | Dev graph via `tempfile` | https://github.com/rust-random/getrandom |
| `libc` | 0.2.192 | MIT OR Apache-2.0 | Linux dev graph | https://github.com/rust-lang/libc |
| `linux-raw-sys` | 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Linux dev graph | https://github.com/sunfishcode/linux-raw-sys |
| `once_cell` | 1.21.4 | MIT OR Apache-2.0 | Dev graph via `tempfile` | https://github.com/matklad/once_cell |
| `r-efi` | 7.2.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later | Complete-lock WASI dev entry; absent from filtered Linux/Windows graphs | https://github.com/r-efi/r-efi |
| `rustix` | 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Linux dev graph | https://github.com/bytecodealliance/rustix |
| `tempfile` | 3.27.0 | MIT OR Apache-2.0 | Direct dev dependency for tests | https://github.com/Stebalien/tempfile |

For dual/multi-licensed packages, the distribution may choose a listed permissive option; this inventory does not choose a license on the owner's behalf. In particular, `r-efi` offers MIT or Apache-2.0 alternatives to its LGPL option and is not a Windows/Linux runtime dependency here. Unicode-3.0 and any selected license notices must be retained in applicable redistributions.

## Direct upstream pins and rationale

Registry versions and `Cargo.lock` checksums pin the exact crate contents. The downloaded packages also provided these source revisions:

| Crate | Upstream source revision | Why used |
|---|---|---|
| `serde 1.0.230` | https://github.com/serde-rs/serde/tree/0233d417233589e5429d6235cacdb93d738d543a | Typed local config and recent records; MIT OR Apache-2.0 notices retained upstream. |
| `serde_json 1.0.157` | https://github.com/serde-rs/json/tree/fb0e0849a5f39efdf2847519d762fd130ec9f290 | Bounded local JSON; no network service. |
| `windows-sys 0.61.2` | https://github.com/microsoft/windows-rs/tree/32c3144490c016fe496a0aed769bce60987a2e9d | Documented Win32 hotkey, window, list-view, GDI, DPI, and shell declarations; no copied application code. |
| `windows 0.101.0` | https://github.com/microsoft/windows-rs/tree/ac9f713f12ba61f08ad93636c7b5d602988b8320 | Existing `setup-launcher` Windows dependency, recorded because it is in this crate's resolved Windows graph. |
| `tempfile 3.27.0` | https://github.com/Stebalien/tempfile/tree/5c8fa12eb584931b4f1bccfde87eb72fbfa7dc61 | Test-only temporary Setup layouts and config/recent fixtures; not shipped. |

No upstream launcher application, icon set, or proprietary asset is copied or rebranded. The implementation is independent because the repository has no approved UI framework and needs a small reversible Win32 overlay over existing first-party Search and Setup APIs. Crates are not vendored and no binaries are committed.

No GPL, LGPL, or AGPL package appears in the filtered Linux or Windows runtime graphs. The complete lockfile's WASI-only `r-efi` development entry has an LGPL alternative as documented above. This is license-metadata evidence, not a security-advisory scan or a complete license compliance certification. Run source/security and notice reviews before any binary release.

## Reproduce

```sh
cd apps/launcher
cargo metadata --locked --format-version 1
cargo metadata --locked --format-version 1 --filter-platform x86_64-unknown-linux-gnu
cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc
```
