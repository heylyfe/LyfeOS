# JARVIS host and owner verification

## Status and boundaries

`apps/jarvis-host` is a small per-user process joining Voice, the deterministic default JARVIS Core, the wake pill, and Resource Engine. Resource Engine runs as an in-process `PolicyEngine` fed by `WindowsSensorSource`; this is not an external engine IPC service. It does not install a service, autostart, elevate, write the registry, or change system policy. **Nothing has run on Windows or with a real microphone.** All owner steps below are **UNRUN**. Linux evidence uses fake audio, fake presence/sensors, and scripted worker processes only.

The host is off unless `run --enabled` is explicitly supplied. `mic-test` is also explicit and uses only scripted audio. Live mode requires Windows and the `native-audio` feature. No LLM is configured; the default Core handles its deterministic routes with its default permission policy.

## Runtime defaults

- Push-to-talk unless one or more `--wake-ref WAV` files are supplied.
- TinyASR `finished_recording`, 2 threads, beam 4; eSpeak NG one-shot synthesis.
- ASR/TTS process timeout: 30 seconds. One fresh-process retry after an ASR/TTS crash or disconnect; no retry after timeout or cancellation.
- Resource Engine poll: 1 second. Windows presence poll: 200 ms.
- Initial/sensor-error pill state: suppressed. After an error, two fresh samples are required before unsuppressing.
- `jarvis.pill.enabled=true`, `show_over_fullscreen=false`, and `reduced_motion=false` unless the per-user Settings file says otherwise.
- Empty game allowlist by default: foreground executables are not classified as games. Windows full-screen/presence suppression still applies.
- `q` then Enter, or stdin EOF, cancels Voice and Core, joins the Voice thread, hides the overlay, and exits. Active one-shot workers receive the existing process-tree cancellation.

## Owner steps (Marie's PC) — UNRUN

Use this PR branch. Run the visual and real-audio steps only when you intentionally want an overlay and, for live mode, microphone/worker access on your desktop. No model or worker download is part of these steps.

### 1. Build and test

Open PowerShell at the repo root:

```powershell
cd apps\jarvis-host
cargo test --locked -- --test-threads=1
cargo run --locked --bin jarvis-host
```

Expected on Windows: **5 CLI + 5 host/resource/Core = 10 passed**. `tests/supervision.rs` reports zero tests there because its three scripted-process fixtures are Unix-only; the Linux run has **13 passed** including those fixtures. The no-argument command prints `jarvis-host is off by default; no audio or workers were started.` and exits without opening audio or starting workers.

On Windows, also run:

```powershell
cargo test --locked --features native-audio -- --test-threads=1
```

Expected: the same **10 passed** on Windows. These tests still use fake audio; this command does not test a physical microphone. Windows crash recovery is not verified by the Unix-only process fixtures.

### 2. Create isolated Settings and game-allowlist files

These commands create temporary files only. They do not overwrite `%LOCALAPPDATA%\LyfeOS\Settings\config.json`.

```powershell
$config = Join-Path $env:TEMP 'lyfeos-jarvis-host-settings.json'
$games = Join-Path $env:TEMP 'lyfeos-jarvis-host-games.txt'
@'
{
  "version": 2,
  "values": {
    "jarvis.pill.enabled": { "type": "boolean", "value": true },
    "jarvis.pill.show_over_fullscreen": { "type": "boolean", "value": false },
    "jarvis.pill.reduced_motion": { "type": "boolean", "value": false }
  }
}
'@ | Set-Content -Encoding ASCII $config
@'
# One full executable path per line; replace the example for gaming tests.
C:\Games\Example\game.exe
'@ | Set-Content -Encoding ASCII $games
```

The allowlist is unused by `mic-test`. For a real gaming-policy check, replace the example with the full path of a non-anti-cheat application you explicitly choose. An empty or example-only allowlist does not establish game detection.

### 3. Run the fake mic test

```powershell
cargo run --locked --bin jarvis-host -- mic-test --settings $config
```

Expected stdout begins with `mic-test: scripted fake audio; no real microphone or speaker is used.` and ends with `mic-test complete: MetricsSnapshot ...` showing one started/completed segment and `errors: 0` in the debug representation. For about two seconds, the Windows pill should show Listening and a changing five-bar level meter, then finish and hide. It must not take focus, must remain click-through, and must have no taskbar button. No real microphone is opened.

Edit only `$config` and set `jarvis.pill.reduced_motion` to `true`, then rerun. Expected: instantaneous state changes and no animated meter/progress. Set it back to `false` for the remaining checks.

### 4. Start live Voice explicitly

Set these four variables to your existing, trusted worker/model paths. The examples are placeholders, not paths supplied by this PR:

```powershell
$TinyAsrWorker = 'D:\path\to\tinyasr-worker.exe'
$TinyModel = 'D:\path\to\english-model.bin'
$TinyVad = 'D:\path\to\vad.bin'
$ESpeakWorker = 'D:\path\to\espeak-ng-worker.exe'
```

Then run:

```powershell
cargo run --locked --features native-audio --bin jarvis-host -- `
  run --enabled `
  --tinyasr-worker $TinyAsrWorker `
  --tinyasr-model $TinyModel `
  --tinyasr-vad $TinyVad `
  --espeak-worker $ESpeakWorker `
  --game-allowlist $games `
  --settings $config
```

This step **does use the real default microphone, speaker, and separate worker processes**. Push-to-talk is the default: press Enter to start, speak, and press Enter again to end. Expected: Listening and meter, final transcription, Thinking, Speaking, then Done. Press `q` then Enter. Expected: a final `jarvis-host stopped: MetricsSnapshot ...` line, a hidden pill, exit code 0, and no remaining TinyASR/eSpeak worker processes.

Optional: append `--wake-ref C:\path\to\your-recorded-jarvis.wav` to use the template wake-word detector instead of push-to-talk. This does not establish wake-word accuracy. Add `--tinyasr-french-model PATH` and `--language fr` only with your existing French model.

### 5. Check gaming suppression and opt-in

Use only a non-anti-cheat application you explicitly allowlist in `$games`; this is not an anti-cheat compatibility test.

1. Keep `jarvis.pill.show_over_fullscreen` as `false` and start live Voice as above.
2. Make the allowlisted application foreground and full-screen. After Resource Engine's gaming dwell and the 1-second poll, expect the pill to stay hidden. If it appears, paste the timing and application path; do not assume the allowlist matched.
3. Leave gaming/full-screen. After policy clear and two fresh samples, a new wake may show the pill again.
4. Stop the host, set `jarvis.pill.show_over_fullscreen` to `true` in `$config`, and repeat. Expect the pill to be allowed over the same Gaming state. Lock-screen/`Away` suppression must still win.
5. Repeat with an empty allowlist if useful: Resource Engine will not classify that foreground executable as Gaming, although independent Windows full-screen/presence suppression may still hide the pill.

Do not run this check in a game with anti-cheat unless you explicitly accept that unverified risk.

### 6. Clean up and paste back

Stop the host with `q` then Enter, then run:

```powershell
Remove-Item $config, $games
```

Paste back: Windows version and relevant hardware; test totals; exact startup/completion lines; observed pill states and meter behavior; focus/click-through/taskbar/DPI observations; whether workers exited; gaming/allowlist timings and both show-over-full-screen results; and any errors. Explicitly say which steps used fake audio and which used your real mic.
