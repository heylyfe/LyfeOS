# Third-party and SBOM notes

## This crate

`packages-bench` is original LyfeOS code licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`. It contains no GPL or Python code and forbids unsafe Rust. The PowerShell and SQL probes are original read-only test harness code. WinGet, UniGetUI, PowerShell, curl, and SQLite are external runtime tools/APIs and are not redistributed here.

## Upstream references

The exact upstream URLs, reviewed pins, licences, and integration boundaries are recorded in `../../docs/packages/PERFORMANCE-DEEP-DIVE.md` section 3. WinGet, UniGetUI, and the WinGet REST reference are MIT-licensed references only; no upstream implementation files are copied into this crate. The COM probe calls public/module API surfaces at runtime and does not bundle Microsoft binaries or the NuGet interop package.

## Rust dependency inventory

The lockfile pins the complete dependency graph. `cargo metadata --locked --format-version 1 --manifest-path apps/packages-bench/Cargo.toml` reported the following licences on 2026-12-20:

| Package | Version | Licence |
|---|---:|---|
| `itoa` | 1.0.19 | MIT OR Apache-2.0 |
| `memchr` | 2.8.4 | Unlicense OR MIT |
| `proc-macro2` | 1.0.107 | MIT OR Apache-2.0 |
| `quote` | 1.0.47 | MIT OR Apache-2.0 |
| `serde` | 1.0.230 | MIT OR Apache-2.0 |
| `serde_core` | 1.0.230 | MIT OR Apache-2.0 |
| `serde_derive` | 1.0.230 | MIT OR Apache-2.0 |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 |
| `syn` | 3.0.10 | MIT OR Apache-2.0 |
| `unicode-ident` | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| `zmij` | 1.0.23 | MIT |

Only `serde` and `serde_json` are direct dependencies; the remaining packages are transitive build/runtime dependencies. Preserve the applicable notices when redistributing the crate or a binary containing these dependencies. Re-run `cargo metadata` and review the lockfile before updating versions or producing an SBOM for a release.
