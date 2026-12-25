# Widgets dependency SBOM

Every package in `Cargo.lock`, from `cargo metadata --locked --format-version 1`. This includes build-time, test-only and other-platform packages that are not in the Windows program. Checksums are in `Cargo.lock`. This is an inventory, not a security audit or legal approval.

## This repository

| Package | Version | Declared licence | Path |
|---|---|---|---|
| `clipboard-config` | 0.1.0 | MIT | `crates/clipboard-config` |
| `daily-core` | 0.1.0 | Undeclared | `apps/daily-core` |
| `design-tokens` | 0.1.0 | Undeclared | `crates/design-tokens` |
| `hotkeys` | 0.1.0 | MIT | `crates/hotkeys` |
| `notifications-core` | 0.1.0 | Undeclared | `apps/notifications` |
| `resource-engine` | 0.1.0 | Undeclared | `apps/resource-engine` |
| `screenshot-config` | 0.1.0 | MIT | `crates/screenshot-config` |
| `session` | 0.1.0 | MIT OR Apache-2.0 | `apps/session` |
| `settings` | 0.1.0 | MIT | `apps/settings` |
| `setup-launcher` | 0.1.0 | MIT | `apps/setup/launcher` |
| `weather` | 0.1.0 | MIT OR Apache-2.0 | `apps/weather` |
| `widgets` | 0.1.0 | MIT OR Apache-2.0 | `apps/widgets` |
| `workspaces-core` | 0.1.0 | Undeclared | `apps/workspaces` |

## Third party

Where a licence offers a choice, a permissive option is available. Keep the upstream notices when distributing.

