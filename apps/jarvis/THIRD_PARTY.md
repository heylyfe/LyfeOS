# JARVIS dependency and provenance inventory

Checked 2026-12-20 with `cargo metadata --locked --format-version 1`. The JARVIS prototype is clean-room code. No Explorer, Search, Monitor, Argus, llama.cpp, Strata, Unsloth, POK-Agent, V-Agent, ASR or TTS upstream source, binary or model was imported into the crate, linked, or executed. Upstream `llama.cpp` documentation and public model cards were inspected to define an external process boundary.

## Rust packages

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

`jarvis-core 0.1.0` declares no license and has `publish = false`; no distribution license is inferred. `Cargo.lock` is the exact Rust dependency inventory. This is a metadata inventory, not a completed legal audit or generated SBOM.

## External runtime and model candidates

These assets are not included or downloaded by Core. The owner must supply and review them separately.

| Asset | Reference | License | Boundary |
|---|---|---|---|
| `llama.cpp` | Commit `80d05b1e6341d6b2c40833417e9b9ce9ea82d3b7` | MIT | User-supplied `llama-server` child over authenticated loopback HTTP; no linking |
| Qwen3-0.6B / Qwen3-1.7B | Official Qwen model cards | Apache-2.0 | Candidate GGUF only; no file selected or downloaded |
| Granite-4.0-1B | Official IBM model card | Apache-2.0 | Alternative candidate; runtime compatibility not verified |
| SmolLM2-1.7B-Instruct | Official Hugging Face model card | Apache-2.0 | Comparison candidate; not preferred for routing |

Preserve upstream copyright/license notices and review redistribution obligations before packaging any runtime or model. Model license review does not establish tool-calling quality, hardware compatibility, or performance. No model or voice asset is included.
