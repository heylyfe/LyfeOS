# Sandbox app and core dependency SBOM

Generated from `cargo metadata --manifest-path apps/sandbox/Cargo.toml --format-version 1 --locked` (all targets). Exact versions and checksums are in `Cargo.lock`.

| Package | Exact version | Declared licence | Upstream |
|---|---:|---|---|
| `sandbox-core` | 0.1.0 | MIT OR Apache-2.0 | https://github.com/heylyfe/LyfeOS |
| `design-tokens` | 0.1.0 | Undeclared | https://github.com/heylyfe/LyfeOS |
| `block-buffer` | 0.10.4 | MIT OR Apache-2.0 | https://github.com/RustCrypto/utils |
| `cfg-if` | 1.0.5 | MIT OR Apache-2.0 | https://github.com/rust-lang/cfg-if |
| `cpufeatures` | 0.2.17 | MIT OR Apache-2.0 | https://github.com/RustCrypto/utils |
| `crypto-common` | 0.1.7 | MIT OR Apache-2.0 | https://github.com/RustCrypto/traits |
| `digest` | 0.10.7 | MIT OR Apache-2.0 | https://github.com/RustCrypto/traits |
| `generic-array` | 0.14.7 | MIT | https://github.com/fizyk20/generic-array.git |
| `itoa` | 1.0.19 | MIT OR Apache-2.0 | https://github.com/dtolnay/itoa |
| `libc` | 0.2.192 | MIT OR Apache-2.0 | https://github.com/rust-lang/libc |
| `memchr` | 2.8.4 | Unlicense OR MIT | https://github.com/BurntSushi/memchr |
| `proc-macro2` | 1.0.107 | MIT OR Apache-2.0 | https://github.com/dtolnay/proc-macro2 |
| `quote` | 1.0.47 | MIT OR Apache-2.0 | https://github.com/dtolnay/quote |
| `serde` | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| `serde_core` | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| `serde_derive` | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | https://github.com/serde-rs/json |
| `sha2` | 0.10.9 | MIT OR Apache-2.0 | https://github.com/RustCrypto/hashes |
| `syn` | 3.0.10 | MIT OR Apache-2.0 | https://github.com/dtolnay/syn |
| `typenum` | 1.20.1 | MIT OR Apache-2.0 | https://github.com/paholg/typenum |
| `unicode-ident` | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | https://github.com/dtolnay/unicode-ident |
| `version_check` | 0.9.5 | MIT/Apache-2.0 | https://github.com/SergioBenitez/version_check |
| `windows-link` | 0.2.1 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-sys` | 0.59.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-sys` | 0.61.2 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-targets` | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows_aarch64_gnullvm` | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows_aarch64_msvc` | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows_i686_gnu` | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows_i686_gnullvm` | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows_i686_msvc` | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows_x86_64_gnu` | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows_x86_64_gnullvm` | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows_x86_64_msvc` | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `zmij` | 1.0.23 | MIT | https://github.com/dtolnay/zmij |

`windows-sys`, `windows-link` and the `windows_*` packages are only compiled for Windows targets; `libc` comes in through `cpufeatures` on non-Windows targets only. The window reuses the first-party `design-tokens::ui::win32` panel and logo; it adds no UI framework or upstream application code. No GPL, LGPL or AGPL license expression appears in the activated package metadata. Nothing is vendored.

The pre-existing `design-tokens` manifest has no declared licence. That omission is not a grant of redistribution rights and must be resolved before binary redistribution. A binary release must also keep the applicable licence and notice texts, including the Unicode-3.0 terms for `unicode-ident`; Setup currently copies the executable, not those notices. No security-advisory scan result is claimed here; run one before any release.

Agent tools listed in `src/tools.rs` (Obscura, ripgrep, fd, jaq, ast-grep, difftastic, rust-mcp-filesystem) are **not** dependencies of this crate and are not bundled. They are separately installed programs run as child processes; their records are in `docs/sandbox/AGENT-TOOLS.md`.
