# Dictation third-party inventory

Base: `vibe/main` commit `aa63dd8e5e19d9f6f21550a8b1f7ca4efd2b0d25`. This is a source and licence-metadata inventory, not legal advice or a completed transitive security audit. `Cargo.lock` pins the complete resolved graph and checksums. No binary, model, recording, or transcript is committed.

## Direct application dependencies

| Component | Exact version / revision | Upstream URL | Declared licence | Use and obligations |
|---|---|---|---|---|
| `dictation` | 0.1.0, first-party | [LyfeOS](https://github.com/heylyfe/LyfeOS/tree/aa63dd8e5e19d9f6f21550a8b1f7ca4efd2b0d25/apps/dictation) | UNLICENSED; no redistribution grant | New clean-room app code. Repository licensing remains an owner decision. |
| `lyfe-voice` | 0.1.0, first-party | [voice source](https://github.com/heylyfe/LyfeOS/tree/aa63dd8e5e19d9f6f21550a8b1f7ca4efd2b0d25/services/voice) | UNLICENSED; no redistribution grant | Reuses CPAL capture, PCM conversion, cancellation, and canonical JSONL stdio transport. No provider code is linked. |
| `settings` | 0.1.0, first-party | [Settings source](https://github.com/heylyfe/LyfeOS/tree/aa63dd8e5e19d9f6f21550a8b1f7ca4efd2b0d25/apps/settings) | MIT | Reads existing Clipboard, Screenshot, and JARVIS hotkey settings for conflict checks. Notice preserved in `notices/`. |
| `windows` and `windows-core` | 0.101.0; upstream `ac9f713f12ba61f08ad93636c7b5d602988b8320` | [microsoft/windows-rs](https://github.com/microsoft/windows-rs/tree/ac9f713f12ba61f08ad93636c7b5d602988b8320) | MIT OR Apache-2.0 | Windows-only hotkey, no-focus overlay, UI Automation, COM, and Unicode `SendInput` APIs. Both notices are preserved; MIT is elected for redistribution. |
| `cpal` | 0.18.2; upstream `e1612d5d98152f8dc2a62e1b51ef7cbf4f7f26b7` | [RustAudio/cpal](https://github.com/RustAudio/cpal/tree/e1612d5d98152f8dc2a62e1b51ef7cbf4f7f26b7) | Apache-2.0 | Optional `native-audio` microphone capture only. Notice preserved. |
| `tempfile` | 3.27.0; upstream `5c8fa12eb584931b4f1bccfde87eb72fbfa7dc61` | [Stebalien/tempfile](https://github.com/Stebalien/tempfile/tree/5c8fa12eb584931b4f1bccfde87eb72fbfa7dc61) | MIT OR Apache-2.0 | Development-only temporary directories for conflict and process tests; not a runtime dependency. |

Transitive packages and their exact versions are in `Cargo.lock`. A binary-specific distribution still needs a complete transitive licence, notice, vulnerability, and source review; the direct notices here are not represented as a complete SBOM clearance.

## Separate speech worker and local assets

Dictation starts `services/voice-transcribe` by explicit path. It does not link or download it. This replaced the GPL TinyASR worker, which JARVIS still uses.

| Component | Exact version / revision | Upstream URL | Declared licence | Reason and obligations |
|---|---|---|---|---|
| `voice-transcribe-worker` / `transcribe-worker` | 0.1.0, first-party | `services/voice-transcribe` | UNLICENSED; no redistribution grant | New code against the `lyfe-voice` contract. One process per utterance. |
| `transcribe-cpp`, `-sys`, `-types` | 0.6.0; `fcdf11ce393741db1bf7a84c9d3b6d74c6684866`; crate checksums in `Cargo.lock` | [handy-computer/transcribe.cpp](https://github.com/handy-computer/transcribe.cpp/tree/fcdf11ce393741db1bf7a84c9d3b6d74c6684866) | MIT | Runs Cohere Transcribe 2 offline from Rust, with no Python. Keep the MIT notice. |
| ggml | 1.1.0, vendored in `transcribe-cpp-sys` 0.6.0 | [ggml-org/ggml](https://github.com/ggml-org/ggml) | MIT | CPU and optional Vulkan maths. Keep the MIT notice. |
| miniz | 3.1.1, vendored in `transcribe-cpp-sys` 0.6.0 | [richgel999/miniz](https://github.com/richgel999/miniz) | MIT | Built into transcribe.cpp. Keep the MIT notice. |
| `cohere-transcribe-2.0-nano-Q8_0.gguf` (default) | `e964315c3683c5c767418452ccce0819f455ac11`; SHA-256 `2afb16bce03e75f2c25aefc3dbc0eaba8734a98a6ddb3bba50147d6b6fcbcd89` | [model page](https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf/tree/e964315c3683c5c767418452ccce0819f455ac11) | Apache-2.0 | English and French speech model, quantised from `CohereLabs/cohere-transcribe-2.0-nano`. Local file, not in Git. Ship the Apache-2.0 text and attribution if redistributed. |
| `cohere-transcribe-2.0-Q8_0.gguf` (optional) | `c5ee570b152bafdede71a08da15a10526d889209`; SHA-256 `5541edf296d1c2eac72aa299d653ad750dc1161c8986e1a3df560c3f1507d9ca` | [model page](https://huggingface.co/handy-computer/cohere-transcribe-2.0-gguf/tree/c5ee570b152bafdede71a08da15a10526d889209) | Apache-2.0 | More accurate, about 2.5 GB of memory. Same obligations. |
| `silero-vad-v6.2-F32.gguf` | `a9b2d61c20ae4ddf3644edb34969e8185a485448`; SHA-256 `0d871a800c420fdd5d1b17a3aea4296d1c39608f0ff4a9295eb76457eb1c88e6` | [model page](https://huggingface.co/handy-computer/silero-vad-v6.2-gguf/tree/a9b2d61c20ae4ddf3644edb34969e8185a485448) and [Silero VAD](https://github.com/snakers4/silero-vad) | MIT | Finds speech before the speech model runs. Keep the Silero notice. |

Cargo packages of the worker: [SBOM](../../benchmarks/voice/sbom-transcribe-worker.json) and [dependency tree](../../benchmarks/voice/dependency-tree-transcribe-worker.txt). Notices: [`services/voice-transcribe/notices`](../../services/voice-transcribe/notices/). No CUDA, Python, cloud service, eSpeak/TTS, LLM, or Unsloth component is used or changed.

## GPL dependency check

```bash
cd apps/dictation
cargo tree --locked --edges normal,build --features native-audio | grep -Ei 'tinyasr|espeak|python'
```

The command produced no matches during this branch's verification. The test worker is GPL-free and enabled only by the `test-worker` feature. The speech worker contains no GPL code either.

## Notices

Direct Windows, Windows Core, CPAL, and Settings notices were copied verbatim into [`notices/`](notices/). Verify them with:

```bash
cd apps/dictation/notices
sha256sum --check SHA256SUMS
```
