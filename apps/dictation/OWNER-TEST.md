# Test Dictation on the Windows PC

**Everything here is UNRUN.** Nothing has been tried on Windows, the Ryzen, the Radeon or in a game. Run the commands in PowerShell from the LyfeOS folder. Do not paste private text or recordings into the PR.

## 1. Get the files (once)

```powershell
mkdir target\dictation-models -Force; cd target\dictation-models
curl.exe -fLO https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf/resolve/e964315c3683c5c767418452ccce0819f455ac11/cohere-transcribe-2.0-nano-Q8_0.gguf
curl.exe -fLO https://huggingface.co/handy-computer/silero-vad-v6.2-gguf/resolve/a9b2d61c20ae4ddf3644edb34969e8185a485448/silero-vad-v6.2-F32.gguf
Get-FileHash *.gguf | Format-List; cd ..\..
```

The hashes must match [THIRD_PARTY.md](THIRD_PARTY.md).

## 2. Build (once)

Needs Rust, CMake and Visual Studio Build Tools with C++.

```powershell
cargo build --release --locked --manifest-path services\voice-transcribe\Cargo.toml
cargo build --release --locked --features native-audio --manifest-path apps\dictation\Cargo.toml
```

## 3. Small model on the processor

```powershell
$m = "target\dictation-models"
.\apps\dictation\target\release\dictation.exe --enabled --worker services\voice-transcribe\target\release\transcribe-worker.exe --model $m\cohere-transcribe-2.0-nano-Q8_0.gguf --vad $m\silero-vad-v6.2-F32.gguf --backend cpu --language fr
```

Open Notepad, hold Ctrl+Alt+D, speak, release. For English, close it with Ctrl+C and start again with `--language en`.

| Check | Expected | Result |
|---|---|---|
| 10 everyday French sentences | Right words, accents and punctuation. Note the wait after release | UNRUN |
| 10 everyday English sentences | Same | UNRUN |
| Just "oui", then just "yes" | The word is typed | UNRUN |
| Hold for 3 seconds in silence | "No speech heard", nothing typed | UNRUN |
| RAM and processes after a sentence | `transcribe-worker` is gone from Task Manager | UNRUN |

## 4. Safety

| Check | Expected | Result |
|---|---|---|
| Wait 30 seconds without the hotkey | Microphone light stays off | UNRUN |
| Esc while speaking, then Esc while transcribing | Nothing typed, worker gone | UNRUN |
| Password field | Refused before the microphone starts | UNRUN |
| Switch to another app before release | Nothing typed there | UNRUN |
| Release D but keep Ctrl+Alt held | Text waits until the keys are up; no Enter is sent | UNRUN |
| Speak for more than 60 seconds | Stops with a clear message | UNRUN |
| 100%, 150%, 200% scaling, High Contrast, screen reader | Status is readable and never takes focus | UNRUN |
| App running as administrator | Refused or blocked, with a message | UNRUN |
| Another LyfeOS app set to the same hotkey | Dictation refuses to start | UNRUN |

Leave games and anti-cheat for later: do not run Dictation next to them yet.

## 5. Big model on the Radeon (only if step 3 works)

Needs the [Vulkan SDK](https://vulkan.lunarg.com/sdk/home) for the build. The file is about 2.4 GB.

```powershell
cd target\dictation-models
curl.exe -fLO https://huggingface.co/handy-computer/cohere-transcribe-2.0-gguf/resolve/c5ee570b152bafdede71a08da15a10526d889209/cohere-transcribe-2.0-Q8_0.gguf
Get-FileHash cohere-transcribe-2.0-Q8_0.gguf | Format-List; cd ..\..
cargo build --release --locked --features vulkan --manifest-path services\voice-transcribe\Cargo.toml
```

Start it as in step 3 with `cohere-transcribe-2.0-Q8_0.gguf` and `--backend vulkan`, then repeat the step 3 table. Watch for a crash or nonsense text: other people reported both with this kind of engine on Radeon cards. If that happens, go back to step 3.

| Check | Expected | Result |
|---|---|---|
| Step 3 table on the Radeon | Same or better words, shorter wait | UNRUN |

Write down: Windows version, driver version, microphone, commit, and any error text.
