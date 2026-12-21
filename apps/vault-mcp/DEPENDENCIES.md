# Dependency licences (SBOM)

Every package in `apps/vault-mcp`'s locked graph, from
`cargo metadata --format-version 1 --locked` on 2026-12-21. No GPL, LGPL,
AGPL or SSPL anywhere. No new third-party crates: everything below was
already in Notepad's lock file. Nothing is vendored or forked.
"Undeclared" is not a licence grant; licensing of LyfeOS's own crates is
parked by the owner.

| Crate | Version | Declared licence | Source | Why |
|---|---|---|---|---|
| `vault-mcp` | 0.1.0 (in-repo) | Undeclared | `apps/vault-mcp` | This crate. |
| `notepad` | 0.1.0 (in-repo) | Undeclared | `apps/notepad` | Vault, index, full-text search, wikilinks, backlinks, front matter, file I/O. Reused, not copied. |
| `settings` | 0.1.0 (in-repo) | MIT | `apps/settings` | Shared per-user settings file holding `vault_mcp.*`. |
| `design-tokens` | 0.1.0 (in-repo) | Undeclared | `crates/design-tokens` | via `notepad`, `settings` |
| `syntax-highlight` | 0.1.0 (in-repo) | Undeclared | `crates/syntax-highlight` | via `notepad` |
| `clipboard-config` | 0.1.0 (in-repo) | MIT | `crates/clipboard-config` | via `settings` |
| `screenshot-config` | 0.1.0 (in-repo) | MIT | `crates/screenshot-config` | via `settings` |
| `regex` | 1.13.2 | MIT OR Apache-2.0 | https://github.com/rust-lang/regex | Credential patterns that hide notes. |
| `regex-automata` | 0.4.19 | MIT OR Apache-2.0 | https://github.com/rust-lang/regex | via `regex` |
| `regex-syntax` | 0.8.12 | MIT OR Apache-2.0 | https://github.com/rust-lang/regex | via `regex` |
| `aho-corasick` | 1.1.5 | Unlicense OR MIT | https://github.com/BurntSushi/aho-corasick | via `regex` |
| `memchr` | 2.8.4 | Unlicense OR MIT | https://github.com/BurntSushi/memchr | via `regex`, `serde_json` |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | https://github.com/serde-rs/json | JSON-RPC messages (MCP), client config files. |
| `serde` / `serde_core` / `serde_derive` | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde | via `serde_json`, `notepad`, `settings` |
| `itoa` | 1.0.19 | MIT OR Apache-2.0 | https://github.com/dtolnay/itoa | via `serde_json` |
| `zmij` | 1.0.23 | MIT | https://github.com/dtolnay/zmij | via `serde_json` (float formatting) |
| `proc-macro2` | 1.0.107 | MIT OR Apache-2.0 | https://github.com/dtolnay/proc-macro2 | build-time, via `serde_derive` |
| `quote` | 1.0.47 | MIT OR Apache-2.0 | https://github.com/dtolnay/quote | build-time, via `serde_derive` |
| `syn` | 3.0.10 | MIT OR Apache-2.0 | https://github.com/dtolnay/syn | build-time, via `serde_derive` |
| `unicode-ident` | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | https://github.com/dtolnay/unicode-ident | build-time, via `proc-macro2` |

Obligations: MIT/Apache-2.0/Unlicense/Unicode-3.0 need the licence text
and copyright notices kept when the binary is redistributed (bundle them in
the Setup package's third-party notices). No MCP SDK is used: the protocol
(JSON-RPC 2.0 over stdio, spec https://modelcontextprotocol.io, versions
2024-11-05 to 2026-07-28) is implemented directly in `src/lib.rs`, so there
is no upstream to fork.
