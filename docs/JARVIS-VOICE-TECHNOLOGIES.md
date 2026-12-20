# Voice technology evaluation

Evaluation date: 2026-12-20. Authoritative requirements come from `JARVIS-HANDOFF-v3.md`: offline-first, Rust-first/native, no mandatory Python, English and French, CPU-first/AMD-compatible, low resident memory, Windows 11 target, Linux development, cancellation, and measured evidence.

**No candidate has completed local bilingual accuracy, latency, memory, Windows, or AMD GPU validation.** Numbers below are upstream claims, not LyfeOS measurements. “Unknown” is intentional.

## Candidate matrix

| Candidate | English / French evidence | Runtime and streaming | Footprint evidence | Platform and Rust fit | Licence / redistribution | Decision |
|---|---|---|---|---|---|---|
| **TinyASR** | Upstream reports FLEURS WER 7.8 English and 8.8 French; not independently reproduced | Dependency-free Rust INT4 Zipformer, streaming plus full-context pass, VAD/end-of-turn; CPU SIMD, no GPU required | Upstream claims ~30–38 MiB compressed models and ~40–46 MB loaded weights; excludes total process RAM | Upstream describes portable native/WASM; adapter compiled on Linux; Windows unverified | **GPL-3.0-or-later for code and models**; Silero VAD MIT; dataset attribution required | Optional prototype adapter implemented. Production distribution blocked pending copyleft and model review |
| **Sherpa-ONNX** | Streaming/offline multilingual checkpoints exist; exact English+French checkpoint WER and size must be selected and measured | Native ONNX Runtime; streaming ASR, VAD, keyword spotting and TTS; CPU/GPU depends on build | Unknown locally; model weights are not total RAM/VRAM | Official Rust API `2.0.4`; Windows/Linux archives; AMD provider unverified | Apache-2.0 project; each model/voice varies | Strong native challenger through process adapter. Avoid uncontrolled build-script downloads; pin local archives |
| **Moonshine** | Current streaming checkpoints must not be assumed bilingual; handoff found French evidence insufficient for ASR | Streaming candidates; exact checkpoint support varies | Unknown locally | Upstream describes Windows support; Rust integration depends on selected runtime | Current model terms must be checked per checkpoint; legacy terms differ | Do not select for bilingual default until French ASR is proven |
| **transcribe.cpp** | 16+ speech families; exact English/French model quality unknown | C/C++ ggml, batch/streaming is model-specific; Vulkan/CUDA/Metal | GGUF size and host/GPU duplication unknown locally | Official Rust bindings; potential AMD Vulkan path | MIT code; model licences vary | AMD challenger only after model-specific streaming and licence tests; not implemented |
| **Whisper.cpp** | Multilingual baseline available | Native batch/streaming variants | Well-known but not measured here | Mature native/Rust FFI options | Code/model terms require review | **Comparison baseline only, per owner decision. Not resurrected as primary ASR** |
| **Vox** | Backend-dependent | Rust pipeline, offline mode, barge-in and backend traits | Published Apple M1 figures are not Ryzen/Windows data | Optional engines/features can add heavy runtimes; loopback server is not authenticated | Feature-dependent; Piper/espeak-ng may add GPL obligations | Architecture reference only; no dependency imported |
| **Rustpotter** | User-trained references/models; bilingual accuracy depends on recordings | Native MFCC/DTW or small classifier, 16 kHz mono | Upstream tiny model example ~320 KB for 1950 ms; not total RAM | Rust crate compiled on Linux; docs.rs lists Windows targets; upstream latest tagged commit is from 2023 | Apache-2.0; trained voice data needs provenance | Optional adapter implemented. Maintenance, false-wake and idle-CPU gates remain |
| **openWakeWord** | Model/test-set dependent | ONNX inference; integration runtime must be selected | Unknown locally | Python-oriented examples would need a native binding to meet distribution constraint | Code and each model require separate review | Not implemented; challenger only with native runtime and licensed models |
| **Pocket TTS** | Upstream describes English and French | CPU streaming native Rust releases exist; exact Ryzen latency unknown | Upstream ~100M parameters; weights are not total RAM | Official native Windows/Linux releases are candidates; adapter compiled only for generic process execution | Exact code/model/voice terms must be pinned; voice cloning not required | Native executable challenger. **crates.io `pocket-tts 0.6.2` rejected by default** because its dependency graph includes MKL and download-capable packages |
| **Kokoro** | Exact French voice/checkpoint support must be verified | Native runtime depends on integration | Vox published ~400 MB loaded on Apple M1; not a LyfeOS measurement | Rust/native candidates exist; Windows/AMD unverified | Model and every voice asset need review | Fallback candidate only; not implemented |
| **Piper** | Many English/French voices, quality varies | Native CPU synthesis; streaming depends on integration | Voice-specific | Mature native executable options | `piper1-gpl` is GPL; voice licences vary | Possible process challenger after copyleft review; not default |

## Sources and evidence boundaries

- [TinyASR upstream](https://github.com/dkaraush/tinyasr), [crate API](https://docs.rs/tinyasr/0.1.0/tinyasr/), and [model repository](https://huggingface.co/TelegramMessenger/TinyASR). Crate archive records commit `fd0f28d69037f8910ae432377334c790bdc21016` and marks the package dirty; this requires source provenance review before redistribution.
- [Sherpa-ONNX](https://github.com/k2-fsa/sherpa-onnx) and [Rust API](https://docs.rs/sherpa-onnx/2.0.4/sherpa_onnx/). The API documentation states that its build script downloads a prebuilt archive when no local library/archive is supplied.
- [Moonshine](https://github.com/moonshine-ai/moonshine), [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp), and [Vox](https://github.com/mrtozner/vox) are candidate references from Handoff v3, not adopted source audits.
- [Rustpotter](https://github.com/GiviMAD/rustpotter) at commit `46bbc73223afe5fc7b90f30455046432fc3c9432` and [openWakeWord](https://github.com/dscripka/openWakeWord).
- [Pocket TTS](https://github.com/kyutai-labs/pocket-tts), [Kokoro](https://huggingface.co/hexgrad/Kokoro-82M), and [Piper](https://github.com/OHF-Voice/piper1-gpl).

## Initial prototype stack and production gates

1. **Pipeline:** custom modular Rust traits and workers; no Vox runtime dependency.
2. **ASR:** native-process adapter for a pinned Sherpa-ONNX or other audited executable; optional TinyASR in-process adapter for small-footprint experiments. No production default is declared.
3. **TTS:** native-process adapter for an audited Pocket TTS, Sherpa-ONNX, Kokoro, or Piper executable. No production default is declared.
4. **Wake word:** optional Rustpotter adapter; push-to-talk remains the reliable fallback.
5. **VAD:** deterministic energy VAD now; compare against Silero/ten-vad before production.
6. **Audio:** file input is tested; CPAL source requires a provisioned Linux build and physical Windows WASAPI validation.

Production selection requires the same licensed English/French corpus, noise and accent sets, pinned models, repetitions, cold/warm measurements, first-partial/first-audio and complete latency, process-tree private memory, CPU/GPU data, offline network-blocked tests, Windows builds, and licence approval. Benchmark numbers must not be inferred from parameter count or model file size.
