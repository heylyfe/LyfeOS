# LyfeOS voice subsystem

Status: native Rust prototype, 2026-12-20. This branch implements the voice pipeline and provider interfaces. It does not include model weights, a validated bilingual model stack, or a Windows-ready audio backend.

## Implemented

- WAV input/output, integer and float PCM decoding, mono downmixing, streaming linear resampling, and bounded audio buffering.
- Adjustable energy VAD with arbitrary chunk sizes, pre-roll, minimum speech duration, end padding, silence segmentation, short-noise rejection, and maximum-segment splitting.
- Object-safe ASR, TTS, wake-word, audio input/output, and Core adapter interfaces.
- Streaming TinyASR session adapter with partial/final transcripts, word timings, language selection, and cooperative cancellation.
- Native-process ASR and TTS adapters with argument templates, no implicit shell, timeouts, cancellation, capped diagnostics, and temporary-file cleanup.
- Rustpotter wake-word adapter with buffered 16 kHz mono input.
- Optional CPAL device enumeration, capture, format conversion, and playback source. This backend has not compiled in the current container; see the verification matrix below.
- Continuous, push-to-talk, and wake-word capture gates; bounded segment and speech queues; barge-in; structured errors; metrics; text input; and a deterministic mock Core adapter.
- End-to-end file demonstration: audio → VAD → ASR → Core contract → TTS → output.
- Reproducible ASR/TTS/wake-word benchmark harness with English/French corpus metadata, WER, exact match, latency percentiles, real-time factor, wake error rates, model hashes, and sampled CPU/RSS data.

## Verification matrix

| Component | Linux evidence | Windows evidence | Current limitation |
|---|---|---|---|
| Audio conversion, VAD, queues, contract, mock pipeline | 28 tests passed with provider features | Not tested | Energy VAD is not a neural VAD |
| End-to-end demo | Release demo produced 8 ordered JSON events and requested WAV output | Not tested | Demo ASR/TTS/Core are mocks unless explicitly replaced |
| Native-process ASR/TTS adapters | Executed against `/bin/echo` and `/bin/cp`; running-child cancellation, WAV output, resource and argument tests passed | Not tested | No Sherpa/Pocket/model executable was available for inference testing |
| TinyASR adapter | Compiled with crate `0.1.0` | Not tested | No model files; no transcription or memory measurement |
| Rustpotter adapter | Compiled with crate `3.0.2` and `half = 2.4.1` | Not tested | No wake model; no false-accept/reject measurement |
| CPAL microphone/playback | Build stopped in `alsa-sys`: `pkg-config` and ALSA metadata are absent | Not tested or cross-compiled | Source only; no device verification |
| Real English/French ASR and TTS | Not measured | Not measured | Requires approved models, licensed corpus, and native runtimes |
| `rustfmt` and Clippy | Components are not installed | Not tested | rustc warning checks and tests used instead |

## Build and test

```bash
cd services/voice
cargo check --locked --all-targets
cargo test --locked --all-targets --features tinyasr-provider,rustpotter-provider
```

`native-audio` additionally requires the platform audio development environment. On Linux this includes `pkg-config` and ALSA development metadata. No system package was installed during this task.

## Demonstrations

Mock end-to-end demo; the warnings are intentional:

```bash
cargo run --release --bin voice-demo -- \
  --language fr \
  --output /tmp/voice-demo.wav \
  --events /tmp/voice-events.jsonl
```

Text through the same Core/TTS contract:

```bash
cargo run --release --bin voice-demo -- \
  --text 'Ouvrir l’explorateur' --language fr
```

Native process ASR example; arguments must match the audited executable:

```bash
cargo run --release --bin voice-demo -- \
  --input /path/to/sample.wav --language en \
  --asr-executable /path/to/sherpa-onnx-offline \
  --asr-arg '--tokens=/path/to/tokens.txt' \
  --asr-arg '--model=/path/to/model.onnx' \
  --asr-arg '{audio}' \
  --tts-executable /path/to/pocket-tts \
  --tts-arg 'generate' \
  --tts-arg '--text={text}' \
  --tts-arg '--language={language}' \
  --tts-arg '--voice={voice}' \
  --tts-arg '--output={output}'
```

TinyASR requires both model files and the feature at compile time:

```bash
cargo run --release --features tinyasr-provider --bin voice-demo -- \
  --input /path/to/sample.wav --language fr \
  --tinyasr-model /path/to/fr.tzf \
  --tinyasr-vad /path/to/silero_vad.onnx \
  --tts-executable /path/to/native-tts \
  --tts-arg '{text}' --tts-arg '{output}'
```

The process argument examples are integration illustrations, not verified commands for a particular release. Check the exact pinned executable’s help and model card before use. The adapter does not download executables or models.

## Benchmark

```bash
cargo run --release --bin voice-bench -- \
  --self-test \
  --output ../../benchmarks/voice/results/linux-synthetic-self-test.json \
  --repetitions 5 --warmup 1

cargo run --release --features tinyasr-provider,rustpotter-provider \
  --bin voice-bench -- --config ../../benchmarks/voice/example.config.json
```

See [benchmark protocol](../../benchmarks/voice/README.md), [Core API contract](../../docs/JARVIS-VOICE-API-v1.md), [technology evaluation](../../docs/JARVIS-VOICE-TECHNOLOGIES.md), [dependencies and licences](../../docs/JARVIS-VOICE-DEPENDENCIES.md), [security limitations](../../docs/JARVIS-VOICE-SECURITY.md), and [Windows assessment](../../docs/JARVIS-VOICE-WINDOWS.md).

## Privacy and scope

Raw audio is processed in memory and is not retained by default. WAV output occurs only at an explicit output path. Native-process temporary directories are removed after each request. The mock Core only echoes text; it exposes no shell, file, settings, or automation action. Real Core actions remain behind the Core policy broker.
