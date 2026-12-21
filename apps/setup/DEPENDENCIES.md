# apps/setup dependencies

Generated 2026-12-20 from `cargo metadata --locked --format-version 1` (all targets, normal and dev dependencies). `Cargo.lock` is the exact package SBOM. Licence fields and direct manifests were reviewed, not every line of transitive source.

Direct dependencies: `serde` 1.0, `serde_json` 1.0, `sha2` 0.10, `hex` 0.4 (all MIT OR Apache-2.0), `ed25519-dalek` 2.2 (BSD-3-Clause, verifying key type), `updater-core` (in-repo Updater crate, signature and layout checks). Windows only: `windows` =0.101.0 (MIT OR Apache-2.0, the same pin as Audio, Workspaces and Notifications). Dev only: `rand_core`, `semver`, `tempfile`, `setup-launcher` (in-repo).

`apps/setup/launcher` (the `launch.exe` binary): `serde` 1.0 and `serde_json` 1.0 (MIT OR Apache-2.0), `windows` =0.101.0 on Windows only (MIT OR Apache-2.0); dev only `tempfile`. Its own `Cargo.lock` is its exact SBOM.

`apps/setup/cli` (the `setup.exe` binary): the in-repo `setup` crate, `ed25519-dalek` 2.2 (BSD-3-Clause, parses the pinned release key), `hex` 0.4 (MIT OR Apache-2.0), `windows` =0.101.0 on Windows only (Ctrl+C handling and console checks). Its own `Cargo.lock` is its exact SBOM.

No GPL, LGPL-only or AGPL code. `r-efi` is offered under MIT OR Apache-2.0 OR LGPL-2.1-or-later and is used under MIT/Apache-2.0; it is only pulled in for UEFI targets through `getrandom` (a dev dependency). `updater-core` declares no licence field yet. Known inherited advisory: `curve25519-dalek` 4.1.3 (through `ed25519-dalek`, same as the Updater and Recovery; tracked in docs/TEST-REPORT.md). Upstream licences and notices must be kept when redistributing these packages.

