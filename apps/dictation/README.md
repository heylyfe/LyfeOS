# Dictation

Offline push-to-talk text insertion for a focused Windows 11 application. This is a native Rust prototype, not a verified production release.

**Nothing ran on Windows or with a real microphone for this branch.** Linux fake/process tests and an `x86_64-pc-windows-msvc` compile check passed. WASAPI capture, global hotkeys, the overlay, UI Automation providers, `SendInput`, French/English accuracy, elevated apps, screen readers, games/anti-cheat, and owner-hardware RAM/latency remain unverified. See the **UNRUN** [owner test](OWNER-TEST.md).

## Behavior

- Hold **Ctrl+Alt+D** by default, speak, then release. The overlay says `MIC ON` only after the first captured audio frame. Release closes the capture stream before transcription starts. **Esc** cancels capture, recognition, or pending insertion.
- `--language en` and `--language fr` select the recognition model explicitly. Restart with the other value to change language. There is no automatic language guess and no translation; a result tagged with the wrong language is rejected.
- Audio is buffered in RAM for at most 60 seconds, streamed to the existing TinyASR worker over stdio, and discarded. Transcripts are capped at 4,096 characters and are never logged or written. No WAV, clipboard, temporary transcript, or audio cache is created.
- One separate worker process is created per non-empty utterance and is gone before insertion returns. Only the selected language model plus VAD is loaded, not both languages. Idle time has no capture stream or speech model resident. The worker uses two CPU threads; CUDA, Vulkan, AMD offload, Python, cloud services, TTS, and LLMs are not used.
- The target must be an editable UI Automation Edit, Document, or ComboBox control that Windows does not report as a password field. An app that does not report password fields at all reads as `IsPassword=false`, because UI Automation returns that default ([GetCurrentPropertyValueEx](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationelement-getcurrentpropertyvalueex)), so do not dictate into such a field. Non-text, read-only, disabled, and reported password targets are refused before capture. The same element is revalidated before every Unicode batch; a focus change refuses insertion.
- Only Unicode text events are sent. Empty text, control characters, Enter, Tab, and line separators are rejected. No virtual-key shortcuts, Enter, clipboard, elevation, or message submission is implemented. Elevated targets may refuse `SendInput` through UIPI; the app does not bypass that boundary.

UI Automation coverage is necessarily provider-dependent: an app that does not expose the required editable/non-password properties is refused rather than guessed. As with other `SendInput` dictation tools, a focus change at the exact instant of a batch is a residual race; revalidation reduces but cannot prove elimination of that race on a physical desktop. Do not use the prototype in games or anti-cheat-protected apps until the owner tests them.

## Build and run

The app reuses `services/voice` and the separate `services/voice-tinyasr` worker. It does not modify JARVIS or Unsloth. Build the worker independently:

```bash
cd services/voice-tinyasr
cargo build --release --locked
```

The owner must explicitly obtain and license-review the pinned local models. This branch downloaded none. The existing fetcher is a large, network-first-time operation:

```bash
bash benchmarks/voice/fetch-assets.sh
```

Build Dictation with native audio:

```bash
cd apps/dictation
cargo build --release --locked --features native-audio
```

Run explicitly; no autostart, installer, service, registry write, or administrator step is added:

```bash
./target/release/dictation.exe \
  --enabled \
  --tinyasr-worker ../../services/voice-tinyasr/target/release/tinyasr-worker.exe \
  --tinyasr-model ../../target/voice-models/en-ru-uk.tzf \
  --tinyasr-french-model ../../target/voice-models/fr-de.tzf \
  --tinyasr-vad ../../target/voice-models/silero_vad.onnx \
  --language en \
  --hotkey Ctrl+Alt+D
```

Use `--language fr` for French and `--input-device ID` only when the default microphone is wrong. `--settings CONFIG.json` selects another existing LyfeOS settings file for conflict checks. Running without `--enabled` prints usage and starts nothing. Close the console or use Ctrl+C to quit; cleanup cancels capture and kills the worker tree.

The default does not reuse fixed LyfeOS shortcuts for Control Centre, Calculator, JARVIS, Notes, Screenshot, Clipboard, Launcher, or Search. Startup also checks configured Clipboard/Screenshot/JARVIS shortcuts, and Windows `RegisterHotKey` is the final authority for running apps. User-defined shortcuts in apps that are not running cannot be discovered by this prototype; choose a unique combination and check it on the owner PC.

## Verification

```bash
cd apps/dictation
cargo fmt --check
cargo test --locked --all-targets
cargo test --locked --features test-worker -- --test-threads=1
cargo clippy --locked --all-targets --features test-worker -- -D warnings
cargo check --locked --all-targets --target x86_64-pc-windows-msvc
cargo clippy --locked --all-targets --target x86_64-pc-windows-msvc -- -D warnings
cargo check --locked --all-targets --target x86_64-pc-windows-msvc --features native-audio,test-worker
cargo clippy --locked --all-targets --target x86_64-pc-windows-msvc --features native-audio,test-worker -- -D warnings
cargo tree --locked --edges normal,build --features native-audio | grep -Ei 'tinyasr|espeak|python'
```

Current branch evidence:

- 15 platform-neutral tests passed on Linux, covering hotkey conflicts, explicit en/fr routing, exact Unicode preservation, control-character rejection, bounded/downmixed PCM, release versus Escape, and fake ASR sessions.
- Two Linux cross-process tests passed with the GPL-free test worker: worker exit before return with no media files, and cancellation during worker startup.
- Strict Linux Clippy and strict Windows-target Clippy passed. Windows-target checks compile code and tests; they do not link or run a Windows desktop session.
- The dependency-tree GPL check produced no matches. Real TinyASR inference was not rerun because no local models were present.

Exact sources, versions, licences, model hashes, and notice limits: [THIRD_PARTY.md](THIRD_PARTY.md). Direct notices: [notices/](notices/).
