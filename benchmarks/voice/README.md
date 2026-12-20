# Reproducible voice benchmark protocol

Schema: `1.0.0`. Harness: `services/voice/src/benchmark.rs` and `src/bin/voice-bench.rs`.

## Evidence rules

- Every reported trial is a local wall-clock measurement. Warmups are excluded; errors are reported separately.
- Upstream accuracy and performance claims are not copied into result files.
- Missing metrics remain `null`. No latency, RAM, VRAM, GPU utilization, WER, intelligibility, or naturalness value is estimated.
- The same corpus files, provider options, model hashes, and repetition counts must be used for comparisons.
- Synthetic tones and fixed mock transcripts validate the harness only; they are not real speech functionality.
- eSpeak-generated command audio measures synthetic engine round-trip intelligibility only, not independent or natural-speech accuracy.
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

Real English/French ASR and TTS measurement with explicit external assets and separate GPL workers:

```bash
cd services/voice-tinyasr
cargo build --locked --release
cd ../voice-espeak
cargo build --locked --release
cd ../voice
../../benchmarks/voice/fetch-assets.sh
cargo run --locked --release --features corpus-codecs --bin voice-bench -- \
  --config ../../benchmarks/voice/real-speech.config.json \
  --output ../../benchmarks/voice/results/linux-real-speech.json \
  --repetitions 5 --warmup 1
```

`fetch-assets.sh` downloads only the pinned models/clips documented in [the dependency inventory](../../docs/JARVIS-VOICE-DEPENDENCIES.md), verifies SHA-256 hashes and dataset row offsets/IDs, and stores them under ignored `target/`. Once present, repeat verification is offline. Initial clip acquisition uses the Hugging Face dataset API and temporary signed URLs; those URLs are not committed or printed. A 503 or hash mismatch is a failed fetch, not a benchmark result. The harness itself never downloads models, executables, or corpus assets.

Run another declarative evaluation only after replacing template paths and obtaining approved assets:

```bash
cargo run --locked --release --bin voice-bench -- \
  --config ../../benchmarks/voice/evaluation.config.json \
  --output ../../benchmarks/voice/results/windows-evaluation.json
```

Add only the permissive features needed by that configuration, such as `corpus-codecs` or `rustpotter-provider`. GPL providers are explicit worker executables, not `lyfe-voice` features. CLI overrides: `--repetitions`, `--warmup`, `--include-transcripts`, `--gpu-model`, and `--output`. `--output -` writes the full report to stdout. GPU model text is metadata only; it does not enable GPU collection.

## Corpus

- [real-speech.corpus.json](real-speech.corpus.json) is the actual eight-clip manifest used for the recorded real-provider run: four English and four French clips, multiple speakers, pinned row offsets, byte sizes, SHA-256 hashes, references, licences, and attribution. Audio remains external.
- [corpus.example.json](corpus.example.json) is a template, not an included corpus. Replace every audio path, reference, licence, source, and hash before another real run.

| Field | Requirement |
|---|---|
| `id` | Stable unique sample identifier |
| `language` | `en`, `fr`, or local `auto` for ASR; TTS requires `en` or `fr` |
| `audio` | WAV path, or FLAC/Ogg Opus with `corpus-codecs`; relative to the corpus file; decoded, mono-downmixed and resampled. Opus is limited to curated mono/stereo family-0 streams at 16 kHz, with pre-skip but no final granule/multistream handling; whole-file decode has no duration cap |
| `reference` | Ground-truth ASR transcript and TTS input text |
| `license`, `source_url` | Redistribution/provenance evidence; required before using real audio |
| `source_row`, `attribution`, `bytes` | Additional machine-readable provenance in the real manifest; the harness preserves the required source URL and actual hash/bytes in its report |
| `sha256` | Optional expected hash; mismatches are rejected. The actual hash is always computed and embedded |
| `accuracy_evaluable` | Set false for synthetic/no-reference material; prevents a misleading WER |
| `wake_word`, `expected_wake` | Optional wake label and whether that word should be detected |

Use identical audio assets across providers. A production corpus still needs clean/noisy English and French, more accents and speakers, technical names, interruptions, short commands, silence, and wake-negative speech. Eight small clean/read clips are a broader smoke test, not a representative accuracy corpus. Do not use private recordings without explicit approval.

## Configuration