| Package | Version | Licence | Source |
|---|---|---|---|
| `base64ct` | 1.8.3 | Apache-2.0 OR MIT | crates.io |
| `bitflags` | 2.13.2 | MIT OR Apache-2.0 | crates.io |
| `block-buffer` | 0.10.4 | MIT OR Apache-2.0 | crates.io |
| `cfg-if` | 1.0.5 | MIT OR Apache-2.0 | crates.io |
| `const-oid` | 0.9.6 | Apache-2.0 OR MIT | crates.io |
| `cpufeatures` | 0.2.17 | MIT OR Apache-2.0 | crates.io |
| `crypto-common` | 0.1.7 | MIT OR Apache-2.0 | crates.io |
| `curve25519-dalek` | 4.1.3 | BSD-3-Clause | crates.io |
| `curve25519-dalek-derive` | 0.1.1 | MIT/Apache-2.0 | crates.io |
| `der` | 0.7.10 | Apache-2.0 OR MIT | crates.io |
| `digest` | 0.10.7 | MIT OR Apache-2.0 | crates.io |
| `displaydoc` | 0.2.7 | MIT OR Apache-2.0 | crates.io |
| `ed25519` | 2.2.3 | Apache-2.0 OR MIT | crates.io |
| `ed25519-dalek` | 2.2.0 | BSD-3-Clause | crates.io |
| `errno` | 0.3.15 | MIT OR Apache-2.0 | crates.io |
| `fastrand` | 2.5.0 | Apache-2.0 OR MIT | crates.io |
| `fiat-crypto` | 0.2.9 | MIT OR Apache-2.0 OR BSD-1-Clause | crates.io |
| `form_urlencoded` | 1.2.3 | MIT OR Apache-2.0 | crates.io |
| `generic-array` | 0.14.7 | MIT | crates.io |
| `getrandom` | 0.2.17 | MIT OR Apache-2.0 | crates.io |
| `getrandom` | 0.4.4 | MIT OR Apache-2.0 | crates.io |
| `hex` | 0.4.3 | MIT OR Apache-2.0 | crates.io |
| `icu_collections` | 2.4.0 | Unicode-3.0 | crates.io |
| `icu_locale_core` | 2.4.0 | Unicode-3.0 | crates.io |
| `icu_normalizer` | 2.4.0 | Unicode-3.0 | crates.io |
| `icu_normalizer_data` | 2.4.0 | Unicode-3.0 | crates.io |
| `icu_properties` | 2.4.0 | Unicode-3.0 | crates.io |
| `icu_properties_data` | 2.4.0 | Unicode-3.0 | crates.io |
| `icu_provider` | 2.4.0 | Unicode-3.0 | crates.io |
| `idna` | 1.1.0 | MIT OR Apache-2.0 | crates.io |
| `idna_adapter` | 1.2.2 | Apache-2.0 OR MIT | crates.io |
| `itoa` | 1.0.19 | MIT OR Apache-2.0 | crates.io |
| `libc` | 0.2.192 | MIT OR Apache-2.0 | crates.io |
| `linux-raw-sys` | 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | crates.io |
| `litemap` | 0.8.3 | Unicode-3.0 | crates.io |
| `memchr` | 2.8.4 | Unlicense OR MIT | crates.io |
| `once_cell` | 1.21.4 | MIT OR Apache-2.0 | crates.io |
| `percent-encoding` | 2.3.2 | MIT OR Apache-2.0 | crates.io |
| `pkcs8` | 0.10.2 | Apache-2.0 OR MIT | crates.io |
| `potential_utf` | 0.1.6 | Unicode-3.0 | crates.io |
| `proc-macro2` | 1.0.107 | MIT OR Apache-2.0 | crates.io |
| `quote` | 1.0.47 | MIT OR Apache-2.0 | crates.io |
| `r-efi` | 7.2.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later | crates.io |
| `rand_core` | 0.6.4 | MIT OR Apache-2.0 | crates.io |
| `rustc_version` | 0.4.1 | MIT OR Apache-2.0 | crates.io |
| `rustix` | 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | crates.io |
| `semver` | 1.0.28 | MIT OR Apache-2.0 | crates.io |
| `serde` | 1.0.230 | MIT OR Apache-2.0 | crates.io |
| `serde_core` | 1.0.230 | MIT OR Apache-2.0 | crates.io |
| `serde_derive` | 1.0.230 | MIT OR Apache-2.0 | crates.io |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | crates.io |
| `sha2` | 0.10.9 | MIT OR Apache-2.0 | crates.io |
| `signature` | 2.2.0 | Apache-2.0 OR MIT | crates.io |
| `smallvec` | 1.16.7 | MIT OR Apache-2.0 | crates.io |
| `spki` | 0.7.3 | Apache-2.0 OR MIT | crates.io |
| `stable_deref_trait` | 1.2.1 | MIT OR Apache-2.0 | crates.io |
| `subtle` | 2.6.1 | BSD-3-Clause | crates.io |
| `syn` | 2.0.119 | MIT OR Apache-2.0 | crates.io |
| `syn` | 3.0.10 | MIT OR Apache-2.0 | crates.io |
| `synstructure` | 0.14.0 | MIT | crates.io |
| `tempfile` | 3.27.0 | MIT OR Apache-2.0 | crates.io |
| `thiserror` | 2.0.21 | MIT OR Apache-2.0 | crates.io |
| `thiserror-impl` | 2.0.21 | MIT OR Apache-2.0 | crates.io |
| `tinystr` | 0.8.5 | Unicode-3.0 | crates.io |
| `typenum` | 1.20.1 | MIT OR Apache-2.0 | crates.io |
| `unicode-ident` | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | crates.io |
| `updater-core` | 0.1.0 | (none) | in-repo path |
| `url` | 2.5.9 | MIT OR Apache-2.0 | crates.io |
| `utf8_iter` | 1.1.0 | Apache-2.0 OR MIT | crates.io |
| `utf_types` | 1.0.0 | Apache-2.0 OR MIT | crates.io |
| `version_check` | 0.9.5 | MIT/Apache-2.0 | crates.io |
| `wasi` | 0.11.1+wasi-snapshot-preview1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | crates.io |
| `windows` | 0.101.0 | MIT OR Apache-2.0 | crates.io |
| `windows-collections` | 0.101.0 | MIT OR Apache-2.0 | crates.io |
| `windows-core` | 0.101.0 | MIT OR Apache-2.0 | crates.io |
| `windows-future` | 0.101.0 | MIT OR Apache-2.0 | crates.io |
| `windows-implement` | 0.101.0 | MIT OR Apache-2.0 | crates.io |
| `windows-interface` | 0.101.0 | MIT OR Apache-2.0 | crates.io |
| `windows-link` | 0.101.0 | MIT OR Apache-2.0 | crates.io |
| `windows-link` | 0.2.1 | MIT OR Apache-2.0 | crates.io |
| `windows-numerics` | 0.101.0 | MIT OR Apache-2.0 | crates.io |
| `windows-reference` | 0.101.0 | MIT OR Apache-2.0 | crates.io |
| `windows-result` | 0.101.0 | MIT OR Apache-2.0 | crates.io |
| `windows-strings` | 0.101.0 | MIT OR Apache-2.0 | crates.io |
| `windows-sys` | 0.59.0 | MIT OR Apache-2.0 | crates.io |
| `windows-sys` | 0.61.2 | MIT OR Apache-2.0 | crates.io |
| `windows-targets` | 0.52.6 | MIT OR Apache-2.0 | crates.io |
| `windows-threading` | 0.101.0 | MIT OR Apache-2.0 | crates.io |
| `windows-time` | 0.101.0 | MIT OR Apache-2.0 | crates.io |
| `windows_aarch64_gnullvm` | 0.52.6 | MIT OR Apache-2.0 | crates.io |
| `windows_aarch64_msvc` | 0.52.6 | MIT OR Apache-2.0 | crates.io |
| `windows_i686_gnu` | 0.52.6 | MIT OR Apache-2.0 | crates.io |
| `windows_i686_gnullvm` | 0.52.6 | MIT OR Apache-2.0 | crates.io |
| `windows_i686_msvc` | 0.52.6 | MIT OR Apache-2.0 | crates.io |
| `windows_x86_64_gnu` | 0.52.6 | MIT OR Apache-2.0 | crates.io |
| `windows_x86_64_gnullvm` | 0.52.6 | MIT OR Apache-2.0 | crates.io |
| `windows_x86_64_msvc` | 0.52.6 | MIT OR Apache-2.0 | crates.io |
| `writeable` | 0.6.4 | Unicode-3.0 | crates.io |
| `yoke` | 0.8.4 | Unicode-3.0 | crates.io |
| `yoke-derive` | 0.8.4 | Unicode-3.0 | crates.io |
| `zerofrom` | 0.1.8 | Unicode-3.0 | crates.io |
| `zerofrom-derive` | 0.1.8 | Unicode-3.0 | crates.io |
| `zeroize` | 1.9.2 | Apache-2.0 OR MIT | crates.io |
| `zerotrie` | 0.2.5 | Unicode-3.0 | crates.io |
| `zerovec` | 0.11.9 | Unicode-3.0 | crates.io |
| `zerovec-derive` | 0.11.7 | Unicode-3.0 | crates.io |
| `zmij` | 1.0.23 | MIT | crates.io |

`apps/setup/pack` (the `pack` build tool, runs on the build machine and is never shipped): `updater-core` (in-repo), `ed25519-dalek` 2.2 (BSD-3-Clause, signing), `rand_core` 0.6 with `getrandom` (key generation), `semver` 1.0, `serde_json` 1.0, `sha2` 0.10, `hex` 0.4 (MIT OR Apache-2.0); dev only `tempfile`. Its own `Cargo.lock` is its exact SBOM.
