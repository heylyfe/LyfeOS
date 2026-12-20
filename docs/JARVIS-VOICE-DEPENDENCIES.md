# Voice dependency, asset, and licence inventory

Date: 2026-12-20. `lyfe-voice` is marked `license = "UNLICENSED"` and `publish = false`; no LyfeOS redistribution licence is granted here. This is an engineering inventory, not legal advice or a completed source audit.

## Direct Rust dependencies

Versions are exact in `Cargo.toml` and resolved in `Cargo.lock`.

| Dependency | Version | Upstream revision recorded by crate archive | Declared licence | Use / verification |
|---|---:|---|---|---|
| `tinyasr` | 0.1.0 | `fd0f28d69037f8910ae432377334c790bdc21016` (archive marks dirty) | GPL-3.0-or-later | Optional real offline ASR; English/French inference executed on Linux; Windows compile-check only |
| `espeak-ng` | 0.3.0 | `6e8bc61b458da5ddfa9b55f13ab565a52d21b375` | GPL-3.0-or-later | Optional pure-Rust real offline TTS; English/French non-silent PCM executed on Linux |
| `espeak-ng-data-phonemes` | 0.3.0 | Same revision, `data-crates/espeak-ng-data-phonemes` | GPL-3.0-or-later | Compile-time phoneme/voice data enabled by `espeak-ng-provider` |
| `espeak-ng-data-dict-en` | 0.3.0 | Same revision, `data-crates/espeak-ng-data-dict-en` | GPL-3.0-or-later | Compile-time English dictionary data |
| `espeak-ng-data-dict-fr` | 0.3.0 | Same revision, `data-crates/espeak-ng-data-dict-fr` | GPL-3.0-or-later | Compile-time French dictionary data |
| `claxon` | 0.4.3 | No VCS metadata in archive | Apache-2.0 | Optional pure-Rust FLAC corpus decoding |
| `ogg` | 0.9.2 | `0cf8ede0bbade4e84e9fe4a738c8e7ec60f8cb96` | BSD-3-Clause | Optional Ogg container decoding |
| `opus-decoder` | 0.1.1 | `82fe31d5d8e5aa6b94f1fc2e306d39c69f27e6e8`, `crates/opus-decoder` | MIT OR Apache-2.0; ported libopus algorithms carry BSD notice | Optional pure-Rust Opus decoding; no libopus FFI used |
| `rustpotter` | 3.0.2 | `46bbc73223afe5fc7b90f30455046432fc3c9432` | Apache-2.0 | Optional wake-word adapter; compiled, no real wake model run |
| `half` | 2.4.1 | `b2c5209f437fbe189e7e1533b3919a596f4a8dc5` | MIT OR Apache-2.0 | Compatibility pin for Rustpotter/Candle/rand |
| `cpal` | 0.18.2 | `e1612d5d98152f8dc2a62e1b51ef7cbf4f7f26b7` | Apache-2.0 | Optional native audio; Linux and Windows targets compile-check; no physical device test |
| `hound` | 3.5.1 | `2cddb275183a6146c0dff2c758ff936d00147af1` | Apache-2.0 | WAV decode/encode; tested |
| `serde` | 1.0.230 | `0233d417233589e5429d6235cacdb93d738d543a` | MIT OR Apache-2.0 | Contract/config serialization |
| `serde_json` | 1.0.149 | `4f6dbfac79647d032b0997b5ab73022340c6dab7` | MIT OR Apache-2.0 | JSON events and benchmark reports |
| `sha2` | 0.10.9 | `82c36a428f8d6f05f3bfccdedb243e9d1f85359d` | MIT OR Apache-2.0 | Corpus/model SHA-256 |
| `tempfile` | 3.27.0 | Development dependency | MIT OR Apache-2.0 | Tests only; not a runtime dependency |

The resolved normal/build graph is in [dependency-tree.txt](../benchmarks/voice/dependency-tree.txt). The sanitized [sbom.json](../benchmarks/voice/sbom.json) records 169 packages across all features/targets, including development and target-specific packages; it is not a binary-specific distribution manifest. It contains no local manifest paths. `Cargo.lock` is committed and its SHA-256 is recorded in the SBOM.

Available direct-crate licence/notice texts and attribution READMEs are copied verbatim under [services/voice/notices](../services/voice/notices/README.md), with SHA-256 manifests. This is not a complete transitive notice set; missing eSpeak/Opus/Silero/model notices remain explicit blockers below.

Regenerate both inventories:

```bash
cd services/voice
../../benchmarks/voice/generate-inventory.sh
```

The script uses locked Cargo metadata and may fetch missing **locked crate archives** for target-specific metadata. It downloads no models, speech corpus, executables, or system packages.

## Why `half` is pinned

Rustpotter 3.0.2 uses Candle 0.2.2. Resolving half 2.7.1 produced trait errors in the old Candle/rand stack. The exact 2.4.1 pin allows the provider-feature tests and Windows compile checks to pass. This is a compatibility pin, not a security audit or endorsement of the old dependency stack.

## Explicit model and data downloads

No model, audio clip, executable, DLL, ONNX/TZF/RPW file, or WAV output is committed. `.gitignore` excludes these artifacts and Cargo `target/` storage.

Run the explicit asset fetcher only after approving its sources and licences:

```bash
cd services/voice
../../benchmarks/voice/fetch-assets.sh
```

