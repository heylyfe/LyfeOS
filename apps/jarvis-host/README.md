# jarvis-host

Small per-user host that connects `VoicePipeline`, JARVIS Core, the wake pill, and Resource Engine policy. It has no autostart, installer, service, administrator step, or registry write. **It is off by default and starts nothing when run without an explicit command.**

**Status: prototype verified only with Linux fakes and scripted OS-process fixtures. Nothing has run on Windows or with a real microphone.** Live Windows audio, overlay, sensors, global hotkeys, app launching, worker recovery, and gaming compatibility remain owner-verification items.

## Commands

```text
jarvis-host                         # off; prints usage and starts nothing
jarvis-host mic-test                # bounded scripted-audio pill + level-meter test
jarvis-host run --enabled ...       # explicit live Voice startup
```

Live mode requires Windows, `--features native-audio`, and explicit TinyASR/eSpeak worker and model paths. TinyASR and eSpeak NG remain separate one-shot OS processes; no GPL provider is linked into the host. A crashed ASR/TTS process is retried once in a fresh process. Timeouts and cancellation are not retried.

Push-to-talk is the default. Supplying `--wake-ref WAV` enables the template wake-word detector instead. The host uses the deterministic default JARVIS Core; no LLM is configured by this crate.

## Voice commands for apps

| Exact spoken phrase, case-insensitive | Per-user app launched after confirmation |
| --- | --- |
| `open notepad`, `launch notepad` | `%SystemRoot%\System32\notepad.exe` |
| `take a screenshot`, `take screenshot`, `open snipping tool` | `%SystemRoot%\System32\SnippingTool.exe` |

The table is fixed in `src/apps.rs`. Startup resolves both executables and Core allowlists only those exact canonical files; an arbitrary `open PATH` transcript is not authorized by this table. Every launch returns a Core confirmation prompt. Say `confirm` or `deny`, or type `:confirm ID` / `:deny ID` and press Enter. Nothing launches before confirmation.

The screenshot phrase opens Snipping Tool for the current user; it does **not** capture or save an image automatically. Launch uses the existing Core `NativeLauncher`/`ShellExecuteW` path without elevation. A launch receipt does not prove window state or a successful capture.

## Push-to-talk hotkey

`jarvis.host.push_to_talk_hotkey` defaults to `Ctrl+Alt+J`. It requires at least two modifiers, including Ctrl or Alt, plus one supported non-modifier key. Enter remains a console fallback. Wake-word mode and `mic-test` do not register a global hotkey.

Startup rejects malformed values, conflicts with the actual or default `clipboard.hotkey` and `screenshot.hotkey`, and Search's `Alt+Space`/`Ctrl+Alt+Space` shortcuts. Windows `RegisterHotKey` is the final authority for conflicts with other applications; failure stops live startup with the normalized hotkey and OS error instead of silently choosing a replacement. Press starts an utterance and releasing any required key ends it. Tests use a fake backend and never register a global shortcut.

Resource Engine runs in-process and is polled once per second using `WindowsSensorSource` on Windows; this is not an external engine IPC service. The pill starts suppressed, hides on sensor failure, and requires two fresh samples after a failure before unsuppressing. `jarvis.pill.show_over_fullscreen` defaults to false. The game allowlist defaults to empty, which means foreground games are not classified as Gaming; Windows full-screen/presence suppression still applies. Use `--game-allowlist FILE` to opt specific executable paths into Resource Engine game evidence.

See [the host and owner guide](../../docs/jarvis/HOST.md) for architecture, exact live commands, expected output, app/hotkey checks, gaming checks, cleanup, and what to paste back.

## Local verification

```text
cargo test --locked -- --test-threads=1
cargo run --locked --bin jarvis-host -- mic-test
cargo check --locked --features native-audio --all-targets
```

The default Linux suite has **23 passing tests**: 1 hotkey-gate unit test, 3 app-command tests, 5 CLI tests, 6 host/resource/Core tests, 5 hotkey/config tests, and 3 real-process crash/restart tests. Windows is expected to report **19** because the three process fixtures and the Linux-only no-registration test do not run there. The scripted `mic-test` completed one segment with zero errors and nonzero meter levels. On this Linux sandbox, the optional native-audio check is blocked because `pkg-config` and the ALSA development environment are absent; no packages were installed.
