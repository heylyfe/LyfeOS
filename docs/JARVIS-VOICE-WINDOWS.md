# Windows and Linux verification assessment

Assessment date: 2026-12-20. Target: Windows 11 x64 on Ryzen 5 9600X, Radeon RX 9060 XT 16 GB, 16 GB RAM. Development container: x86_64 Linux, rustc/cargo 1.100.1, with `x86_64-unknown-linux-gnu` and `x86_64-pc-windows-msvc` Rust targets installed.

**Windows MSVC compile checking passes for the default crate, its permissive native/codec/wake features, and both separate GPL workers. No Windows application was linked or run, no Windows test was executed, and no physical microphone, speaker, WASAPI, AMD GPU, or owner-hardware test was performed.** The owner is away from her Windows PC; the checklist below is deliberately marked **UNRUN**. Linux real-provider inference is not Windows verification.

## Exact compile evidence

From `services/voice`, these commands completed successfully:

```bash
cargo check --locked --target x86_64-pc-windows-msvc --all-targets
cargo check --locked --target x86_64-pc-windows-msvc --all-targets \
  --features native-audio,corpus-codecs,rustpotter-provider
```

From each of `services/voice-tinyasr` and `services/voice-espeak`:

```bash
cargo check --locked --target x86_64-pc-windows-msvc --all-targets
```

Classification: **cross-compile-type checking only** (`cargo check`), not a linked Windows binary and not a runtime test. The default crate's normal/build dependency tree contains no TinyASR/eSpeak packages. CI must not enable optional audio/ASR/TTS features or download models.

The 11 process integration tests, including worker → child → grandchild cleanup cases, also compile for MSVC. They passed on Linux using dedicated process groups. Windows uses kill-on-close Job Objects, but no Windows test was executed and nested-job/runtime behavior remains unverified.

Earlier CPAL 0.18.2 checking exposed API errors in voice code. Fixes included stable `DeviceId`/`DeviceDescription` names, plain `u32` sample rates, `StreamConfig` by value, Linux-only resource import gates, and removal of an unused playback field. Device enumeration reports a backend-qualified stable ID and display name. Selection accepts the ID first, then display name; duplicate-name fallback remains ambiguous. CPAL describes IDs as stable across restarts/disconnections/reboots only where the backend supports it.

The equivalent native Linux command remains blocked before voice/CPAL code compilation:

```bash
cargo check --locked --all-targets --features native-audio
```

Result: `alsa-sys 0.4.0` build script failed because `pkg-config`/ALSA metadata was unavailable. No ALSA/pkg-config system package was installed. Classification for Linux CPAL: **build blocked; not compiled or device-tested in this container**.

## Component status

| Component | Linux evidence | Windows evidence | Classification / limitation |
|---|---|---|---|
| WAV, FLAC/Opus decode, resampling, bounded buffer | Automated tests and eight real clips passed | All-target compile-check passed | Windows runtime not verified |
| Energy VAD and segmentation | Automated tests and real file demos passed | Compile-check only | Energy VAD, not a standalone neural VAD; no device test |
| Canonical contract and JSONL process transport | 51 default library tests + 11 process integration tests passed | Compile-check only | No direct build against Core on either OS |
| Error/cancellation/incremental TTS | Cross-process `busy`, `timeout`, active/external `cancelled`, early-chunk, and descendant-tree regressions passed | Compile-check only | Linux process groups passed; Windows Job Objects and physical playback cancellation are unverified |
| TinyASR worker | Real English/French inference; 40 measured trials over four clips per language, zero errors | MSVC compile-check only | No Windows inference, SIMD validation, or owner-CPU measurement |
| eSpeak NG worker | Real non-silent English/French synthesis; 40 measured trials and canonical streaming test passed | MSVC compile-check only | Robotic voice; no Windows synthesis/playback/listening test |
| Rustpotter adapter | Compiled; no real wake model inference | MSVC compile-check only | No wake accuracy or idle-CPU measurement |
| CPAL input/output | Build blocked by missing `pkg-config`/ALSA metadata | MSVC all-target compile-check passed | **No physical capture/playback evidence on either OS** |
| Real end-to-end file demo | Separate real TinyASR/eSpeak workers with mock Core/output passed | Not run | Not physical audio or real Core integration |
| AMD Radeon acceleration | Not measured | Not measured | No GPU collector or compatible runtime test |

## Windows-specific risks still to test

- Actual MSVC linking and the complete dependency graph; `cargo check` does not prove linker success.
- WASAPI default-format negotiation, raw stream callbacks, sample-format conversion, channel conversion, buffer latency, hotplug/disconnect, and device selection.
- Microphone permission, default non-admin operation, visible activity indication, physical stop, and output device selection by stable ID.
- TinyASR SIMD dispatch on Ryzen 5 9600X, English/French inference, cold/warm latency, and resident memory under MSVC.
- eSpeak NG data extraction paths, non-ASCII Windows profile paths, temporary-file ACLs, voice loading, incremental synthesis, and playback.
- Rustpotter's old Candle dependency stack and `half = 2.4.1` pin under MSVC; real wake-model behavior remains untested.
- FLAC/Ogg Opus decoding and path handling on Windows; pure-Rust compilation is not codec conformance evidence.
- Native `.exe` resolution, output ACLs, and temporary cleanup. Unix mode `0700` is not a Windows ACL test. Job Object assignment, nested-job restrictions, kill-on-close behavior, linking, and descendant termination require native Windows runtime tests.
- CPU-first behavior on AMD. No NVIDIA CUDA assumption is made. Vulkan/DirectML/ROCm support is provider/build-specific and unverified.
- Process-tree private commit, working set, shared GPU memory, dedicated VRAM, idle CPU, and gaming impact. Linux RSS values do not satisfy these Windows measurements.
- GPL worker/model packaging and missing upstream notices, libopus notices, model/voice redistribution rights, and binary-specific SBOMs.

