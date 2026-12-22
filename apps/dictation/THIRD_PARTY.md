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

Dictation starts the existing worker by explicit path. It does not link, download, or modify it.

| Component | Exact version / revision | Upstream URL | Declared licence | Boundary and obligations |
|---|---|---|---|---|
| `voice-tinyasr-worker` / `tinyasr-worker` | 0.1.0 | [worker source](https://github.com/heylyfe/LyfeOS/tree/aa63dd8e5e19d9f6f21550a8b1f7ca4efd2b0d25/services/voice-tinyasr) | GPL-3.0-or-later | Separate OS process, one per utterance. Process separation does not remove copyleft/source/notice obligations. |
| `tinyasr` crate | 0.1.0; archive revision `fd0f28d69037f8910ae432377334c790bdc21016` (archive marks dirty) | [dkaraush/tinyasr](https://github.com/dkaraush/tinyasr/tree/fd0f28d69037f8910ae432377334c790bdc21016) | GPL-3.0-or-later | Worker-only offline ASR. Existing GPL and upstream README notices are in [`services/voice/notices`](../../services/voice/notices/). |
| English `en-ru-uk.tzf` | TinyASR models revision `27a9038d667b49350b529dfcadb45c210f98be75`; SHA-256 `78ab8bfdf294829dcc804ec9403283bb9ce4e69483ea59812c49ea5934b7ee69` | [pinned models](https://github.com/dkaraush/tinyasr/tree/27a9038d667b49350b529dfcadb45c210f98be75/models) | GPL-3.0-or-later per upstream | Owner-supplied local file; not committed or downloaded by this branch. Model/dataset attribution and copyleft review remain distribution gates. |
| French `fr-de.tzf` | Same revision; SHA-256 `18d414e8063fc51930fde88790432d1072043f8a23962c494371471d3cdbb4dc` | [pinned models](https://github.com/dkaraush/tinyasr/tree/27a9038d667b49350b529dfcadb45c210f98be75/models) | GPL-3.0-or-later per upstream | Same obligations. Explicit `fr` routing never invokes translation. |
| `silero_vad.onnx` | Same TinyASR asset revision; SHA-256 `f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31` | [TinyASR models](https://github.com/dkaraush/tinyasr/tree/27a9038d667b49350b529dfcadb45c210f98be75/models) and [Silero VAD](https://github.com/snakers4/silero-vad) | MIT per upstream inventory | Worker-only VAD. Preserve Silero copyright/permission and model/dataset notices before distribution. |

The worker loads only the selected language model plus VAD, uses two CPU threads, and uses finished-recording decode. No CUDA, Vulkan, AMD offload, Python, cloud service, eSpeak/TTS, LLM, or Unsloth component is used or changed. Model files are read from owner-supplied paths; runtime network access is not implemented.

## GPL dependency check

```bash
cd apps/dictation
cargo tree --locked --edges normal,build --features native-audio | grep -Ei 'tinyasr|espeak|python'
```

The command produced no matches during this branch's verification. The test worker is GPL-free and enabled only by the `test-worker` feature. Distributing the app together with the GPL worker/models still requires the copyleft and missing-notice review recorded in [`docs/JARVIS-VOICE-DEPENDENCIES.md`](../../docs/JARVIS-VOICE-DEPENDENCIES.md).

## Notices

Direct Windows, Windows Core, CPAL, and Settings notices were copied verbatim into [`notices/`](notices/). Verify them with:

```bash
cd apps/dictation/notices
sha256sum --check SHA256SUMS
```
