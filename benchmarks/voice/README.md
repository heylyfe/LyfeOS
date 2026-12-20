# Reproducible voice benchmark protocol

Schema: `1.0.0`. Harness: `services/voice/src/benchmark.rs` and `src/bin/voice-bench.rs`.

## Evidence rules

- Every reported trial is a local wall-clock measurement. Warmups are excluded; errors are reported separately.
- Upstream accuracy and performance claims are not copied into result files.
- Missing metrics remain `null`. No latency, RAM, VRAM, GPU utilization, WER, intelligibility, or naturalness value is estimated.
- The same corpus files, provider options, model hashes, and repetition counts must be used for comparisons.
- Synthetic fixtures validate the harness only. Fixed transcripts and tones are not real speech functionality.
- Real-provider file demos may still use mock Core and mock audio output; those mocks are identified separately and are not physical device evidence.

## Quick start

Synthetic harness self-test:

```bash
cd services/voice
cargo run --locked --release --bin voice-bench -- \
  --self-test \
  --output ../../benchmarks/voice/results/linux-synthetic-self-test.json \
  --repetitions 5 --warmup 1
```

Real English/French ASR and TTS measurement (explicit external assets):

```bash
cd services/voice
../../benchmarks/voice/fetch-assets.sh
cargo run --locked --release \
  --features tinyasr-provider,espeak-ng-provider,corpus-codecs \
  --bin voice-bench -- \
  --config ../../benchmarks/voice/real-speech.config.json \
  --output ../../benchmarks/voice/results/linux-real-speech.json \
  --repetitions 5 --warmup 1
```

`fetch-assets.sh` downloads only the pinned models/clips documented in [the dependency inventory](../../docs/JARVIS-VOICE-DEPENDENCIES.md), verifies SHA-256 hashes, and stores them under ignored `target/`. Once present, repeat verification is offline. Initial clip acquisition uses the Hugging Face dataset API and temporary signed URLs; those URLs are not committed or printed. A 503 or hash mismatch is a failed fetch, not a benchmark result.

Run another declarative evaluation only after replacing template paths and obtaining approved assets:

```bash
cargo run --locked --release \
  --features tinyasr-provider,espeak-ng-provider,corpus-codecs,rustpotter-provider \
  --bin voice-bench -- \
  --config ../../benchmarks/voice/evaluation.config.json \
  --output ../../benchmarks/voice/results/windows-evaluation.json
```

CLI overrides: `--repetitions`, `--warmup`, `--include-transcripts`, `--gpu-model`, and `--output`. `--output -` writes the full report to stdout. GPU model text is metadata only; it does not enable GPU collection.

## Corpus

- [real-speech.corpus.json](real-speech.corpus.json) is the actual two-clip manifest used for the recorded real-provider run. Audio files remain external and hash-pinned.
- [corpus.example.json](corpus.example.json) is a template, not an included corpus. Replace every audio path, reference, licence, source, and hash before another real run.

| Field | Requirement |
|---|---|
| `id` | Stable unique sample identifier |
| `language` | `en`, `fr`, or local `auto` for ASR; TTS requires `en` or `fr` |
| `audio` | WAV path, or FLAC/Ogg Opus with `corpus-codecs`; relative to the corpus file; decoded, mono-downmixed and resampled. Opus is limited to curated mono/stereo family-0 streams at 16 kHz, with pre-skip but no final granule/multistream handling; whole-file decode has no duration cap |
| `reference` | Ground-truth ASR transcript and TTS input text |
| `license`, `source_url` | Redistribution/provenance evidence; required before using real audio |
| `sha256` | Optional expected hash; mismatches are rejected. The actual hash is always computed and embedded |
| `accuracy_evaluable` | Set false for synthetic/no-reference material; prevents a misleading WER |
| `wake_word`, `expected_wake` | Optional wake label and whether that word should be detected |

Use identical audio assets across providers. A production corpus needs clean/noisy English and French, accents, technical names, interruptions, short commands, silence, and wake-negative speech. Two read-speech clips are a smoke test, not a representative accuracy corpus. Do not use private recordings without explicit approval.

## Configuration

See [example.config.json](example.config.json) and [real-speech.config.json](real-speech.config.json). The example remains a non-runnable template until its illustrative executables, arguments, models, and corpus are replaced.

