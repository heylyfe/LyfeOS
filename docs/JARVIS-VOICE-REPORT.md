# JARVIS voice milestone report

Date: 2026-12-20

Working branch: `vibe/jarvis-voice-ab58a0` (session branch convention)

Repository: `heylyfe/LyfeOS`

No work was done on `main`, no existing branch was overwritten, and no Core implementation file was modified. No model downloads, system package installations, force-pushes, or merges were performed.

## Actual implementation

- Native Rust crate in `services/voice` with locked dependencies.
- Audio WAV I/O, mono downmixing, streaming resampling, and bounded buffering in `src/audio.rs`.
- Energy VAD, pre-roll, segmentation, short-noise rejection, and maximum-duration splitting in `src/vad.rs`.
- Versioned JSON contract and language/error metadata in `src/contract.rs` and `src/error.rs`.
- ASR trait, fixed-transcript mock, native-process adapter, and optional streaming TinyASR adapter in `src/asr/`.
- TTS trait, explicit tone mock, and native-process adapter in `src/tts.rs`.
- Wake-word trait, disabled/energy mocks, and optional Rustpotter adapter in `src/wake_word.rs`.
- File/mock audio interfaces in `src/io.rs`; optional CPAL source in `src/cpal_io.rs`.
- Direct native-process execution, timeout/cancellation, capped output, and temporary cleanup in `src/process.rs`.
- Sampled process-tree CPU/RSS collection in `src/resources.rs`.
- Bounded speech queue, generation-based interruption, and output events in `src/speech_queue.rs`.
- Continuous/push-to-talk/wake-word capture, processing worker, text input, mock Core interface, and end-to-end orchestration in `src/pipeline.rs` and `src/core.rs`.
- `voice-demo` and `voice-bench` executables in `src/bin/`.
- Reproducible ASR/TTS/wake-word evaluation in `src/benchmark.rs`, corpus/config templates, dependency inventory, and measured JSON results in `benchmarks/voice/`.

Approximately 6,469 lines of Rust source are included, plus tests, documentation, lockfile, and JSON evidence.

## Verification executed

| Command / check | Result |
|---|---|
| `cargo check --locked --all-targets` | Passed with default features |
| `cargo test --locked --all-targets --features tinyasr-provider,rustpotter-provider` | **28 passed, 0 failed** |
| `cargo check --lib --features native-audio` | Blocked in `alsa-sys`: `pkg-config` executable and ALSA development metadata are absent; our CPAL code was not compiled |
| `cargo fmt --all -- --check` | Not run: `rustfmt` component is not installed |
| `cargo clippy --all-targets --features tinyasr-provider,rustpotter-provider -- -D warnings` | Not run: `cargo-clippy` component is not installed |
| Release `voice-demo --language fr` | Passed; 8 ordered events, one completed segment, zero errors, requested WAV output; ASR/TTS/Core were mocks |
| Release `voice-bench --self-test --repetitions 5 --warmup 1` | Passed; 20 measured trials, 0 errors; repeated run produced identical corpus/audio hashes |
| `cargo tree --locked --all-features --edges normal,build --prefix none` | Generated 199-line dependency inventory |

The process tests execute `/bin/echo` and `/bin/cp`, not a speech model. They verify process argument handling, final transcript wrapping, native WAV input to the TTS adapter, resource capture, and cancellation of a running child. TinyASR and Rustpotter adapters compile, but no model inference was run.

## Measured self-test results

Full evidence: `benchmarks/voice/results/linux-synthetic-self-test.json`.

| Mock provider | Measured / errors | Wall p50 / p95 | First partial p50 / p95 | Mean RTF | Max sampled RSS |
|---|---:|---:|---:|---:|---:|
| ASR fixed transcript | 10 / 0 | 0.000294 / 0.001013 ms | 0.000234 / 0.000755 ms | null | 1,888,256 bytes |
| TTS tone | 10 / 0 | 0.079803 / 0.116546 ms | null | 0.00009101 | 2,142,208 bytes |

Both reported 0 ms sampled CPU at 100 Hz tick resolution. These are tiny mock operations on an Intel Xeon Linux container, **not ASR/TTS model benchmarks and not measurements on the owner’s Ryzen/Radeon PC**. GPU data was not collected. RSS is sampled process-tree RSS, not private commit.

The repeated self-test produced corpus SHA-256 `54f4282e5b1b5343574cd8e2a5b255e74c2506e5763af29c11ea8ea1d6c5e764` and identical audio hashes. Demo evidence is in `benchmarks/voice/results/mock-demo-events.jsonl` and `mock-demo-metrics.json`.

## Core integration status

`docs/JARVIS-VOICE-API-v1.md` defines the proposed stable `1.0.0` contract: input/output envelopes, transcription and language fields, nullable confidence, word timings, TTS requests, output events, errors, cancellation, threading, and versioning.

At the audit, remote refs and open PRs contained no `Jarvis` branch or Core implementation. The voice branch therefore uses `MockCoreAdapter`, which only echoes English/French text and performs no action. Real Core integration and owner/Core acceptance remain pending. Issue `#12` is not claimed as completed or closed by this voice-only milestone.

## Known limitations

- No real bilingual ASR/TTS inference, WER, voice intelligibility, wake-word accuracy, or owner-hardware resource measurement.
- No licensed English/French speech corpus or model weights included; self-test audio is synthetic tone.
- CPAL microphone/playback source is uncompiled and no physical audio device was tested.
- Windows is not built, cross-compiled, or tested. AMD GPU acceleration is untested.
- Energy VAD can false-trigger on non-speech; neural VAD/end-of-turn comparison is pending.
- TinyASR is GPL-3.0-or-later; production distribution requires explicit copyleft/model review. Rustpotter has an old dependency stack and requires the recorded `half` pin.
- Native-process cancellation kills only the direct child; hard process-tree cancellation needs Windows Job Objects/process groups.
- No global physical stop hotkey, visible microphone indicator, authenticated Core IPC, adaptive model residency, or gaming resource manager.
- `rustfmt` and Clippy were unavailable; formatting and Clippy cleanliness are unverified.

## Next actions

1. Owner and Core agent review `JARVIS-VOICE-API-v1.md`; implement `CoreAdapter` without forking the voice contract.
2. Approve exact model/corpus storage, provenance, and licences; then run real English/French inference and wake tests.
3. Provision the approved Linux ALSA build environment and physical Windows 11 target; compile CPAL and test WASAPI capture/playback/hotplug.
4. Run pinned Sherpa-ONNX/TinyASR and Pocket TTS/Kokoro/Piper comparisons using `benchmarks/voice/README.md`; keep Whisper.cpp as baseline only.
5. Add neural VAD, true streaming TTS/first-audio measurement, independent model workers, hard cancellation, resource-pressure unloading, and authenticated Core IPC.
6. Run offline, memory/VRAM, idle CPU, Windows gaming, accessibility, and physical stop verification before calling the subsystem production-ready.
