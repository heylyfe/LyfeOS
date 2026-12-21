# Daily dependency SBOM

Generated 2026-12-21 from `cargo metadata --locked --format-version 1` and the activated package graph from `cargo tree --locked --target all --edges normal,build,dev`. Exact versions and checksums are pinned in `Cargo.lock`. This is a dependency/license-metadata inventory, not a source security audit, legal approval, or Windows compatibility result.

## First-party path graph

Undeclared license metadata is not a grant of redistribution rights. Notepad and syntax-highlight are development-only through the vault compatibility test; the other path crates are in the production graph.

| Package | Version | Declared license | Scope |
|---|---:|---|---|
| `clipboard-config` | 0.1.0 | MIT | production |
| `daily` | 0.1.0 | Undeclared | production |
| `design-tokens` | 0.1.0 | Undeclared | production |
| `notepad` | 0.1.0 | Undeclared | dev-test |
| `notifications-core` | 0.1.0 | Undeclared | production |
| `resource-engine` | 0.1.0 | Undeclared | production |
| `screenshot-config` | 0.1.0 | MIT | production |
| `settings` | 0.1.0 | MIT | production |
| `syntax-highlight` | 0.1.0 | Undeclared | dev-test |

## Activated third-party packages

`dev-test` packages are used only by the Notepad vault compatibility tests. `Windows` packages are selected only for Windows targets. All other rows are in the portable production/build graph. Upstream notices and license texts must be retained when redistributing the corresponding packages.

