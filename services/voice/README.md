# LyfeOS voice subsystem

Status: native Rust prototype, 2026-12-20. Real offline TinyASR ASR and eSpeak NG TTS run on Linux file audio in English and French. Physical microphone/speaker operation, Windows runtime, real wake-word accuracy, and direct JARVIS Core integration are not verified.

## Implemented

- WAV input/output, optional pure-Rust FLAC and Ogg Opus decoding, integer/float PCM conversion, mono downmixing, streaming resampling, and bounded buffering.
- Adjustable energy VAD with arbitrary chunk sizes, pre-roll, minimum speech duration, end padding, silence segmentation, short-noise rejection, and maximum-segment splitting.
- Object-safe ASR, TTS, wake-word, audio input/output, and Core interfaces.
- Canonical `JARVIS-VOICE-CONTRACT 1` types and STT/TTS adapters mirroring Core PR #13, plus separate legacy UI/provider diagnostics. See [the API](../../docs/JARVIS-VOICE-API-v1.md) and [compatibility report](../../docs/JARVIS-VOICE-COMPATIBILITY-pr13.md).
- Real offline TinyASR 0.1.0 ASR with streaming and finished-recording decode modes, word timings, explicit English/French model routing, cooperative cancellation, and visible empty-final/language errors. Automatic language identification is not configured; local `auto` is rejected rather than guessed.
- Real offline eSpeak NG 0.3.0 pure-Rust TTS with compile-time English/French data, 22,050 Hz mono PCM, non-silent output tests, and cancellation checks. The voice is robotic/formant; no naturalness or intelligibility claim is made. The provider trait returns complete audio, not true first-audio streaming.
- Native-process ASR/TTS adapters with argument templates, no implicit shell, timeouts, distinct timeout errors, cancellation, capped diagnostics, and temporary-file cleanup.
- Rustpotter wake-word adapter with buffered 16 kHz mono input. It compiles, but no real wake model or false-accept/reject measurement is included.
- Optional CPAL 0.18 device enumeration, stable device IDs with legacy name fallback, capture, format conversion, and playback source. Windows compile checking passes; no physical device has been tested.
- Continuous, push-to-talk, and wake-word capture gates; bounded segment/speech queues with backpressure; barge-in; structured errors; metrics; and text input.
- End-to-end file demonstration: compressed audio → VAD → real TinyASR → mock Core → real eSpeak NG → mock output/WAV capture.
- Reproducible ASR/TTS/wake-word benchmark harness with English/French corpus metadata, WER, exact match, latency percentiles, real-time factor, model/hardware configuration, and sampled CPU/RSS data.

Whole-file WAV/FLAC/Opus decoding buffers the entire recording and has no duration cap. Opus is limited to curated mono/stereo family-0 streams at 16 kHz, with pre-skip handling but no final granule trimming or multistream/chained-stream support. Use trusted bounded inputs, not arbitrary untrusted streams.

## Verification matrix

| Component | Linux evidence | Windows evidence | Current limitation |
|---|---|---|---|
| Audio conversion, VAD, queues, canonical/legacy contracts | 52 tests passed with all non-native provider features | Compile-checked; not run | Energy VAD is not a neural VAD; direct Core build is absent |
| TinyASR English/French ASR | Real inference on two pinned clips; 10/10 measured benchmark trials, zero errors; real file demos | `x86_64-pc-windows-msvc` compile-check only | Two clips are not representative accuracy; no Windows inference or owner-hardware measurement |
| eSpeak NG English/French TTS | Real non-silent PCM tests, 10/10 benchmark trials, and real file-demo synthesis | Compile-check only | Robotic voice; no listening test, physical playback, or Windows runtime test |
| End-to-end file demo | Real ASR/TTS with mock Core and `MockAudioOutput`; English 1 segment, French 4, zero errors/drops | Not run | Not a physical audio or real Core demonstration |
| Native-process ASR/TTS adapters | `/bin/echo` and `/bin/cp` integration tests, including running-child cancellation | Compile-check only | Process tests are not speech-model evidence; Windows process-tree cancellation is unimplemented |
| Rustpotter adapter | Compiled with crate 3.0.2 and `half = 2.4.1` | Compile-check only | No wake model, FAR/FRR, idle-CPU, or physical microphone test |
| CPAL microphone/playback | Native Linux build remains blocked by missing ALSA development metadata | `cargo check --target x86_64-pc-windows-msvc --all-targets` passed with native audio and with all provider features | Compile-only; WASAPI negotiation, permissions, hotplug, capture and playback unverified |
| Benchmark timing/units | Regression tests for ns→ms, delayed ASR, non-empty first partial, nearest-rank percentiles, JSON labels, RTF and model deduplication | Not run | Sampled Linux RSS is not Windows private commit; GPU not collected |
| `rustfmt` and Clippy | Components are not installed | Not tested | rustc warning checks and tests used instead |

