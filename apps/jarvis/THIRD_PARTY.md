# JARVIS dependency and provenance inventory

Checked 2026-12-20 with `cargo metadata --locked --format-version 1`. The JARVIS prototype is clean-room code. No Explorer, Search, Monitor, Argus, llama.cpp, Strata, Unsloth, POK-Agent, V-Agent, ASR or TTS upstream source/binary/model was imported, linked, downloaded or executed.

| Package | Locked version | License metadata |
|---|---:|---|
| itoa | 1.0.19 | MIT OR Apache-2.0 |
| memchr | 2.8.4 | Unlicense OR MIT |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 |
| quote | 1.0.47 | MIT OR Apache-2.0 |
| serde | 1.0.230 | MIT OR Apache-2.0 |
| serde_core | 1.0.230 | MIT OR Apache-2.0 |
| serde_derive | 1.0.230 | MIT OR Apache-2.0 |
| serde_json | 1.0.157 | MIT OR Apache-2.0 |
| syn | 3.0.10 | MIT OR Apache-2.0 |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| zmij | 1.0.23 | MIT |

`jarvis-core 0.1.0` declares no license and has `publish = false`; no distribution license is inferred. `Cargo.lock` is the exact dependency inventory. This is a metadata inventory, not a completed legal audit or generated SBOM. Preserve upstream copyright/license notices and review redistribution obligations before packaging. No model or voice license has been selected because no model or voice asset is included.
