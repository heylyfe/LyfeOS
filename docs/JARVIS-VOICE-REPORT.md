# JARVIS voice milestone report

Date: 2026-12-20

- Voice branch: `vibe/jarvis-voice-ab58a0` (session branch convention).
- Voice draft PR: [heylyfe/LyfeOS#14](https://github.com/heylyfe/LyfeOS/pull/14).
- Core PR inspected read-only: [heylyfe/LyfeOS#13](https://github.com/heylyfe/LyfeOS/pull/13), head `bac868a597242255a6d55ce7b4e65b336a982395`.
- Repository: `heylyfe/LyfeOS`.

No work was done on `main`, no existing branch was overwritten, no force-push/merge was performed, and no Core implementation file was modified. Approved pinned models/clips and locked Cargo dependencies were downloaded during the follow-up; all models, clips and generated media remain in ignored `target/` storage, not Git. No system package was installed.

## Actual implementation

### Voice pipeline and providers

- Native Rust crate in `services/voice` with exact dependency versions and a committed lockfile.
- WAV I/O, optional pure-Rust FLAC/Ogg Opus decoding, PCM conversion, mono downmixing, streaming resampling and bounded buffering in `src/audio.rs`, `src/audio/codecs.rs` and `src/io.rs`. File input downmixes stereo before chunking, with a regression against interleaved-sample corruption.
- Energy VAD, pre-roll, segmentation, short-noise rejection and maximum-duration splitting in `src/vad.rs`.
- Object-safe ASR/TTS/wake/audio interfaces, continuous/push-to-talk/wake capture, structured events/errors, metrics and mock Core fallback.
- **Real ASR:** TinyASR 0.1.0 in `src/asr/tinyasr.rs`, with streaming and finished-recording modes, word timings, separate pinned English/French models, explicit `LanguageAsrRouter`, cooperative cancellation and visible language/empty-final errors. Local `auto` is rejected because no language-identification model is configured.
- **Real TTS:** eSpeak NG 0.3.0 pure-Rust provider in `src/tts/espeak.rs`, with compile-time English/French data, temporary local data extraction, 22,050 Hz mono non-silent PCM and cancellation checks. It is robotic/formant synthesis; no naturalness/intelligibility claim is made. The provider trait returns complete audio, not true first-audio streaming.
- Native-process ASR/TTS adapters with direct argument arrays, no implicit shell, timeout/cancellation, capped output and temporary cleanup. Process deadlines now produce a distinct `timeout` error.
- Rustpotter 3.0.2 wake adapter; compiled but not run with a real wake model.
- Bounded segment/speech queues now apply backpressure by blocking submitters. Partial and UI-only wake/segment events no longer go to the legacy Core adapter. Mock Core requests no longer self-interrupt.
- Optional CPAL 0.18.2 input/output with stable device IDs and name fallback. Windows MSVC compile checks pass; physical audio remains unverified.

### Canonical Core contract

`src/core_contract.rs` and `src/core_contract/{asr,tts}.rs` mirror PR #13's `JARVIS-VOICE-CONTRACT 1` structures and typed STT/TTS boundaries. Adapters provide session/frame validation, strict sequence increases, 16 kHz/mono conversion, VAD segmentation, final language validation, partial/final/cancel/error events, and sequenced mono 16 kHz i16 TTS chunks.

**PR #13's structural contract is canonical.** The previous voice `1.0.0` envelopes remain legacy UI/provider diagnostics, not a competing Core contract. Canonical languages are `unknown/en/fr`; local `auto` must be resolved or rejected. Final language is detected or explicitly configured language, never literal `auto`.

The [compatibility report](JARVIS-VOICE-COMPATIBILITY-pr13.md) inventories every structural difference and the [canonical API](JARVIS-VOICE-API-v1.md) defines the proposed boundary. Direct Core compilation, Core `CancelToken`/`CoreError` mapping, duplicate-final tracking, per-session Core callback serialization, concurrent cancellation/barge-in, authenticated IPC and physical stop remain open. Canonical TTS chunks complete synthesis; it is not incremental first-audio streaming.

### Reproducible evaluation and packaging

- `src/benchmark.rs` and `src/bin/voice-bench.rs` record configuration, hardware, model/audio hashes and sizes, per-trial latency/WER/exact match/RTF/resources, nearest-rank aggregates and machine-readable JSON.
- `benchmarks/voice/fetch-assets.sh` explicitly downloads and verifies pinned assets; existing assets can be reverified offline. Temporary signed URLs are not committed or printed.
- `benchmarks/voice/generate-inventory.sh` regenerates the dependency tree and sanitized 169-package SBOM without local manifest paths.
- Available direct-crate notices are preserved under `services/voice/notices/` with SHA-256 verification. Missing eSpeak/Opus/Silero/model notices remain distribution blockers.
- Real corpus/config manifests and measured Linux JSON are included; model weights, clips and generated WAV/JSONL demo outputs are not committed.

## Benchmark audit fixes

- Centralized `Duration`→millisecond conversion. A regression proves 294 ns = `0.000294 ms`; a delayed-ASR regression proves a 2 ms sleep reports at least 2 ms.
- Corrected JSON `_ms` labels and Unix-ms creation time; pinned nearest-rank p0/p50/p95/p100, clamping and even-sample behavior.
- First-partial latency now uses the first non-empty hypothesis.
- ASR/wake trials now record audio duration and RTF instead of leaving them null.
- Duplicate model paths are deduplicated; eSpeak reports its four embedded crate archives totaling 1,512,171 bytes.
- Real ASR/TTS results are clearly separated from fixed-transcript/tone self-tests and from file demos using mock Core/output.

## Verification executed

| Command / check | Final result |
|---|---|
| `cargo check --locked --all-targets` | Passed with default features |
| `cargo test --locked --lib` | **48 passed, 0 failed** |
| `cargo test --locked --all-targets --features tinyasr-provider,espeak-ng-provider,corpus-codecs,rustpotter-provider` | **52 passed, 0 failed** |
| `cargo check --locked --target x86_64-pc-windows-msvc --all-targets --features native-audio` | Passed, no warnings; compile-check only |
| Same Windows target/check with `native-audio,tinyasr-provider,espeak-ng-provider,corpus-codecs,rustpotter-provider` | Passed, no warnings; compile-check only |
| `cargo check --locked --all-targets --features native-audio` on Linux | **Blocked** in `alsa-sys 0.4.0`: `pkg-config` executable/ALSA metadata absent; voice CPAL code not compiled by this command |
| Real release `voice-bench --config real-speech.config.json --repetitions 5 --warmup 1` | Passed; 10 TinyASR + 10 eSpeak measured trials, 0 errors |
| Real release English file demo | Passed; 1/1 segment, real exact normalized transcript, one real eSpeak response, 0 errors/drops/cancellations |
| Real release French file demo | Passed; 4/4 segments, four real transcripts/responses, 0 errors/drops/cancellations |
| `benchmarks/voice/fetch-assets.sh` | Initial run verified all model hashes then Hugging Face returned 503 during clip metadata refresh. After adding offline repeat verification, rerun verified every pinned model/clip hash successfully without network |
| `benchmarks/voice/generate-inventory.sh` | Passed; 214-line dependency tree and 169-package sanitized SBOM |
| `bash -n benchmarks/voice/fetch-assets.sh benchmarks/voice/generate-inventory.sh` | Passed |
| `git diff --check` on authored files (verbatim upstream notices excluded) | Passed; copied notices retain upstream whitespace and are protected by SHA-256 verification |
| `sha256sum --check SHA256SUMS` in `services/voice/notices` | All 21 preserved files passed |
| `cargo fmt --all -- --check` | Not run: `rustfmt` component is not installed |
| `cargo clippy --version` | Not available: `cargo-clippy` component is not installed |

The real demo commands are reproducible in [services/voice/README.md](../services/voice/README.md). They used:

```bash
cargo run --locked --release \
  --features tinyasr-provider,espeak-ng-provider,corpus-codecs \
  --bin voice-demo -- \
  --input ../../target/voice-corpus/en-6930-75918-0000.flac \
  --language en --tinyasr-model ../../target/voice-models/en-ru-uk.tzf \
  --tinyasr-fr-model ../../target/voice-models/fr-de.tzf \
  --tinyasr-vad ../../target/voice-models/silero_vad.onnx \
  --tinyasr-finished --espeak-tts --threads 2 --beam 4 \
  --output ../../target/voice-corpus/en-e2e-response.wav \
  --events ../../target/voice-corpus/en-e2e-events.jsonl
```

The French run used the same options with `fr-1406_1028_000000.opus`, `--language fr`, and French output/event paths. Both demos used real TinyASR/eSpeak with **mock Core and MockAudioOutput**. Generated evidence remains in ignored `target/voice-corpus`.

## Measured results

Hardware for both JSON reports: Linux x86_64 container, 4 logical cores, Intel Xeon Platinum 8581C at 2.30 GHz, 6,359,326,720 bytes total memory, rustc 1.100.1; GPU collection disabled. This is not the owner's Ryzen/Radeon Windows PC. RSS is sampled process-tree RSS, not private commit, and shared-process values are not additive.

### Real speech — five measured repetitions plus one excluded warmup per clip

Full evidence: [linux-real-speech.json](../benchmarks/voice/results/linux-real-speech.json).

| Provider | Measured / errors | Wall p50 / p95 (ms) | Quality | Mean RTF | Max sampled RSS | Sampled CPU | Model/data bytes |
|---|---:|---:|---:|---:|---:|---:|---:|
| TinyASR explicit en/fr router, finished decoder | 10 / 0 | 107.163301 / 383.974774 | Mean WER 0.0111111; exact match 0.5 | 0.0259544 | 157,876,224 | 4,160 ms | 77,475,098 |
| eSpeak NG pure Rust | 10 / 0 | 317.742437 / 322.403431 | Not evaluated | 0.0699895 | 107,134,976 | 1,240 ms | 1,512,171 |

- English clip: 3,505 ms audio; wall p50/p95 103.049554/107.163301 ms; WER 0 on all five trials; exact match 5/5.
- French clip: 16,493 ms audio; wall p50/p95 372.541692/383.974774 ms; WER 0.0222222 on all five; exact match 0/5. The hypothesis substitutes “suis” for reference “fus.”
- These are two clean/read clips, not representative bilingual accuracy, noise/accent/technical-name performance, total application memory, Windows behavior or owner-hardware results. eSpeak measurements do not evaluate intelligibility or naturalness.

### Real-provider file demos

| Input | Segments started/completed | Errors / dropped / cancelled | Audio samples | Transcription total | Synthesis total | Mock output handling |
|---|---:|---:|---:|---:|---:|---:|
| English FLAC | 1 / 1 | 0 / 0 / 0 | 56,080 | 93,172 µs | 426,699 µs | 19 µs |
| French Opus | 4 / 4 | 0 / 0 / 0 | 263,896 | 367,153 µs | 1,576,908 µs | 90 µs |

`playback_total_us` is mock output handling, not physical playback. French energy-VAD segmentation produced four segments; this is not the same measurement as full-clip benchmark WER.

### Synthetic harness self-test

Full evidence: [linux-synthetic-self-test.json](../benchmarks/voice/results/linux-synthetic-self-test.json).

| Mock provider | Measured / errors | Wall p50 / p95 (ms) | First partial p50 / p95 (ms) | Mean RTF | Max sampled RSS |
|---|---:|---:|---:|---:|---:|
| ASR fixed transcript | 10 / 0 | 0.000206 / 0.001294 | 0.000149 / 0.000978 | 3.5825e-7 | 1,912,832 bytes |
| TTS tone | 10 / 0 | 0.073520 / 0.112217 | null | 0.0000886283 | 2,056,192 bytes |

Both reported 0 ms sampled CPU at host tick resolution. These are tiny fixed-string/tone operations, **not real speech benchmarks**. The earlier `0.000294 ms` value was 294 ns expressed in milliseconds, not 0.000294 seconds.

## Files changed

- Canonical contract: `services/voice/src/core_contract.rs`, `core_contract/asr.rs`, `core_contract/tts.rs`, `lib.rs`, `error.rs`.
- Real providers/language/process handling: `asr/mod.rs`, `asr/tinyasr.rs`, `asr/process.rs`, `tts.rs`, `tts/espeak.rs`.
- Audio/pipeline: `audio.rs`, new `audio/codecs.rs`, `io.rs`, `pipeline.rs`, `speech_queue.rs`, `core.rs`.
- Native audio/resources: `cpal_io.rs`, `resources.rs`.
- Benchmark/demos: `benchmark.rs`, `bin/voice-bench.rs`, `bin/voice-demo.rs`.
- Crate/package evidence: `services/voice/Cargo.toml`, `Cargo.lock`, `README.md`, `notices/`.
- Benchmark assets/evidence: `benchmarks/voice/README.md`, `example.config.json`, new `real-speech.config.json`, `real-speech.corpus.json`, `fetch-assets.sh`, `generate-inventory.sh`, `dependency-tree.txt`, `sbom.json`, regenerated synthetic JSON and new real-speech JSON.
- Documentation: `JARVIS-VOICE-API-v1.md`, new `JARVIS-VOICE-COMPATIBILITY-pr13.md`, `JARVIS-VOICE-DEPENDENCIES.md`, `JARVIS-VOICE-SECURITY.md`, `JARVIS-VOICE-TECHNOLOGIES.md`, `JARVIS-VOICE-WINDOWS.md`, and this report.

## Licensing and Windows status

TinyASR code/models and eSpeak NG code/data are GPL-3.0-or-later; distributed combined applications require explicit copyleft/source/notice review. eSpeak archives lack standalone notices. Opus Decoder omits referenced licence files and carries a libopus BSD statement. Silero is MIT; evaluation clips are CC BY 4.0. See [the dependency inventory](JARVIS-VOICE-DEPENDENCIES.md) and [preserved notices](../services/voice/notices/README.md). No distribution approval is claimed.

Windows evidence is **MSVC compile-check only**. No Windows link/run/test, WASAPI microphone/playback, AMD GPU or owner-hardware verification was performed. Linux CPAL remains build-blocked by missing ALSA/pkg-config metadata. See [the Windows assessment](JARVIS-VOICE-WINDOWS.md).

## Known limitations

- No direct Core build/acceptance, authenticated IPC, physical stop, duplicate-final tracker or real Core retention audit.
- Canonical cancellation is limited by `&mut self` and provider cooperation; actual concurrent barge-in/playback stop and confirmation cancellation remain open.
- No true incremental TTS/first-audio measurement; eSpeak naturalness/intelligibility was not evaluated.
- No real wake model, FAR/FRR, idle-CPU or physical microphone test.
- Two-clip real ASR evidence is not representative; GPU metrics were not collected.
- Whole-file audio decode has no duration cap; Opus is curated mono/stereo family-0 at 16 kHz with pre-skip but no final granule/multistream handling.
- No native Windows runtime or physical audio verification; Linux CPAL build is blocked.
- Native-process cancellation kills only the direct child; hard process-tree cancellation needs Windows Job Objects/process groups.
- GPL/missing notice/model attribution issues block distribution; the SBOM is not binary-specific or a vulnerability/licence audit.
- `rustfmt` and Clippy were unavailable; formatting and Clippy cleanliness are unverified.

## Next actions

1. Core owner reviews the canonical contract; build both crates together and map cancellation/errors, session ordering, duplicate finals and UI events.
2. Link and test on native Windows 11, then verify physical WASAPI capture/playback, stable device selection, permissions, owner-CPU inference and Radeon/system resources.
3. Expand the licensed English/French corpus across noise, accents and technical commands; benchmark streaming TinyASR and a real wake model with FAR/FRR.
4. Evaluate natural streaming TTS alternatives against eSpeak using licensed voices and true first-audio/cancellation measurements.
5. Resolve GPL/source obligations and missing upstream/asset notices; produce a binary-specific SBOM before distribution.
6. Add authenticated per-user IPC, a physical stop, concurrent barge-in, hard process-tree cancellation and resource-pressure model unloading.

Issue `#12` and production readiness are not claimed as completed by this voice milestone.