## Build and test

```bash
cd services/voice
cargo check --locked --all-targets
cargo test --locked --all-targets \
  --features tinyasr-provider,espeak-ng-provider,corpus-codecs,rustpotter-provider
```

Windows compile-only checks used from the same directory:

```bash
cargo check --locked --target x86_64-pc-windows-msvc \
  --all-targets --features native-audio
cargo check --locked --target x86_64-pc-windows-msvc \
  --all-targets --features native-audio,tinyasr-provider,espeak-ng-provider,corpus-codecs,rustpotter-provider
```

These commands do not link a Windows application, run Windows tests, or verify WASAPI devices. `native-audio` on Linux additionally requires `pkg-config` and ALSA development metadata; no system package was installed.

## Demonstrations

Mock end-to-end demo; its warnings are intentional:

```bash
cargo run --locked --release --bin voice-demo -- \
  --language fr \
  --output /tmp/voice-demo.wav \
  --events /tmp/voice-events.jsonl
```

Real offline English file demo:

```bash
../../benchmarks/voice/fetch-assets.sh
cargo run --locked --release \
  --features tinyasr-provider,espeak-ng-provider,corpus-codecs \
  --bin voice-demo -- \
  --input ../../target/voice-corpus/en-6930-75918-0000.flac \
  --language en \
  --tinyasr-model ../../target/voice-models/en-ru-uk.tzf \
  --tinyasr-fr-model ../../target/voice-models/fr-de.tzf \
  --tinyasr-vad ../../target/voice-models/silero_vad.onnx \
  --tinyasr-finished --espeak-tts \
  --output ../../target/voice-corpus/en-e2e-response.wav \
  --events ../../target/voice-corpus/en-e2e-events.jsonl \
  --threads 2 --beam 4
```

For French, use `--input ../../target/voice-corpus/fr-1406_1028_000000.opus`, `--language fr`, and French output/event paths. The asset fetcher is an explicit network operation on first use; repeat hash verification is offline. Models and generated audio remain outside Git.

The real demo uses `MockCoreAdapter` and `MockAudioOutput`. It proves real ASR and TTS execution, not real Core actions or physical playback. Microphone mode is available only with `native-audio` and remains physically unverified.

Native process and TinyASR provider options are also available; run `voice-demo --help` for the exact CLI. Process argument examples are integration illustrations, not verified commands for a particular external release. The adapters do not download executables or models.

## Benchmark

```bash
cargo run --locked --release --bin voice-bench -- \
  --self-test \
  --output ../../benchmarks/voice/results/linux-synthetic-self-test.json \
  --repetitions 5 --warmup 1

cargo run --locked --release \
  --features tinyasr-provider,espeak-ng-provider,corpus-codecs \
  --bin voice-bench -- \
  --config ../../benchmarks/voice/real-speech.config.json \
  --output ../../benchmarks/voice/results/linux-real-speech.json \
  --repetitions 5 --warmup 1
```

See the [benchmark protocol and latest measurements](../../benchmarks/voice/README.md), [canonical Core API](../../docs/JARVIS-VOICE-API-v1.md), [technology evaluation](../../docs/JARVIS-VOICE-TECHNOLOGIES.md), [dependencies and licences](../../docs/JARVIS-VOICE-DEPENDENCIES.md), [security limitations](../../docs/JARVIS-VOICE-SECURITY.md), [Windows assessment](../../docs/JARVIS-VOICE-WINDOWS.md), and [milestone report](../../docs/JARVIS-VOICE-REPORT.md).

## Licensing and privacy

TinyASR code/models and eSpeak NG code/data are GPL-3.0-or-later. Enabling them in a distributed application has source/copyleft and notice implications; missing upstream archive notices are an open packaging blocker. Evaluation clips are CC BY 4.0. See the [dependency inventory](../../docs/JARVIS-VOICE-DEPENDENCIES.md) before distribution.

Raw audio is processed in memory and is not retained by default. WAV output occurs only at an explicit output path. Native-process temporary directories are removed after each request. The mock Core only echoes text; it exposes no shell, file, settings, or automation action. Real Core actions remain behind Core policy.