It requires `curl`, `jq`, `gzip`, and `sha256sum`; stores files under ignored `target/voice-models` and `target/voice-corpus`; is idempotent; verifies compressed and decompressed model hashes plus clip hashes; and verifies `.partial` downloads before renaming them into place. TinyASR assets are pinned to upstream revision `27a9038d667b49350b529dfcadb45c210f98be75`.

| Asset | Bytes | SHA-256 | Declared terms / status |
|---|---:|---|---|
| TinyASR `en-ru-uk.tzf` | 38,257,705 | `78ab8bfdf294829dcc804ec9403283bb9ce4e69483ea59812c49ea5934b7ee69` | TinyASR upstream states GPL-3.0-or-later for code and models; English inference executed |
| TinyASR `fr-de.tzf` | 37,013,290 | `18d414e8063fc51930fde88790432d1072043f8a23962c494371471d3cdbb4dc` | Same; French inference executed |
| Silero VAD `silero_vad.onnx` | 2,204,103 | `f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31` | Upstream identifies MIT; used by TinyASR |
| eSpeak engine/data crate archives | 1,512,171 total | Individual hashes in `linux-real-speech.json` | Four compile-time crates, GPL-3.0-or-later; no separate model download or Python runtime |

The deduplicated TinyASR/VAD total is 77,475,098 bytes. Model file size is not total RAM/VRAM. eSpeak's reported byte total is the size of the four crate archives, not a measured resident-memory figure.

TinyASR's upstream README says models were trained primarily on YODAS v3 (CC BY 3.0) and refers to per-source attribution in the dataset card. Preserve that attribution and review every incorporated source before redistribution. Silero's MIT copyright/license notice must also be preserved.

## Real-speech evaluation clips

Both clips are external, ignored test assets licensed CC BY 4.0. They are not included in Git.

| Clip | Bytes | SHA-256 | Source and required attribution |
|---|---:|---|---|
| LibriSpeech English `6930-75918-0000` FLAC | 74,138 | `9ce35224156f071ab58eb7feb8a5ceae600f6f9f353da2a6cbf797b6b1ac8a23` | [openslr/librispeech_asr](https://huggingface.co/datasets/openslr/librispeech_asr), row `6930-75918-0000`; LibriSpeech, speaker 6930/chapter 75918, CC BY 4.0 |
| Multilingual LibriSpeech French `1406_1028_000000` Opus | 71,137 | `d23790461cd6c2d451c00385fc960db094ca0628754c56f991b507d2b63fcdc1` | [facebook/multilingual_librispeech](https://huggingface.co/datasets/facebook/multilingual_librispeech), French test row `1406_1028_000000`; MLS speaker 1406/chapter 1028, CC BY 4.0 |

When redistributing the clips or adaptations, retain creator/dataset attribution, source links, the [CC BY 4.0 licence](https://creativecommons.org/licenses/by/4.0/), and a change notice. Benchmark use decodes/resamples audio; the demo also segments it. The fetcher obtains temporary signed download URLs from the dataset API at run time; those URLs are not committed or printed. Sanitized metadata remains in ignored `target/` storage.

## Copyleft, notices, and redistribution blockers

- **TinyASR:** upstream explicitly states GPL-3.0-or-later for the library and model files and asks distributors to release application source. Distributing a combined application with this feature/models requires explicit copyleft approval, corresponding-source/source-offer analysis, licence texts, and model/dataset attribution. Optional compilation is not distribution approval.
- **eSpeak NG:** the pure-Rust implementation does not avoid GPL obligations. The engine and data crates declare GPL-3.0-or-later. Their inspected crate archives contain no standalone licence/notice files, so the exact upstream copyright, licence, eSpeak NG data, dictionary, and voice notices must be obtained and preserved before distribution. This is an open packaging blocker.
- **Opus:** `opus-decoder` declares MIT OR Apache-2.0, but its inspected archive omits the `LICENSE-MIT` and `LICENSE-APACHE` files referenced by its README. Its README states that it ports libopus algorithms, which are BSD-3-Clause licensed. Obtain and preserve both crate licence texts and the libopus `COPYING`/copyright notice before distribution.
- **Claxon/Ogg:** Apache-2.0 and BSD-3-Clause respectively; preserve their upstream licence/copyright notices and any transitive notices.
- **Silero VAD:** MIT; preserve its copyright and permission notice.
- **Rustpotter:** Apache-2.0 code does not determine the licence/provenance of user-trained wake models or reference recordings.
- **CC BY clips:** attribution and change notices are required; CC BY does not licence the models or code.

Before any distribution, preserve all upstream licence/notice files, generate a binary-specific SBOM, review transitive licences and build scripts, record exact model/voice hashes, and obtain explicit copyleft approval. Missing archive notices must be resolved rather than invented in this inventory.

## Other candidate assets

Sherpa-ONNX, Pocket TTS, Kokoro, Piper, openWakeWord, and Rustpotter models are not downloaded or committed. Their runtime, checkpoint, voice, dataset, and redistribution terms remain asset-specific review gates. Sherpa-ONNX build-script downloads must be replaced by pinned, verified local archives/libraries for production builds.

## Python and native runtime

The implemented TinyASR + eSpeak NG + FLAC/Opus path has no mandatory Python, FFmpeg, CUDA, or libopus FFI runtime dependency. It is CPU-first and offline after explicit asset installation. Native-process adapters can launch other programs, but pointing them at Python would violate the application requirement and is not an approved configuration. Windows packaging, ACLs, DLL/runtime provenance, and physical audio remain unverified.
