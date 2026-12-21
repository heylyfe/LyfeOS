# jarvis-host

Small per-user host that connects `VoicePipeline`, JARVIS Core, the wake pill, and Resource Engine policy. It has no autostart, installer, service, administrator step, or registry write. **It is off by default and starts nothing when run without an explicit command.**

**Status: prototype verified only with Linux fakes and scripted OS-process fixtures. Nothing has run on Windows or with a real microphone.** Live Windows audio, overlay, sensors, worker recovery, and gaming compatibility remain owner-verification items.

## Commands

```text
jarvis-host                         # off; prints usage and starts nothing
jarvis-host mic-test                # bounded scripted-audio pill + level-meter test
jarvis-host run --enabled ...       # explicit live Voice startup
```

Live mode requires Windows, `--features native-audio`, and explicit TinyASR/eSpeak worker and model paths. TinyASR and eSpeak NG remain separate one-shot OS processes; no GPL provider is linked into the host. A crashed ASR/TTS process is retried once in a fresh process. Timeouts and cancellation are not retried.

Push-to-talk is the default. Supplying `--wake-ref WAV` enables the template wake-word detector. The host uses the deterministic default JARVIS Core; no LLM is configured by this crate.

Resource Engine runs in-process and is polled once per second using `WindowsSensorSource` on Windows; this is not an external engine IPC service. The pill starts suppressed, hides on sensor failure, and requires two fresh samples after a failure before unsuppressing. `jarvis.pill.show_over_fullscreen` defaults to false. The game allowlist defaults to empty, which means foreground games are not classified as Gaming; Windows full-screen/presence suppression still applies. Use `--game-allowlist FILE` to opt specific executable paths into Resource Engine game evidence.

See [the host and owner guide](../../docs/jarvis/HOST.md) for architecture, exact live commands, expected output, gaming checks, cleanup, and what to paste back.

## Local verification

```text
cargo test --locked -- --test-threads=1
cargo run --locked --bin jarvis-host -- mic-test
cargo check --locked --features native-audio --all-targets
```

The default suite has **13 passing tests**: 5 CLI, 5 host/resource/Core, and 3 real-process crash/restart tests. The scripted `mic-test` completed one segment with zero errors and nonzero meter levels. On this Linux sandbox, the optional native-audio check is blocked because `pkg-config` and the ALSA development environment are absent; no packages were installed.
