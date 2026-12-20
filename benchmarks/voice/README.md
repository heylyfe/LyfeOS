# Reproducible voice benchmark protocol

Schema: `1.0.0`. Harness: `services/voice/src/benchmark.rs` and `src/bin/voice-bench.rs`.

## Evidence rules

- Every reported trial is a local wall-clock measurement. Warmups are excluded; errors are reported separately.
- Upstream accuracy and performance claims are not copied into result files.
- Missing metrics remain `null`. No latency, RAM, VRAM, GPU utilization, WER, or intelligibility value is estimated.
- The same corpus files, provider options, model hashes, and repetition counts must be used for comparisons.
- Synthetic self-test fixtures validate the harness only. They are not speech and cannot measure recognition or voice quality.

## Quick start

```bash
cd services/voice
cargo run --locked --release --bin voice-bench -- \
  --self-test \
  --output ../../benchmarks/voice/results/linux-synthetic-self-test.json \
  --repetitions 5 --warmup 1
```

Run a declarative evaluation after replacing the template paths and obtaining approved assets:

```bash
cargo run --locked --release \
  --features tinyasr-provider,rustpotter-provider \
  --bin voice-bench -- \
  --config ../../benchmarks/voice/evaluation.config.json \
  --output ../../benchmarks/voice/results/windows-evaluation.json
```

CLI overrides: `--repetitions`, `--warmup`, `--include-transcripts`, `--gpu-model`, and `--output`. `--output -` writes the full report to stdout. GPU model text is metadata only; it does not enable GPU collection.

## Corpus

See [corpus.example.json](corpus.example.json). It is a **template**, not an included corpus. Replace every audio path, reference, licence, source, and hash before a real run.

| Field | Requirement |
|---|---|
| `id` | Stable unique sample identifier |
| `language` | `en`, `fr`, or `auto` for ASR; TTS requires `en` or `fr` |
| `audio` | WAV path, relative to the corpus file; PCM integer/float and mono/stereo are decoded, then resampled |
| `reference` | Ground-truth ASR transcript and TTS input text |
| `license`, `source_url` | Redistribution/provenance evidence; required by project policy before using real audio |
| `sha256` | Optional expected hash; mismatches are rejected. The actual hash is always computed and embedded in the report |
| `accuracy_evaluable` | Set false for synthetic/no-reference material; prevents a misleading WER |
| `wake_word`, `expected_wake` | Optional wake label and whether that word should be detected |

Use identical WAV assets across providers. Include clean and noisy English/French speech, accents, technical names, interruptions, short commands, silence, and wake-negative speech. Keep speaker consent and redistribution rights documented. Do not use private recordings without explicit approval. No licensed speech samples are included in this branch.

## Configuration

See [example.config.json](example.config.json). It is also a **non-runnable template** until its illustrative executables, arguments, models, and corpus are replaced.

- Paths for corpus, output, and model lists resolve relative to the config file.
- A bare executable name is searched on `PATH`; an executable containing a relative path resolves against the config directory.
- Argument strings are passed verbatim. ASR supports `{audio}`, `{language}`, `{output}`; TTS supports `{text}`, `{language}`, `{voice}`, `{output}`.
- Native providers require at least one entry in `models` so size and SHA-256 are recorded.
- Provider arrays: `asr`, `tinyasr`, `tts`, `wake_word`, `mock_asr`, plus Boolean `mock_tts`.
- The harness never downloads models, executables, or corpus assets.

## Metrics

### ASR quality

`WER = (substitutions + deletions + insertions) / reference_words` using word-level Levenshtein distance. Normalization lowercases text, converts punctuation to spaces, preserves Unicode letters/accents, and preserves straight/typographic apostrophes. It does not normalize numbers, homophones, or semantic intent. `exact_match_rate` compares the normalized word sequences. Command/intent accuracy requires a separate labeled Core suite.

### Latency

- `wall_time_ms`: complete provider call, including native process startup and temporary WAV handling where applicable.
- `first_partial_ms`: time to the first partial callback; `null` for non-streaming providers.
- Aggregate p50/p95 uses nearest-rank percentiles over measured trials.
- TTS `real_time_factor = synthesis_wall_ms / audio_duration_ms`. This is not a quality score.
- True first-audio latency is not available from the current complete-WAV TTS trait and remains unreported.

### Wake word

`false_accept_rate = false accepts / wake-negative measured trials`; `false_reject_rate = false rejects / wake-positive measured trials`. Detector scores are not calibrated probabilities. Report confidence intervals and per-speaker/noise breakdowns in a larger evaluation; the current small-trial aggregate is insufficient for production claims.

### Resources

- External native providers: sampled RSS summed over the child and descendants, sampled CPU ticks, sample count, and scope `child-process-tree-sampled`.
- In-process providers: before/after current-process-tree RSS and CPU delta, plus lifetime process high-water mark, scope `current-process-tree-before-after`.
- RSS is not Windows private commit and excludes unrecorded allocations between samples. High-water marks can include earlier harness work.
- CPU values are limited by host tick resolution; zero can mean “below resolution,” not literally no work.
- GPU utilization/memory are `null` with `gpu_collection: not_collected` unless an independent collector is added. Manual GPU model text is not a measurement.

## Current measured result

[linux-synthetic-self-test.json](results/linux-synthetic-self-test.json) contains the actual release-mode self-test on the recorded Linux container. It includes two deterministic synthetic fixtures labelled English and French, five measured repetitions per fixture, and one excluded warmup. It contains **no real ASR WER, TTS intelligibility, wake-word accuracy, Windows result, or owner-hardware measurement**.

| Mock provider | Measured / errors | Wall p50 / p95 (ms) | First partial p50 / p95 (ms) | Mean RTF | Max sampled RSS (bytes) |
|---|---:|---:|---:|---:|---:|
| ASR fixed transcript | 10 / 0 | 0.000294 / 0.001013 | 0.000234 / 0.000755 | null | 1,888,256 |
| TTS tone | 10 / 0 | 0.079803 / 0.116546 | null | 0.00009101 | 2,142,208 |

Both providers reported 0 ms total sampled CPU at host tick resolution. These tiny mock operations are not model benchmarks. A second consecutive run produced the same corpus SHA-256 (`54f4282e5b1b5343574cd8e2a5b255e74c2506e5763af29c11ea8ea1d6c5e764`) and identical per-audio hashes, with normal timing variance.

The recorded mock demo evidence is in [mock-demo-events.jsonl](results/mock-demo-events.jsonl) and [mock-demo-metrics.json](results/mock-demo-metrics.json). Its eight events cover capture, VAD segment start, partial/final mock transcription, synthesis, playback, and shutdown.

## Required production comparisons

Compare TinyASR, Sherpa-ONNX, Moonshine only if French ASR is proven, transcribe.cpp, and Whisper.cpp strictly as a baseline. Compare Pocket TTS, Kokoro, and Piper with licensed voices. Record cold/warm load, first partial/audio, complete latency, p50/p95, total process-tree private commit/working set, dedicated/shared GPU memory, CPU idle/active, model bytes, exact configurations, and offline network-blocked behavior. On Windows, add gaming FPS/frame-time tests and do not treat Linux RSS as satisfying the 1 GB private-commit target.
