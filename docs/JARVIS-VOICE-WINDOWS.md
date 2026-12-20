# Windows and Linux verification assessment

Assessment date: 2026-12-20. Target: Windows 11 x64 on Ryzen 5 9600X, Radeon RX 9060 XT 16 GB, 16 GB RAM. Development container: x86_64 Linux, rustc/cargo 1.100.1, with `x86_64-unknown-linux-gnu` and `x86_64-pc-windows-msvc` Rust targets installed.

**Windows MSVC compile checking passes. No Windows application was linked or run, no Windows test was executed, and no physical microphone, speaker, WASAPI, AMD GPU, or owner-hardware test was performed.** Linux real-provider inference is not Windows verification.

## Exact compile evidence

From `services/voice`, both commands completed successfully with no warnings on the final run:

```bash
cargo check --locked --target x86_64-pc-windows-msvc \
  --all-targets --features native-audio

cargo check --locked --target x86_64-pc-windows-msvc \
  --all-targets --features native-audio,tinyasr-provider,espeak-ng-provider,corpus-codecs,rustpotter-provider
```

Classification: **cross-compile-type checking only** (`cargo check`), not a linked Windows binary and not a runtime test.

The first CPAL 0.18.2 check exposed ten API errors in voice code. Fixes were:

- replaced removed `Device::name()` with stable `DeviceId` plus `DeviceDescription::name()`;
- changed sample-rate access from `sample_rate.0` to the CPAL 0.18 plain `u32`;
- passed `StreamConfig` by value to raw input/output stream builders;
- gated Linux-only resource imports with `#[cfg(target_os = "linux")]`;
- removed an unused playback-state field and feature-gated a demo import.

Device enumeration now reports a backend-qualified stable ID and display name. Selection accepts that ID first, then falls back to the display name for compatibility. Duplicate-name fallback remains ambiguous; production callers should persist and use the ID. CPAL describes IDs as stable across restarts/disconnections/reboots **where the backend supports it**, not as an unconditional hardware-independent guarantee.

The equivalent native Linux command was rerun and remains blocked before voice/CPAL code compilation:

```bash
cargo check --locked --all-targets --features native-audio
```

Result: `alsa-sys 0.4.0` build script failed because `pkg-config` could not be found while querying `alsa`. No ALSA/pkg-config system package was installed. Classification for Linux CPAL: **build blocked; not compiled or device-tested in this container**.

## Component status

| Component | Linux evidence | Windows evidence | Classification / limitation |
|---|---|---|---|
| WAV, FLAC/Opus decode, resampling, bounded buffer | Automated tests and real clips passed | All-target compile-check passed | Windows runtime not verified |
| Energy VAD and segmentation | Automated tests and real file demos passed | Compile-check only | Not a neural VAD; no Windows audio-device test |
| Canonical Core contract and adapters | 52 provider-feature tests passed, including canonical STT/TTS and stereo file input | Compile-check only | No direct build against Core on either OS |
| Segment/speech workers and cancellation | Automated Linux tests, including backpressure/interruption | Compile-check only | Concurrent canonical adapter cancellation and physical stop remain limited |
| Native-process ASR/TTS adapters | `/bin/echo` and `/bin/cp`, including running-child cancellation | Compile-check only | Mock process integration, not speech models or Windows process-tree cancellation |
| TinyASR adapter | Real English/French inference and two-clip measurements | MSVC compile-check only | No Windows inference, SIMD validation, or owner-CPU measurement |
| eSpeak NG adapter | Real English/French non-silent synthesis and measurements | MSVC compile-check only | No Windows synthesis/playback or listening test |
| Rustpotter adapter | Compiled; no real wake model inference | MSVC compile-check only | No wake accuracy or idle-CPU measurement |
| CPAL input/output | Build blocked by missing `pkg-config`/ALSA metadata | MSVC all-target compile-check passed | **No physical capture/playback evidence on either OS** |
| Real end-to-end file demo | Real TinyASR/eSpeak with mock Core/output passed | Not run | Not physical audio or real Core integration |
| AMD Radeon acceleration | Not measured | Not measured | No GPU collector or compatible runtime test |

## Windows-specific risks still to test

- WASAPI default format negotiation, raw stream callbacks, sample-format conversion, channel downmix/upmix, buffer latency, device hotplug and disconnect handling.
- Microphone permission, default non-admin operation, visible activity indication, physical stop, and output device selection by stable ID.
- Actual linking with MSVC and the complete dependency graph; `cargo check` does not prove linker success.
- TinyASR SIMD dispatch on Ryzen 5 9600X, French/English inference, cold/warm latency and resident memory under MSVC.
- eSpeak NG data extraction paths, non-ASCII Windows profile paths, temporary-file ACLs, voice loading, synthesis and playback.
- Rustpotter's old Candle dependency stack and the `half = 2.4.1` compatibility pin under MSVC; real wake-model behavior remains untested.
- FLAC/Ogg Opus decoding and path handling on Windows; pure-Rust compilation is not a codec conformance test on Windows.
- Native executable `.exe` resolution, process-tree cancellation, output ACLs and temporary cleanup. Unix mode `0700` is not a Windows ACL test; Windows Job Objects/process groups remain required for hard process-tree cancellation.
- CPU-first behavior on AMD. No NVIDIA CUDA assumption is made. Vulkan/DirectML/ROCm support is provider- and build-specific and remains unverified.
- Process-tree private commit, working set, shared GPU memory, dedicated VRAM, idle CPU and gaming impact. Linux RSS values do not satisfy these Windows acceptance measurements.
- GPL licence/notice packaging for TinyASR and eSpeak NG, libopus notices for the Opus decoder, model/voice redistribution rights, and a binary-specific SBOM.

## Required native Windows verification

Run on the owner's Windows 11 machine after reviewing/approving dependencies, model storage, microphone consent and licences. Use the MSVC Rust toolchain and a physical input/output device.

```powershell
cd services/voice
cargo test --locked --all-targets --features native-audio,tinyasr-provider,espeak-ng-provider,corpus-codecs,rustpotter-provider
cargo run --locked --release --features native-audio --bin voice-demo -- --list-devices
```

Then run a real microphone→ASR→mock Core→eSpeak→speaker smoke test with approved local asset paths:

```powershell
$EnglishModel = "C:\lyfeos-assets\en-ru-uk.tzf"
$VadModel = "C:\lyfeos-assets\silero_vad.onnx"
cargo run --locked --release --features native-audio,tinyasr-provider,espeak-ng-provider,corpus-codecs --bin voice-demo -- `
  --microphone --playback --language en `
  --tinyasr-model $EnglishModel --tinyasr-vad $VadModel --tinyasr-finished `
  --espeak-tts --threads 2 --beam 4
```

Repeat with the approved French model and `--language fr`. The demo's Enter key stops that demo process only; it is not a global physical stop hotkey. `--list-devices` must be used to record stable IDs, but the current demo captures/plays default devices; trait-level custom device selection still needs an end-to-end CLI/application test.

For benchmarks, create a Windows-specific config from `real-speech.config.json`, change its output name/notes and use approved Windows asset paths. Do not relabel the recorded Linux result as Windows evidence.

Record build/link logs, exact runtime/model hashes, physical device IDs, permission results, cold/warm latency, process-tree private bytes and working set, dedicated/shared GPU memory, offline network-blocked operation, and gaming frame-time comparisons. Do not mark microphone, playback, or the subsystem Windows-ready until those checks pass.