## Owner's native Windows checklist — UNRUN

Run later on the owner's Windows 11 machine after reviewing/approving dependencies, model storage, microphone consent, and licences. Use PowerShell with the stable MSVC Rust toolchain, a physical input/output device, and the repository root as the current directory. These commands build and test locally; they do not merge or push anything.

### 1. Native default build and test suite (no hardware or model downloads)

```powershell
$Repo = (Get-Location).Path
$Assets = "C:\lyfeos-assets"

Set-Location "$Repo\services\voice"
cargo build --locked --all-targets
cargo test --locked
cargo build --locked --release --features native-audio --bin voice-demo

Set-Location "$Repo\services\voice-tinyasr"
cargo build --locked --release
cargo test --locked

Set-Location "$Repo\services\voice-espeak"
cargo build --locked --release
cargo test --locked
```

Expected: each Cargo command exits with code 0; every default voice test suite reports `test result: ok`, including all 11 process integration tests and their six descendant-tree cases; the TinyASR real-asset integration test remains `ignored` unless explicit test assets are supplied; the eSpeak worker's bundled-data test may run without a model download. No audio device is opened by the default voice tests. Any failure must be recorded rather than relabelled as a pass.

### 2. Verify the explicitly installed models

Place the already approved files `en-ru-uk.tzf`, `fr-de.tzf`, and `silero_vad.onnx` in `C:\lyfeos-assets`. This checklist does not download them.

```powershell
Get-FileHash "$Assets\en-ru-uk.tzf" -Algorithm SHA256
Get-FileHash "$Assets\fr-de.tzf" -Algorithm SHA256
Get-FileHash "$Assets\silero_vad.onnx" -Algorithm SHA256
```

Expected hashes, respectively:

```text
78ab8bfdf294829dcc804ec9403283bb9ce4e69483ea59812c49ea5934b7ee69
18d414e8063fc51930fde88790432d1072043f8a23962c494371471d3cdbb4dc
f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31
```

Stop if a file is missing or a hash differs. Do not substitute an unverified model.

### 3. Enumerate the physical WASAPI devices

```powershell
$Demo = "$Repo\services\voice\target\release\voice-demo.exe"
$TinyAsr = "$Repo\services\voice-tinyasr\target\release\tinyasr-worker.exe"
$ESpeak = "$Repo\services\voice-espeak\target\release\espeak-ng-worker.exe"

& $Demo --list-devices
```

Expected: `Inputs: [...]` and `Outputs: [...]` JSON arrays containing the physical microphone and speaker, with `id`, `name`, and backend descriptions; exit code 0. Record the exact IDs. The current demo uses default devices; this enumeration does not prove end-to-end custom-ID selection.

### 4. Physical speaker check with real eSpeak NG synthesis

```powershell
& $Demo --text "This is a LyfeOS voice test." --language en `
  --espeak-worker $ESpeak --playback
```

Expected: the default physical speaker audibly plays a robotic English voice saying the test sentence; structured synthesis/playback events are printed; the final metrics JSON reports `"errors":0`; exit code 0. No microphone or ASR model is used in this step. If no audio is heard, record the selected output ID, Windows permission/state, and error output; do not mark playback as passing.

### 5. Physical microphone → VAD → real ASR → mock Core → real TTS → speaker

```powershell
& $Demo --microphone --playback --language en `
  --tinyasr-worker $TinyAsr `
  --tinyasr-model "$Assets\en-ru-uk.tzf" `
  --tinyasr-fr-model "$Assets\fr-de.tzf" `
  --tinyasr-vad "$Assets\silero_vad.onnx" `
  --tinyasr-finished --espeak-worker $ESpeak `
  --threads 2 --beam 4
```

Expected: `Microphone active; press Enter to stop.` appears. Speak one short English sentence, pause, and verify that (1) a final transcript event contains the spoken words, (2) the mock Core echo is audibly synthesized on the default speaker, and (3) no error event appears. Press Enter to stop. Final metrics should show at least one started/completed segment and `"errors":0` and `"dropped_segments":0`; `cancelled` may increment when Enter intentionally stops capture, so record it separately from a provider failure. This is a mock-Core smoke test, not real action execution.

Repeat with `--language fr`, a short French sentence, and the same explicit French model routing. Expected: a French final transcript and audible robotic French echo. Record actual transcripts and errors; recognition accuracy is not assumed.

The Enter key stops only this demo process; it is not a global physical stop hotkey. A successful run still does not verify wake-word accuracy, concurrent barge-in, hard process-tree cancellation, or production device selection.

### 6. Record the result

Save the complete PowerShell transcript, Windows/build versions, device IDs, model hashes, physical permissions, cold/warm latency, process-tree private bytes/working set, dedicated/shared GPU memory, offline network-blocked behavior, and gaming frame-time comparison. Do not mark microphone, playback, or the subsystem Windows-ready until these checks pass. Do not relabel the recorded Linux JSON as Windows evidence.