| Package | Version | Declared license | Scope | Upstream |
|---|---:|---|---|---|
| `aho-corasick` | 1.1.5 | Unlicense OR MIT | dev-test | [https://github.com/BurntSushi/aho-corasick](https://github.com/BurntSushi/aho-corasick) |
| `arrayvec` | 0.7.9 | MIT OR Apache-2.0 | production | [https://github.com/bluss/arrayvec](https://github.com/bluss/arrayvec) |
| `autocfg` | 1.5.2 | Apache-2.0 OR MIT | production | [https://github.com/cuviper/autocfg](https://github.com/cuviper/autocfg) |
| `itoa` | 1.0.19 | MIT OR Apache-2.0 | production | [https://github.com/dtolnay/itoa](https://github.com/dtolnay/itoa) |
| `memchr` | 2.8.4 | Unlicense OR MIT | production | [https://github.com/BurntSushi/memchr](https://github.com/BurntSushi/memchr) |
| `num-traits` | 0.2.19 | MIT OR Apache-2.0 | production | [https://github.com/rust-num/num-traits](https://github.com/rust-num/num-traits) |
| `proc-macro2` | 1.0.107 | MIT OR Apache-2.0 | production | [https://github.com/dtolnay/proc-macro2](https://github.com/dtolnay/proc-macro2) |
| `quote` | 1.0.47 | MIT OR Apache-2.0 | production | [https://github.com/dtolnay/quote](https://github.com/dtolnay/quote) |
| `regex-automata` | 0.4.19 | MIT OR Apache-2.0 | dev-test | [https://github.com/rust-lang/regex](https://github.com/rust-lang/regex) |
| `regex-syntax` | 0.8.12 | MIT OR Apache-2.0 | dev-test | [https://github.com/rust-lang/regex](https://github.com/rust-lang/regex) |
| `regex` | 1.13.2 | MIT OR Apache-2.0 | dev-test | [https://github.com/rust-lang/regex](https://github.com/rust-lang/regex) |
| `rust_decimal` | 1.43.0 | MIT | production | [https://github.com/paupino/rust-decimal](https://github.com/paupino/rust-decimal) |
| `serde_core` | 1.0.230 | MIT OR Apache-2.0 | production | [https://github.com/serde-rs/serde](https://github.com/serde-rs/serde) |
| `serde_derive` | 1.0.230 | MIT OR Apache-2.0 | production | [https://github.com/serde-rs/serde](https://github.com/serde-rs/serde) |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | production | [https://github.com/serde-rs/json](https://github.com/serde-rs/json) |
| `serde` | 1.0.230 | MIT OR Apache-2.0 | production | [https://github.com/serde-rs/serde](https://github.com/serde-rs/serde) |
| `syn` | 2.0.119 | MIT OR Apache-2.0 | production | [https://github.com/dtolnay/syn](https://github.com/dtolnay/syn) |
| `syn` | 3.0.10 | MIT OR Apache-2.0 | production | [https://github.com/dtolnay/syn](https://github.com/dtolnay/syn) |
| `unicode-ident` | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | production | [https://github.com/dtolnay/unicode-ident](https://github.com/dtolnay/unicode-ident) |
| `windows-collections` | 0.101.0 | MIT OR Apache-2.0 | Windows | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-core` | 0.101.0 | MIT OR Apache-2.0 | Windows | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-future` | 0.101.0 | MIT OR Apache-2.0 | Windows | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-implement` | 0.101.0 | MIT OR Apache-2.0 | Windows | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-interface` | 0.101.0 | MIT OR Apache-2.0 | Windows | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-link` | 0.101.0 | MIT OR Apache-2.0 | Windows | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-numerics` | 0.101.0 | MIT OR Apache-2.0 | Windows | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-reference` | 0.101.0 | MIT OR Apache-2.0 | Windows | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-result` | 0.101.0 | MIT OR Apache-2.0 | Windows | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-strings` | 0.101.0 | MIT OR Apache-2.0 | Windows | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-threading` | 0.101.0 | MIT OR Apache-2.0 | Windows | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-time` | 0.101.0 | MIT OR Apache-2.0 | Windows | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows` | 0.101.0 | MIT OR Apache-2.0 | Windows | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `zmij` | 1.0.23 | MIT | production | [https://github.com/dtolnay/zmij](https://github.com/dtolnay/zmij) |

## Direct upstream revisions and rationale

| Direct crate | Exact revision | Why |
|---|---|---|
| `rust_decimal` 1.43.0 | [`8592462ca2d928ea46e6358e530a5c7d4b38f7d6`](https://github.com/paupino/rust-decimal/tree/8592462ca2d928ea46e6358e530a5c7d4b38f7d6) | Exact base-10 standard arithmetic and unit conversions; scientific functions convert through finite `f64` results and are documented as approximate. Default features are disabled; only `std` is enabled. |
| `serde` 1.0.230 | [`0233d417233589e5429d6235cacdb93d738d543a`](https://github.com/serde-rs/serde/tree/0233d417233589e5429d6235cacdb93d738d543a) | Versioned clock-state serialization shared with the existing Notifications graph. |
| `serde_json` 1.0.157 | [`fb0e0849a5f39efdf2847519d762fd130ec9f290`](https://github.com/serde-rs/json/tree/fb0e0849a5f39efdf2847519d762fd130ec9f290) | Local atomic `clock.json` persistence; no network JSON service. |
| `windows` 0.101.0 | [`ac9f713f12ba61f08ad93636c7b5d602988b8320`](https://github.com/microsoft/windows-rs/tree/ac9f713f12ba61f08ad93636c7b5d602988b8320) | Existing Notifications-core toast and presence APIs on Windows only. Daily's own thin shell uses hand-written Win32 FFI and adds no second Windows binding crate. |
| `regex` 1.13.2 | [`4226f214c56e584304520adb9080bcc4c792390e`](https://github.com/rust-lang/regex/tree/4226f214c56e584304520adb9080bcc4c792390e) | Development-only transitive dependency of Notepad's vault compatibility test; not used by Daily production code. |

No upstream application code, assets, binaries, models, or media are copied or vendored. Daily is a clean-room implementation and integrates the existing first-party Notifications and design-token crates by path. No GPL, LGPL, AGPL, or SSPL package appears in the activated graph. Inactive optional packages remain in Cargo's lockfile but are not in the activated graph or product distribution inventory.

## Verification and reproduce

```sh
cd apps/daily
cargo tree --locked --target all --edges normal,build,dev
cargo metadata --locked --format-version 1 --filter-platform x86_64-unknown-linux-gnu
cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc
```

`cargo-deny` and `cargo-audit` are not installed in the build sandbox, so no advisory-scan result is claimed. Run both, review new transitive dependencies, and retain applicable notices before any binary release.
