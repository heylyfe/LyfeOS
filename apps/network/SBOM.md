# Network diagnostics dependency SBOM

Generated from `cargo metadata --manifest-path apps/network/Cargo.toml --format-version 1` and `cargo tree --manifest-path apps/network/Cargo.toml --target all`. Exact versions and checksums are recorded in `Cargo.lock`.

| Package | Exact version | Declared license | Upstream |
|---|---:|---|---|
| `windows` | 0.58.0 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-core` | 0.58.0 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-implement` | 0.58.0 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-interface` | 0.58.0 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-result` | 0.2.0 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-strings` | 0.1.0 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-targets` | 0.52.6 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows_aarch64_gnullvm` | 0.52.6 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows_aarch64_msvc` | 0.52.6 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows_i686_gnu` | 0.52.6 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows_i686_gnullvm` | 0.52.6 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows_i686_msvc` | 0.52.6 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows_x86_64_gnu` | 0.52.6 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows_x86_64_gnullvm` | 0.52.6 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows_x86_64_msvc` | 0.52.6 | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `proc-macro2` | 1.0.107 | MIT OR Apache-2.0 | [dtolnay/proc-macro2](https://github.com/dtolnay/proc-macro2) |
| `quote` | 1.0.47 | MIT OR Apache-2.0 | [dtolnay/quote](https://github.com/dtolnay/quote) |
| `syn` | 2.0.119 | MIT OR Apache-2.0 | [dtolnay/syn](https://github.com/dtolnay/syn) |
| `unicode-ident` | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | [dtolnay/unicode-ident](https://github.com/dtolnay/unicode-ident) |

The `windows` dependency is target-specific and is not compiled by the Linux fake-backed tests. Architecture-specific `windows_*` packages are selected by Cargo only for their matching targets. No upstream application code is copied or rebranded. The gaming monitor and opt-in history add no package dependency; history enables `Win32_Storage_FileSystem` on the existing pinned `windows` crate for `MoveFileExW`. Optional Resource Engine/Automation path integrations reuse this crate and record the same upstream packages in their own lockfiles.

Crates are not vendored in this repository. A future binary distribution must retain the applicable license and notice texts, including the Unicode-3.0 obligation for `unicode-ident`. Run a Rust security-advisory scan and review any new transitive dependency before release; no advisory-scan result is claimed here.