See [example.config.json](example.config.json) and [real-speech.config.json](real-speech.config.json). The example remains a non-runnable template until its illustrative executables, arguments, models, and corpus are replaced.

- Paths for corpus, output, and model lists resolve relative to the config file.
- A bare executable name is searched on `PATH`; an executable containing a relative path resolves against the config directory.
- Argument strings are passed verbatim without a shell. ASR supports `{audio}`, `{language}`, `{output}`; TTS supports `{text}`, `{language}`, `{voice}`, `{output}`.
- Native providers require model entries so size and SHA-256 are recorded. Duplicate paths are counted once. `embedded_models` records pinned crate-contained data archives.
- Config providers are exactly `asr`, `tts`, `wake_word`, `mock_asr`, and Boolean `mock_tts`; unknown fields are rejected.
- The real ASR configuration records separate English/French models, `threads`, `beam`, `decode_mode: finished_recording`, explicit language routing, process isolation, and offline status.
- The real TTS configuration identifies real offline formant synthesis, bundled compile-time data, supported languages, separate process isolation, and the scope of its model-byte total.
- Optional `generate_audio` synthesizes every corpus `reference` to its declared WAV with a real `ProcessTtsProvider` before loading the corpus. It requires an explicit language and `.wav` path, creates only the configured output directories, and rejects a pinned SHA-256 mismatch. It does not download anything or add the generator to the measured TTS providers.

Each provider report embeds its configuration, model hashes/bytes, hardware, trials and aggregate. Recorded hardware includes OS/architecture, logical cores, CPU model, total memory, rustc version, GPU metadata and collection status.

## Metrics and units

### Duration and percentile audit

- All duration JSON fields ending in `_ms` are milliseconds. `duration_to_ms` uses `Duration::as_secs_f64() * 1000.0`; nanoseconds are not accidentally labelled as milliseconds or seconds.
- A regression pins 294 ns to `0.000294 ms`. A delayed-ASR regression sleeps for 2 ms and requires the reported value to be at least 2 ms, guarding against a further 1000× scaling error.
- `first_partial_ms` means the first **non-empty** hypothesis; empty callbacks are ignored.
- ASR and wake trials populate `audio_duration_ms` and `real_time_factor` when duration is nonzero.
- Aggregate p50/p95 uses nearest-rank percentiles over measured trials, including defined p0/p100, clamping and even-sample behavior. Regression tests pin the calculation and JSON aggregate labels.
- Report creation time is `created_at_unix_ms`, not seconds.

### ASR quality

`WER = (substitutions + deletions + insertions) / reference_words` using word-level Levenshtein distance. Normalization lowercases text, converts punctuation to spaces, preserves Unicode letters/accents, and preserves straight/typographic apostrophes. It does not normalize numbers, homophones, semantic intent, or compound word spacing. For example, reference `south east` versus hypothesis `southeast` can incur two word-level edits; inspect transcripts rather than treating WER as a semantic score. `exact_match_rate` compares normalized word sequences. Command/intent accuracy requires a separate labeled Core suite.

### Latency

- `wall_time_ms`: complete provider call. The real worker configuration includes native process startup, model loading, inference/synthesis, and temporary WAV handling.
- `first_partial_ms`: time to the first non-empty partial callback; `null` for non-streaming providers or when no partial was emitted.
- `real_time_factor = wall_time_ms / audio_duration_ms` for ASR and TTS. This is not a quality score.
- The recorded real TTS benchmark uses explicit one-shot workers and complete-output process adapters, so it does **not** report first-audio latency. Canonical `ProcessTextToSpeech` and the eSpeak worker now stream incremental chunks; a separate delayed-worker regression proves the first chunk is flushed at least 300 ms before a later chunk. That regression is not a natural-TTS or physical-playback latency benchmark.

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

Both reported 0 ms total sampled CPU at host tick resolution. These tiny mock operations are not model benchmarks. The earlier `0.000294 ms` value was a 294 ns operation expressed in milliseconds, not 0.000294 seconds; the unit regression makes that conversion explicit. Timing values vary between runs.

The recorded mock demo evidence is in [mock-demo-events.jsonl](results/mock-demo-events.jsonl) and [mock-demo-metrics.json](results/mock-demo-metrics.json). It is framework evidence only.

## Synthetic command round-trip — not independent accuracy evidence