- Paths for corpus, output, and model lists resolve relative to the config file.
- A bare executable name is searched on `PATH`; an executable containing a relative path resolves against the config directory.
- Argument strings are passed verbatim. ASR supports `{audio}`, `{language}`, `{output}`; TTS supports `{text}`, `{language}`, `{voice}`, `{output}`.
- Native providers require model entries so size and SHA-256 are recorded. Duplicate paths are counted once.
- Provider arrays: `asr`, `tinyasr`, `tts`, `wake_word`, `mock_asr`, plus Boolean `espeak_tts` and `mock_tts`.
- TinyASR configuration records `threads`, `beam`, `decode_mode` (`streaming` or `finished_recording`), optional separate `french_model`, and `language_router` status.
- eSpeak configuration identifies real offline formant synthesis, bundled compile-time data, supported languages, and the scope of its model-byte total.
- The harness never downloads models, executables, or corpus assets itself.

Each provider report embeds its configuration, model hashes/bytes, hardware, trials and aggregate. Recorded hardware includes OS/architecture, logical cores, CPU model, total memory, rustc version, GPU metadata and collection status.

## Metrics and units

### Duration and percentile audit

- All duration JSON fields ending in `_ms` are milliseconds. `duration_to_ms` uses `Duration::as_secs_f64() * 1000.0`; nanoseconds are not accidentally labelled as milliseconds or seconds.
- A regression pins 294 ns to `0.000294 ms`. A delayed-ASR regression sleeps for 2 ms and requires the reported value to be at least 2 ms, guarding against a further 1000× scaling error.
- `first_partial_ms` means the first **non-empty** hypothesis; empty callbacks are ignored.
- ASR and wake trials populate `audio_duration_ms` and `real_time_factor` when duration is nonzero. ASR duration/RTF previously remained null and is now covered by the real report.
- Aggregate p50/p95 uses nearest-rank percentiles over measured trials, including defined p0/p100, clamping and even-sample behavior. Regression tests pin the calculation and JSON aggregate labels.
- Report creation time is `created_at_unix_ms`, not seconds.

### ASR quality

`WER = (substitutions + deletions + insertions) / reference_words` using word-level Levenshtein distance. Normalization lowercases text, converts punctuation to spaces, preserves Unicode letters/accents, and preserves straight/typographic apostrophes. It does not normalize numbers, homophones, or semantic intent. `exact_match_rate` compares normalized word sequences. Command/intent accuracy requires a separate labeled Core suite.

### Latency

- `wall_time_ms`: complete provider call, including native process startup and temporary WAV handling where applicable.
- `first_partial_ms`: time to the first non-empty partial callback; `null` for non-streaming providers or when no partial was emitted.
- `real_time_factor = wall_time_ms / audio_duration_ms` for ASR and TTS. This is not a quality score.
- True first-audio latency is unavailable from the current complete-output TTS trait and remains unreported. Canonical TTS chunking after complete synthesis is not first-audio streaming.

### Wake word

`false_accept_rate = false accepts / wake-negative measured trials`; `false_reject_rate = false rejects / wake-positive measured trials`. Detector scores are not calibrated probabilities. Report confidence intervals and per-speaker/noise breakdowns in a larger evaluation. No real wake model has been measured here.

### Resources

- External native providers: sampled RSS summed over the child and descendants, sampled CPU ticks, sample count, and scope `child-process-tree-sampled`.
- In-process providers: before/after current-process-tree RSS and CPU delta, plus lifetime process high-water mark, scope `current-process-tree-before-after`.
- RSS is not Windows private commit and excludes unrecorded allocations between samples. High-water marks can include earlier harness work. Values from providers in one process are not additive.
- CPU values are limited by host tick resolution; zero can mean “below resolution,” not literally no work.
- GPU utilization/memory are `null` with `gpu_collection: not_collected` unless an independent collector is added. Manual GPU model text is not a measurement.

## Current synthetic self-test evidence

[linux-synthetic-self-test.json](results/linux-synthetic-self-test.json) contains the actual release-mode self-test on the recorded Linux container: two deterministic synthetic fixtures labelled English/French, five measured repetitions per fixture, and one excluded warmup. It contains **no real ASR WER, TTS intelligibility, wake accuracy, Windows result, or owner-hardware measurement**.

| Mock provider | Measured / errors | Wall p50 / p95 (ms) | First partial p50 / p95 (ms) | Mean RTF | Max sampled RSS (bytes) |
|---|---:|---:|---:|---:|---:|
| ASR fixed transcript | 10 / 0 | 0.000206 / 0.001294 | 0.000149 / 0.000978 | 3.5825e-7 | 1,912,832 |
| TTS tone | 10 / 0 | 0.073520 / 0.112217 | null | 0.0000886283 | 2,056,192 |

