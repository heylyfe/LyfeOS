# Windows and Linux verification assessment

Assessment date: 2026-12-20. Target: Windows 11 x64 on Ryzen 5 9600X, Radeon RX 9060 XT 16 GB, 16 GB RAM. Development container: x86_64 Linux with only the `x86_64-unknown-linux-gnu` Rust target installed.

**No Windows build, cross-build, microphone test, playback test, AMD GPU test, or owner-hardware benchmark has been performed.**

## Component status

| Component | Linux | Windows | Evidence classification |
|---|---|---|---|
| WAV, resampling, bounded buffer | Tested | Not verified | Automated Linux tests |
| Energy VAD and segmentation | Tested | Not verified | Automated Linux tests |
| Contract and mock Core | Tested | Not verified | Automated JSON round-trip and pipeline tests |
| Segment/speech workers and cancellation | Tested | Not verified | Automated Linux tests, including deterministic interruption |
| Native-process ASR/TTS adapters | Executed with `/bin/echo` and `/bin/cp`, including running-child cancellation | Not verified | Mock-tested process integration only |
| TinyASR adapter | Compiled | Not verified | Static compilation; no model inference |
| Rustpotter adapter | Compiled | Not verified | Static compilation; no wake model |
| CPAL input/output | Build blocked by missing `pkg-config`/ALSA metadata | Not verified | Not compiled; source inspection only |
| Real English/French inference | Not measured | Not measured | Models/runtimes/corpus unavailable |
| AMD Radeon acceleration | Not measured | Not measured | No GPU collector or compatible runtime test |

## Windows-specific risks to test

- CPAL/WASAPI default format negotiation, device hotplug, exclusive-mode behavior, channel conversion, and output latency.
- Duplicate or changed device names. The current CPAL selector uses the device name as its ID; a stable Windows endpoint ID should replace it before production.
- Microphone permission, visible activity indication, default non-admin operation, and a physical stop control.
- Native executable path resolution, `.exe` handling, process-tree cancellation, output ACLs, and temporary WAV cleanup. Unix mode `0700` is not a Windows ACL test.
- Sherpa-ONNX DLL archive provenance, architecture, runtime redist, and DLL search order. The Rust crate build script can download archives; production builds must use a pinned, verified local archive/library instead.
- TinyASR SIMD dispatch on the Ryzen 5 9600X and any MSVC-specific build issues.
- Rustpotter’s old Candle dependency stack and the required `half = 2.4.1` pin under MSVC.
- French text/voice model coverage, accents, apostrophes, and voice asset redistribution terms.
- CPU-first behavior on AMD. No NVIDIA CUDA assumption is made. Vulkan/DirectML/ROCm support is provider- and build-specific and remains unverified.
- Actual process-tree private commit, working set, shared GPU memory, dedicated VRAM, idle CPU, and gaming impact. Linux RSS values in the current report do not satisfy these Windows acceptance measurements.

## Required Windows verification

Run on the owner’s Windows 11 machine after reviewing and approving dependencies and model storage:

```powershell
cd services/voice
cargo test --locked --all-targets --features tinyasr-provider,rustpotter-provider,native-audio
cargo run --locked --release --features native-audio --bin voice-demo -- --list-devices
cargo run --locked --release --features tinyasr-provider,rustpotter-provider,native-audio --bin voice-bench -- --config ../../benchmarks/voice/windows.config.json
```

The third command requires a real, licensed `windows.config.json`, corpus, models, and executables; none is included. Record build logs, exact runtime/model hashes, process-tree private bytes and working set, dedicated/shared GPU memory, cold/warm latency, offline network-blocked operation, and gaming frame-time comparisons. Do not mark the subsystem Windows-ready until those checks pass.