[synthetic-commands.corpus.json](synthetic-commands.corpus.json) contains 20 original English and 20 original French short-command texts across open, search, memory, and cancel intents. Every sample is explicitly labelled synthetic and has a pinned SHA-256. The original texts and generated audio are marked CC0-1.0; the eSpeak NG engine/data and TinyASR code/models retain their separate GPL obligations. WAVs remain under ignored `target/voice-synthetic-commands`.

After building the two real workers and installing the pinned models as above, regenerate all 40 clips and run TinyASR with:

```bash
cd services/voice
cargo run --locked --release --bin voice-bench -- \
  --config ../../benchmarks/voice/synthetic-commands.config.json
../../benchmarks/voice/summarize-synthetic-commands.sh
```

The configuration uses default `en`/`fr` eSpeak voices, one measured trial and no warmup per command, then TinyASR finished-recording beam 4 with two threads and explicit language routing. Regeneration verifies every pinned hash; a different encoder/output hash is a failed reproducibility check, not a new result to mix into this report. The summary script requires `jq` and reads only the tracked corpus and raw JSON report.

**Result: the round trip is not operational enough to estimate command accuracy.** The raw provider report has 1 measured call and 39 errors, all 39 saying `provider produced an empty final transcript`. English has 1 measured/19 errors; French has 0 measured/20 errors. The only non-empty hypothesis is English `en-20`: reference `Stop speaking now.`, hypothesis `Stop speaking out...`, WER 0.333333 and no exact match. Spot checks with explicit `en-us`, `en-gb`, `fr-fr`, and `fr-be` voices also produced empty finals; those spot checks are not a full voice comparison.

For an explicitly labelled synthetic-intelligibility diagnostic only, [linux-synthetic-commands-summary.json](results/linux-synthetic-commands-summary.json) scores each specific empty-final error as an empty hypothesis: all reference words are deletions (WER 1) and exact match is false. The provider error remains stored on every trial. Other error types would remain unscored. Latency/resource aggregates in the raw report still include measured calls only.

| Synthetic eSpeak → TinyASR diagnostic | Clips | Provider measured / errors | Exact match | Mean WER |
|---|---:|---:|---:|---:|
| Overall | 40 | 1 / 39 | 0/40 (0) | 0.983333 |
| English | 20 | 1 / 19 | 0/20 (0) | 0.966667 |
| French | 20 | 0 / 20 | 0/20 (0) | 1.000000 |

The raw measured-only WER is 0.333333 but has a denominator of one and is not a meaningful accuracy estimate. These numbers contain no human speakers and do not measure independent recognition, natural speech, noise, accents, intent execution, wake words, Windows, or owner hardware. Do not compare them directly with the real-speech WER below.

## Current real-speech evidence

[linux-real-speech.json](results/linux-real-speech.json) was regenerated with eight pinned CC BY 4.0 clips and separate TinyASR/eSpeak workers. It uses five measured repetitions plus one excluded warmup per clip: 40 real ASR and 40 real TTS measured trials, zero errors. TinyASR uses separate pinned English/French models, explicit language routing and the finished-recording decoder. eSpeak NG produces real but robotic formant speech.

Hardware: Linux x86_64 container, 4 logical cores, Intel Xeon Platinum 8581C at 2.30 GHz, 6,359,326,720 bytes total memory, rustc 1.100.1. This is not the owner's Ryzen/Radeon Windows machine. GPU metrics were not collected.

| Provider | Measured / errors | Wall p50 / p95 (ms) | Quality | Mean RTF | Max sampled RSS (bytes) | Sampled CPU total (ms) | Model/data bytes |
|---|---:|---:|---:|---:|---:|---:|---:|
| TinyASR worker, explicit en/fr router | 40 / 0 | 560.225154 / 767.041587 | Mean WER 0.1177579; exact-match 0.375 | 0.1063088 | 153,071,616 | 26,350 | 77,475,098 |
| eSpeak NG worker | 40 / 0 | 600.459674 / 650.707977 | Not evaluated | 0.1905557 | 8,577,024 | 8,000 | 1,512,171 |

ASR by language:

| Language | Clips / measured trials | Mean WER | Exact-match rate |
|---|---:|---:|---:|
| English, four speakers | 4 / 20 | 0.0555556 | 0.75 |
| French, two speakers | 4 / 20 | 0.1799603 | 0 |