Both reported 0 ms total sampled CPU at host tick resolution. These tiny mock operations are not model benchmarks. The earlier `0.000294 ms` value was a 294 ns operation expressed in milliseconds, not 0.000294 seconds; the unit regression now makes that conversion explicit. Timing values vary between runs.

The recorded mock demo evidence is in [mock-demo-events.jsonl](results/mock-demo-events.jsonl) and [mock-demo-metrics.json](results/mock-demo-metrics.json). It is framework evidence only.

## Current real-speech evidence

[linux-real-speech.json](results/linux-real-speech.json) was regenerated after the timing/model-report fixes. It uses one LibriSpeech English FLAC and one Multilingual LibriSpeech French Opus clip, both CC BY 4.0, with five measured repetitions plus one excluded warmup per clip. TinyASR uses separate pinned English/French models, explicit language routing and the finished-recording decoder. eSpeak NG produces real but robotic formant speech.

Hardware: Linux x86_64 container, 4 logical cores, Intel Xeon Platinum 8581C at 2.30 GHz, 6,359,326,720 bytes total memory, rustc 1.100.1. This is not the owner's Ryzen/Radeon Windows machine. GPU metrics were not collected.

| Provider | Measured / errors | Wall p50 / p95 (ms) | Quality | Mean RTF | Max sampled RSS (bytes) | Sampled CPU (ms) | Model/data bytes |
|---|---:|---:|---:|---:|---:|---:|---:|
| TinyASR language router | 10 / 0 | 107.163301 / 383.974774 | Mean WER 0.0111111; exact-match 0.5 | 0.0259544 | 157,876,224 | 4,160 | 77,475,098 |
| eSpeak NG pure Rust | 10 / 0 | 317.742437 / 322.403431 | Not evaluated | 0.0699895 | 107,134,976 | 1,240 | 1,512,171 |

Per-clip ASR results:

| Clip | Audio duration | Wall p50 / p95 (ms), five trials | WER | Exact match |
|---|---:|---:|---:|---:|
| English `6930-75918-0000` | 3,505 ms | 103.049554 / 107.163301 | 0 on all five | 5/5 |
| French `1406_1028_000000` | 16,493 ms | 372.541692 / 383.974774 | 0.0222222 on all five | 0/5 |

The French hypothesis substitutes “suis” for reference “fus” in this clip. This is one small clean/read-speech example and must not be generalized to French accuracy, noisy audio, accents, or technical commands. eSpeak trials measure synthesis latency/resources only; no listening, intelligibility, naturalness, or listener-preference test was performed.

### Real-provider file demos

The final demo runs used the same pinned assets with real TinyASR → mock Core echo → real eSpeak NG → `MockAudioOutput` WAV capture. They demonstrate real recognition and synthesis, not physical microphone/speaker operation or real Core integration.

| Input | Segments started/completed | Errors / dropped / cancelled | Audio samples | Transcription total | Synthesis total | Mock output handling |
|---|---:|---:|---:|---:|---:|---:|
| English FLAC | 1 / 1 | 0 / 0 / 0 | 56,080 | 93,172 µs | 426,699 µs | 19 µs |
| French Opus | 4 / 4 | 0 / 0 / 0 | 263,896 | 367,153 µs | 1,576,908 µs | 90 µs |

English produced the exact normalized reference transcript and one real synthesized response. French energy-VAD segmentation produced four real transcripts and four real synthesized responses. Demo `playback_total_us` measures mock output handling only. Commands are recorded in the milestone report; generated WAV/JSONL evidence remains in ignored `target/voice-corpus` rather than Git.

## Required production comparisons

Compare TinyASR, Sherpa-ONNX, Moonshine only if French ASR is proven, and transcribe.cpp; use Whisper.cpp strictly as a baseline. Compare Pocket TTS, Kokoro, Piper and eSpeak NG with licensed voices. Record cold/warm load, first partial/audio, complete latency, p50/p95, total process-tree private commit/working set, dedicated/shared GPU memory, CPU idle/active, model bytes, exact configurations, and offline network-blocked behavior. On Windows, add gaming FPS/frame-time tests and do not treat Linux RSS as satisfying the 1 GB private-commit target.
