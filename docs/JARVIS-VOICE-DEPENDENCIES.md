# Voice dependency and licence inventory

Date: 2026-12-20. The crate is marked `UNLICENSED` and `publish = false`; no redistribution license for the LyfeOS prototype is granted by this document. This is an engineering inventory, not legal advice or a completed line-by-line source audit.

## Direct Rust dependencies

| Dependency | Exact version | Upstream commit recorded by crate archive | Licence declared by crate | Use / status |
|---|---:|---|---|---|
| `tinyasr` | 0.1.0 | `fd0f28d69037f8910ae432377334c790bdc21016` (archive marks dirty) | GPL-3.0-or-later | Optional ASR adapter; compiled, no model run; distribution review required |
| `rustpotter` | 3.0.2 | `46bbc73223afe5fc7b90f30455046432fc3c9432` | Apache-2.0 | Optional wake-word adapter; compiled, no model run |
| `half` | 2.4.1 | `b2c5209f437fbe189e7e1533b3919a596f4a8dc5` | MIT OR Apache-2.0 | Optional direct pin preventing Rustpotter/Candle/rand resolution failure |
| `cpal` | 0.18.2 | `e1612d5d98152f8dc2a62e1b51ef7cbf4f7f26b7` | Apache-2.0 | Optional native audio; build blocked on Linux ALSA metadata; Windows unverified |
| `hound` | 3.5.1 | `2cddb275183a6146c0dff2c758ff936d00147af1` | Apache-2.0 | WAV decode/encode; tested |
| `serde` | 1.0.230 | `0233d417233589e5429d6235cacdb93d738d543a` | MIT OR Apache-2.0 | Contract/config serialization |
| `serde_json` | 1.0.149 | `4f6dbfac79647d032b0997b5ab73022340c6dab7` | MIT OR Apache-2.0 | JSON events and benchmark reports |
| `sha2` | 0.10.9 | `82c36a428f8d6f05f3bfccdedb243e9d1f85359d` | MIT OR Apache-2.0 | Corpus/model SHA-256 |
| `tempfile` | 3.27.0 | Development dependency | MIT OR Apache-2.0 | Tests only; not a runtime dependency |

The complete resolved normal/build graph, including optional features, is recorded in [dependency-tree.txt](../benchmarks/voice/dependency-tree.txt). `Cargo.lock` is committed for reproducible application builds.

Regenerate the inventory:

```bash
cd services/voice
cargo tree --locked --all-features --edges normal,build --prefix none \
  > ../../benchmarks/voice/dependency-tree.txt
cargo metadata --locked --format-version 1 > /tmp/lyfe-voice-sbom.json
```

## Why `half` is pinned

Rustpotter `3.0.2` uses Candle `0.2.2`. Resolving `half 2.7.1` produced trait errors between the old Candle/rand stack and the new `half` release. Pinning `half = 2.4.1` allowed `cargo check --lib --features rustpotter-provider` and the full provider-feature test suite to pass. This is a compatibility pin, not a security audit or endorsement of the old dependency stack.

## Native runtime and model inventory

| Asset | Included? | Current status / obligation |
|---|---|---|
| TinyASR `.tzf` English/French models | No | GPL-3.0-or-later upstream statement; exact model hash, dataset attribution, source offer and distribution review required |
| Silero VAD `.onnx` | No | Upstream identifies MIT; exact file hash and notice required |
| Sherpa-ONNX runtime/models | No | Apache-2.0 project; model-specific licences; pinned local archive required to prevent build-script downloads |
| Pocket TTS executable/model/voices | No | Exact native release, checkpoint, voice recordings, attribution and prohibited-use terms require review |
| Kokoro/Piper assets | No | Model/runtime/voice-specific copyleft and attribution review required |
| Rustpotter wake model/references | No | Apache-2.0 code; training voice provenance and false-wake test set required |
| English/French evaluation audio | No licensed corpus included | Self-test generates synthetic tones only; real corpus provenance and hashes required |

No model, executable, DLL, WAV corpus, or binary runtime is committed. `.gitignore` excludes WAV, ONNX, TZF, RPW, and Cargo target artifacts.

## Python and redistributables

The implemented library and adapters have no Python runtime dependency. Native-process providers must themselves be native and offline; pointing the adapter at a Python script would violate the distribution requirement and is not an approved configuration. Windows DLL/runtime provenance and notices remain a packaging gate.

Before any distribution, preserve upstream license/notice files, generate a complete SBOM, review transitive licenses and build scripts, record exact model/voice hashes, and obtain explicit copyleft approval for TinyASR, Piper, or other GPL components. Optional compilation in this prototype is not distribution approval.