Per-clip ASR results (five measured trials per clip):

| Clip | Audio duration (ms) | Wall p50 / p95 (ms) | WER | Exact match |
|---|---:|---:|---:|---:|
| English `6930-75918-0000` | 3,505 | 450.089172 / 568.645661 | 0 | 5/5 |
| English `260-123288-0018` | 3,245 | 448.552933 / 450.244603 | 0.2222222 | 0/5 |
| English `8455-210777-0029` | 3,085 | 406.653636 / 409.265857 | 0 | 5/5 |
| English `1580-141083-0051` | 1,980 | 437.310141 / 468.317263 | 0 | 5/5 |
| French `1406_1028_000000` | 16,493 | 767.041587 / 827.315858 | 0.0222222 | 0/5 |
| French `1406_1028_000019` | 10,013 | 582.527772 / 634.193081 | 0.4 | 0/5 |
| French `296_1028_000005` | 10,533 | 612.119560 / 651.610628 | 0.0476190 | 0/5 |
| French `296_1028_000028` | 10,053 | 561.563496 / 625.585329 | 0.25 | 0/5 |

The English `260-123288-0018` hypothesis is `The raft bears on still to the southeast.`; compound spacing contributes to its word-level WER. French hypotheses include `suis` for reference `fus`, `suton` for `sultan`, and substantial proper-name/word errors on `1406_1028_000019` and `296_1028_000028`. These are observed limitations, not evidence of production French accuracy. The corpus remains small, clean/read speech with limited speaker and acoustic diversity. eSpeak trials measure synthesis latency/resources only; no listening, intelligibility, naturalness, or listener-preference test was performed.

### Real-provider file demos

The recorded demo runs used the same pinned assets with separate real TinyASR → mock Core echo → real eSpeak NG → `MockAudioOutput` WAV capture. They demonstrate real recognition and synthesis, not physical microphone/speaker operation or real Core integration.

| Input | Segments started/completed | Errors / dropped / cancelled | Audio samples | Transcription total | Synthesis total | Mock output handling |
|---|---:|---:|---:|---:|---:|---:|
| English FLAC | 1 / 1 | 0 / 0 / 0 | 56,080 | 432,244 µs | 489,485 µs | 21 µs |
| French Opus | 4 / 4 | 0 / 0 / 0 | 263,896 | 1,932,314 µs | 2,481,110 µs | 106 µs |

Demo `playback_total_us` measures mock output handling only. Commands are recorded in [services/voice/README.md](../../services/voice/README.md) and the milestone report; generated WAV/JSONL evidence remains in ignored `target/voice-corpus` rather than Git.

## French settings follow-up

The same eight clips and pinned models were used to screen finished beams 1/4/8/16 and streaming beam/`low_cpu`/`decode_rtf` variants. The strongest challenger, streaming beam 1 with `low_cpu=true`, was then compared against the default over five measured repetitions plus one warmup per clip:

| Metric | Default finished beam 4 | Streaming beam 1 challenger |
|---|---:|---:|
| French mean WER | 0.179960 | 0.167460 |
| French exact-match rate | 0 | 0 |
| French wall p50 / p95 | 614.777 / 849.076 ms | 1,664.638 / 2,717.066 ms |
| Overall sampled CPU, 40 trials | 26,260 ms | 71,140 ms |

The small WER movement leaves the main proper-name errors and exact-match rate unchanged while substantially increasing latency/CPU. **The default remains finished beam 4.** No alternate model was validated. See [the French accuracy investigation](../../docs/JARVIS-VOICE-FRENCH-ACCURACY.md), [before/after config](french-before-after.config.json), and [machine-readable results](results/french-before-after.json) for the complete evidence and screening configurations.

## Required production comparisons

Compare TinyASR, Sherpa-ONNX, Moonshine only if French ASR is proven, and transcribe.cpp; use Whisper.cpp strictly as a baseline. Compare Pocket TTS, Kokoro, Piper and eSpeak NG with licensed voices. Record cold/warm load, first partial/audio, complete latency, p50/p95, total process-tree private commit/working set, dedicated/shared GPU memory, CPU idle/active, model bytes, exact configurations, and offline network-blocked behavior. On Windows, add gaming FPS/frame-time tests and do not treat Linux RSS as satisfying the 1 GB private-commit target.
