# Network diagnostics dependency SBOM

Generated from `cargo metadata --manifest-path apps/network/Cargo.toml --format-version 1` and `cargo tree --manifest-path apps/network/Cargo.toml --target all`. Exact versions and checksums are recorded in `Cargo.lock`.

| Package | Exact version | Declared license | Upstream |
|---|---:|---|---|
| `serde` | 1.0.230 | MIT OR Apache-2.0 | [serde-rs/serde](https://github.com/serde-rs/serde) |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | [serde-rs/json](https://github.com/serde-rs/json) |
| `tempfile` | 3.27.0 | MIT OR Apache-2.0 | [Stebalien/tempfile](https://github.com/Stebalien/tempfile) |
| `windows` | 0.58.0 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `bitflags` | 2.13.2 | MIT OR Apache-2.0 | [bitflags/bitflags](https://github.com/bitflags/bitflags) |
| `cfg-if` | 1.0.5 | MIT OR Apache-2.0 | [rust-lang/cfg-if](https://github.com/rust-lang/cfg-if) |
| `errno` | 0.3.15 | MIT OR Apache-2.0 | [lambda-fairy/rust-errno](https://github.com/lambda-fairy/rust-errno) |
| `fastrand` | 2.5.0 | Apache-2.0 OR MIT | [smol-rs/fastrand](https://github.com/smol-rs/fastrand) |
| `getrandom` | 0.4.4 | MIT OR Apache-2.0 | [rust-random/getrandom](https://github.com/rust-random/getrandom) |
| `itoa` | 1.0.19 | MIT OR Apache-2.0 | [dtolnay/itoa](https://github.com/dtolnay/itoa) |
| `libc` | 0.2.192 | MIT OR Apache-2.0 | [rust-lang/libc](https://github.com/rust-lang/libc) |
| `linux-raw-sys` | 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | [sunfishcode/linux-raw-sys](https://github.com/sunfishcode/linux-raw-sys) |
| `memchr` | 2.8.4 | Unlicense OR MIT | [BurntSushi/memchr](https://github.com/BurntSushi/memchr) |
| `once_cell` | 1.21.4 | MIT OR Apache-2.0 | [matklad/once_cell](https://github.com/matklad/once_cell) |
| `proc-macro2` | 1.0.107 | MIT OR Apache-2.0 | [dtolnay/proc-macro2](https://github.com/dtolnay/proc-macro2) |
| `quote` | 1.0.47 | MIT OR Apache-2.0 | [dtolnay/quote](https://github.com/dtolnay/quote) |
| `r-efi` | 7.2.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later | [r-efi/r-efi](https://github.com/r-efi/r-efi) |
| `rustix` | 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | [bytecodealliance/rustix](https://github.com/bytecodealliance/rustix) |
| `serde_core` | 1.0.230 | MIT OR Apache-2.0 | [serde-rs/serde](https://github.com/serde-rs/serde) |
| `serde_derive` | 1.0.230 | MIT OR Apache-2.0 | [serde-rs/serde](https://github.com/serde-rs/serde) |
| `syn` | 2.0.119 | MIT OR Apache-2.0 | [dtolnay/syn](https://github.com/dtolnay/syn) |
| `syn` | 3.0.10 | MIT OR Apache-2.0 | [dtolnay/syn](https://github.com/dtolnay/syn) |
| `unicode-ident` | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | [dtolnay/unicode-ident](https://github.com/dtolnay/unicode-ident) |
| `windows-core` | 0.58.0 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-implement` | 0.58.0 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-interface` | 0.58.0 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-link` | 0.2.1 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-result` | 0.2.0 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-strings` | 0.1.0 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-sys` | 0.61.2 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-targets` | 0.52.6 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows_aarch64_gnullvm` | 0.52.6 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows_aarch64_msvc` | 0.52.6 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows_i686_gnu` | 0.52.6 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows_i686_gnullvm` | 0.52.6 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows_i686_msvc` | 0.52.6 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows_x86_64_gnu` | 0.52.6 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows_x86_64_gnullvm` | 0.52.6 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows_x86_64_msvc` | 0.52.6 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `zmij` | 1.0.23 | MIT | [dtolnay/zmij](https://github.com/dtolnay/zmij) |

The `windows` dependency is target-specific and is not compiled by the Linux fake-backed tests. Architecture-specific `windows_*` packages are selected by Cargo only for their matching targets. History adds Serde/JSON and tempfile; it does not add a network service or upstream application code. No upstream application code is copied or rebranded. Optional Resource Engine/Automation path integrations reuse this crate and record dependencies in their own lockfiles.

Crates are not vendored in this repository. A future binary distribution must retain applicable license and notice texts, including Unicode-3.0, the `r-efi` license choices, and the LLVM-exception terms where selected. Run a Rust security-advisory scan and review every new transitive dependency before release; no advisory-scan result is claimed here.
