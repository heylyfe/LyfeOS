# Dependency licenses (SBOM)

Every upstream crate in `apps/notepad`'s dependency graph, with version,
license, source URL and why it is used. Verified against the crates'
`Cargo.toml` license fields on 2026-12-21. **No GPL/LGPL/AGPL/SSPL code is
used anywhere in the graph**, so the main binary carries no copyleft
obligations. In-repo crates are listed first.

## Direct dependencies

| Crate | Version | License | Source | Why |
|---|---|---|---|---|
| `design-tokens` | 0.1.0 (in-repo) | MIT OR Apache-2.0 (repo) | `crates/design-tokens` (PR #18) | Canonical LyfeOS colors, incl. `themes.<name>.syntax` syntax colors and WCAG contrast math. Required by the task: use the existing design-tokens crate. |
| `syntax-highlight` | 0.1.0 (in-repo) | MIT OR Apache-2.0 (repo) | `crates/syntax-highlight` (PR #65) | Existing dependency-free highlighter (Rust, JSON, TOML, shell, PowerShell, Markdown). Required by the task: use the existing syntax-highlighter crate. Plain text stays the default fast path. |
| `regex` | 1.13.2 | MIT OR Apache-2.0 | https://github.com/rust-lang/regex | Find/replace with regex (PART 1 requirement) and Unicode-aware case-insensitive literal search. |
| `serde` | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde | Serialization for session/autosave files and the vault index cache. |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | https://github.com/serde-rs/json | JSON format for `session.json` and the rebuildable vault index cache. |

## Transitive dependencies

| Crate | Version | License | Source | Why (pulled in by) |
|---|---|---|---|---|
| `regex-automata` | 0.4.19 | MIT OR Apache-2.0 | https://github.com/rust-lang/regex/tree/master/regex-automata | regex engine (by `regex`) |
| `regex-syntax` | 0.8.12 | MIT OR Apache-2.0 | https://github.com/rust-lang/regex/tree/master/regex-syntax | regex parser (by `regex`) |
| `aho-corasick` | 1.1.5 | Unlicense OR MIT | https://github.com/BurntSushi/aho-corasick | multi-pattern search (by `regex-automata`) |
| `memchr` | 2.8.4 | Unlicense OR MIT | https://github.com/BurntSushi/memchr | byte search primitives (by `regex-automata`, `serde_json`) |
| `serde_core` | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde | serde core traits (by `serde`) |
| `serde_derive` | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde | derive macros (by `serde`) |
| `itoa` | 1.0.19 | MIT OR Apache-2.0 | https://github.com/dtolnay/itoa | integer formatting (by `serde_json`) |
| `zmij` | 1.0.23 | MIT | https://github.com/serde-rs/zmij | float formatting (by `serde_json`) |
| `proc-macro2` | 1.0.107 | MIT OR Apache-2.0 | https://github.com/dtolnay/proc-macro2 | macro infrastructure (by `serde_derive`, `syn`) |
| `quote` | 1.0.47 | MIT OR Apache-2.0 | https://github.com/dtolnay/quote | macro quoting (by `serde_derive`) |
| `syn` | 3.0.10 | MIT OR Apache-2.0 | https://github.com/dtolnay/syn | macro parsing (by `serde_derive`) |
| `unicode-ident` | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | https://github.com/dtolnay/unicode-ident | identifier parsing (by `proc-macro2`, `syn`) |

The graph, clipboard-image and Inbox follow-ups added **no upstream crates**.
PNG header validation, DIB/BMP conversion, unique create-new writes and graph
layout are implemented in this crate. Clipboard's existing `send-to-notepad`
command remains the only vault export command; this PR does not add a Notepad
path dependency to Clipboard.

## What was deliberately NOT used

- **No UI framework crate.** The framework evaluation (PR #24,
  `docs/design/UI-FRAMEWORK-EVALUATION.md`) has not selected a framework, so
  all logic is headless and the only Windows code is hand-written FFI in
  `src/windows.rs` (zero external crates, same convention as
  `apps/explorer`).
- **No `encoding_rs`.** UTF-8/UTF-16 and a clean-room Windows-1252 table are
  implemented in `src/encoding.rs` to keep the graph small and auditable;
  other legacy encodings can be added later behind the same `Encoding` enum.
- **No `proptest`/`quickcheck`.** Property tests use a small deterministic
  xorshift PRNG in `tests/common/mod.rs`.
- **No async runtime, no network crate, no telemetry crate, no `memmap2`.**
  Large files are loaded through a chunked lazy reader over the `FsBackend`
  trait, which also enables the fake-FS failure-injection tests.
- **No Python anywhere in this crate** (build, tests, tools).