| Package | Version | Licence | Source |
|---|---|---|---|
| `android_system_properties` | 0.1.7 | MIT OR Apache-2.0 | https://github.com/nical/android_system_properties |
| `arrayvec` | 0.7.9 | MIT OR Apache-2.0 | https://github.com/bluss/arrayvec |
| `autocfg` | 1.5.2 | Apache-2.0 OR MIT | https://github.com/cuviper/autocfg |
| `bitflags` | 2.13.2 | MIT OR Apache-2.0 | https://github.com/bitflags/bitflags |
| `borsh` | 1.9.0 | MIT OR Apache-2.0 | https://github.com/near/borsh-rs |
| `borsh-derive` | 1.9.0 | Apache-2.0 | https://github.com/near/borsh-rs |
| `bumpalo` | 3.20.4 | MIT OR Apache-2.0 | https://github.com/fitzgen/bumpalo |
| `bytes` | 1.12.2 | MIT | https://github.com/tokio-rs/bytes |
| `cc` | 1.15.0 | MIT OR Apache-2.0 | https://github.com/rust-lang/cc-rs |
| `cfg-if` | 1.0.5 | MIT OR Apache-2.0 | https://github.com/rust-lang/cfg-if |
| `cfg_aliases` | 0.2.2 | MIT | https://github.com/katharostech/cfg_aliases |
| `chrono` | 0.4.46 | MIT OR Apache-2.0 | https://github.com/chronotope/chrono |
| `chrono-tz` | 0.10.4 | MIT OR Apache-2.0 | https://github.com/chronotope/chrono-tz |
| `core-foundation-sys` | 0.8.7 | MIT OR Apache-2.0 | https://github.com/servo/core-foundation-rs |
| `equivalent` | 1.0.3 | Apache-2.0 OR MIT | https://github.com/indexmap-rs/equivalent |
| `errno` | 0.3.15 | MIT OR Apache-2.0 | https://github.com/lambda-fairy/rust-errno |
| `fastrand` | 2.5.0 | Apache-2.0 OR MIT | https://github.com/smol-rs/fastrand |
| `find-msvc-tools` | 0.1.18 | MIT OR Apache-2.0 | https://github.com/rust-lang/cc-rs |
| `futures-core` | 0.3.34 | MIT OR Apache-2.0 | https://github.com/rust-lang/futures-rs |
| `futures-task` | 0.3.34 | MIT OR Apache-2.0 | https://github.com/rust-lang/futures-rs |
| `futures-util` | 0.3.34 | MIT OR Apache-2.0 | https://github.com/rust-lang/futures-rs |
| `getrandom` | 0.2.17 | MIT OR Apache-2.0 | https://github.com/rust-random/getrandom |
| `getrandom` | 0.3.4 | MIT OR Apache-2.0 | https://github.com/rust-random/getrandom |
| `hashbrown` | 0.17.2 | MIT OR Apache-2.0 | https://github.com/rust-lang/hashbrown |
| `iana-time-zone` | 0.1.65 | MIT OR Apache-2.0 | https://github.com/strawlab/iana-time-zone |
| `iana-time-zone-haiku` | 0.1.2 | MIT OR Apache-2.0 | https://github.com/strawlab/iana-time-zone |
| `indexmap` | 2.15.0 | Apache-2.0 OR MIT | https://github.com/indexmap-rs/indexmap |
| `itoa` | 1.0.19 | MIT OR Apache-2.0 | https://github.com/dtolnay/itoa |
| `js-sys` | 0.3.107 | MIT OR Apache-2.0 | https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/js-sys |
| `libc` | 0.2.192 | MIT OR Apache-2.0 | https://github.com/rust-lang/libc |
| `linux-raw-sys` | 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | https://github.com/sunfishcode/linux-raw-sys |
| `log` | 0.4.35 | MIT OR Apache-2.0 | https://github.com/rust-lang/log |
| `memchr` | 2.8.4 | Unlicense OR MIT | https://github.com/BurntSushi/memchr |
| `num-traits` | 0.2.19 | MIT OR Apache-2.0 | https://github.com/rust-num/num-traits |
| `once_cell` | 1.21.4 | MIT OR Apache-2.0 | https://github.com/matklad/once_cell |
| `phf` | 0.12.1 | MIT | https://github.com/rust-phf/rust-phf |
| `phf_shared` | 0.12.1 | MIT | https://github.com/rust-phf/rust-phf |
| `pin-project-lite` | 0.2.19 | Apache-2.0 OR MIT | https://github.com/taiki-e/pin-project-lite |
| `ppv-lite86` | 0.2.21 | MIT OR Apache-2.0 | https://github.com/cryptocorrosion/cryptocorrosion |
| `proc-macro-crate` | 3.5.0 | MIT OR Apache-2.0 | https://github.com/bkchr/proc-macro-crate |
| `proc-macro2` | 1.0.107 | MIT OR Apache-2.0 | https://github.com/dtolnay/proc-macro2 |
| `quote` | 1.0.47 | MIT OR Apache-2.0 | https://github.com/dtolnay/quote |
| `r-efi` | 5.3.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later | https://github.com/r-efi/r-efi |
| `rand` | 0.8.8 | MIT OR Apache-2.0 | https://github.com/rust-random/rand |
| `rand` | 0.9.5 | MIT OR Apache-2.0 | https://github.com/rust-random/rand |
| `rand_chacha` | 0.3.1 | MIT OR Apache-2.0 | https://github.com/rust-random/rand |
| `rand_chacha` | 0.9.0 | MIT OR Apache-2.0 | https://github.com/rust-random/rand |
| `rand_core` | 0.6.4 | MIT OR Apache-2.0 | https://github.com/rust-random/rand |
| `rand_core` | 0.9.5 | MIT OR Apache-2.0 | https://github.com/rust-random/rand |
| `rust_decimal` | 1.43.0 | MIT | https://github.com/paupino/rust-decimal |
| `rustix` | 1.1.7 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | https://github.com/bytecodealliance/rustix |
| `rustversion` | 1.0.23 | MIT OR Apache-2.0 | https://github.com/dtolnay/rustversion |
| `serde` | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| `serde_core` | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| `serde_derive` | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | https://github.com/serde-rs/json |
| `serde_spanned` | 1.1.3 | MIT OR Apache-2.0 | https://github.com/toml-rs/toml |
| `shlex` | 2.0.1 | MIT OR Apache-2.0 | https://github.com/comex/rust-shlex |
| `siphasher` | 1.0.5 | MIT OR Apache-2.0 | https://github.com/jedisct1/rust-siphash |
| `slab` | 0.4.12 | MIT | https://github.com/tokio-rs/slab |
| `syn` | 2.0.119 | MIT OR Apache-2.0 | https://github.com/dtolnay/syn |
| `syn` | 3.0.10 | MIT OR Apache-2.0 | https://github.com/dtolnay/syn |
| `tempfile` | 3.27.0 | MIT OR Apache-2.0 | https://github.com/Stebalien/tempfile |
| `toml` | 0.9.12+spec-1.1.0 | MIT OR Apache-2.0 | https://github.com/toml-rs/toml |
| `toml_datetime` | 0.7.5+spec-1.1.0 | MIT OR Apache-2.0 | https://github.com/toml-rs/toml |
| `toml_datetime` | 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 | https://github.com/toml-rs/toml |
| `toml_edit` | 0.25.22+spec-1.1.0 | MIT OR Apache-2.0 | https://github.com/toml-rs/toml |
| `toml_parser` | 1.1.7+spec-1.1.0 | MIT OR Apache-2.0 | https://github.com/toml-rs/toml |
| `toml_writer` | 1.2.0+spec-1.1.0 | MIT OR Apache-2.0 | https://github.com/toml-rs/toml |
| `unicode-ident` | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | https://github.com/dtolnay/unicode-ident |
| `wasi` | 0.11.1+wasi-snapshot-preview1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | https://github.com/bytecodealliance/wasi |
| `wasip2` | 1.0.4+wasi-0.2.12 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | https://github.com/bytecodealliance/wasi-rs |
| `wasm-bindgen` | 0.2.130 | MIT OR Apache-2.0 | https://github.com/wasm-bindgen/wasm-bindgen |
| `wasm-bindgen-macro` | 0.2.130 | MIT OR Apache-2.0 | https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/macro |
| `wasm-bindgen-macro-support` | 0.2.130 | MIT OR Apache-2.0 | https://github.com/wasm-bindgen/wasm-bindgen/tree/main/crates/macro-support |
| `wasm-bindgen-shared` | 0.2.130 | MIT OR Apache-2.0 | https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/shared |
| `windows` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-collections` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-core` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-core` | 0.62.2 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-future` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-implement` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-implement` | 0.60.2 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-interface` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-interface` | 0.59.3 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-link` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-link` | 0.2.1 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-numerics` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-reference` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-result` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-result` | 0.4.1 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-strings` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-strings` | 0.5.1 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-sys` | 0.61.2 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-threading` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-time` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `winnow` | 0.7.15 | MIT | https://github.com/winnow-rs/winnow |
| `winnow` | 1.0.5 | MIT | https://github.com/winnow-rs/winnow |
| `wit-bindgen` | 0.57.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | https://github.com/bytecodealliance/wit-bindgen |
| `zerocopy` | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT | https://github.com/google/zerocopy |
| `zerocopy-derive` | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT | https://github.com/google/zerocopy |
| `zmij` | 1.0.23 | MIT | https://github.com/dtolnay/zmij |
