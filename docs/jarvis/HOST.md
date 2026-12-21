# JARVIS host and owner verification

## Status and boundaries

`apps/jarvis-host` is a small per-user process joining Voice, the deterministic default JARVIS Core, the wake pill, and Resource Engine. Resource Engine runs as an in-process `PolicyEngine` fed by `WindowsSensorSource`; this is not an external engine IPC service. It does not install a service, autostart, elevate, write the registry, or change system policy. **Nothing has run on Windows or with a real microphone.** All owner steps below are **UNRUN**. Linux evidence uses fake audio, fake launchers, fake hotkey backends, fake presence/sensors, and scripted worker processes only.

The host is off unless `run --enabled` is explicitly supplied. `mic-test` is also explicit and uses only scripted audio. Live mode requires Windows and the `native-audio` feature. No LLM is configured; the default Core handles its deterministic routes. App launching is enabled only for the exact files in the fixed table below, and every launch still requires Core confirmation.

## Runtime defaults

- Push-to-talk unless one or more `--wake-ref WAV` files are supplied.
- Global push-to-talk hotkey `Ctrl+Alt+J` from `jarvis.host.push_to_talk_hotkey`; Enter remains a console fallback. Wake-word mode and `mic-test` do not register a global hotkey.
- TinyASR `finished_recording`, 2 threads, beam 4; eSpeak NG one-shot synthesis.
- ASR/TTS process timeout: 30 seconds. One fresh-process retry after an ASR/TTS crash or disconnect; no retry after timeout or cancellation.
- Resource Engine poll: 1 second. Windows presence poll: 200 ms.
- Initial/sensor-error pill state: suppressed. After an error, two fresh samples are required before unsuppressing.
- `jarvis.pill.enabled=true`, `show_over_fullscreen=false`, and `reduced_motion=false` unless the per-user Settings file says otherwise.
- Empty game allowlist by default: foreground executables are not classified as games. Windows full-screen/presence suppression still applies.
- `q` then Enter, or stdin EOF, cancels Voice and Core, joins the Voice thread, hides the overlay, and exits. Active one-shot workers receive the existing process-tree cancellation. Apps already launched by the owner-confirmed commands are not closed by host shutdown.

## Voice commands for apps

| Exact spoken phrase, case-insensitive | Current-user app | Action boundary |
| --- | --- | --- |
| `open notepad`, `launch notepad` | `%SystemRoot%\System32\notepad.exe` | Opens Notepad only after confirmation |
| `take a screenshot`, `take screenshot`, `open snipping tool` | `%SystemRoot%\System32\SnippingTool.exe` | Opens Snipping Tool only after confirmation; does not automatically capture or save an image |

Extra whitespace is ignored, but other phrases are not aliases. Startup resolves and canonicalizes both paths. Core allowlists only those two exact files, so this table does not authorize arbitrary `open PATH` requests. The existing Core `NativeLauncher` uses `ShellExecuteW` in the current user's session without elevation. Its receipt explicitly leaves window state and capture success unverified.

Say `confirm` or `deny` while one action is pending. Typed `:confirm ID` and `:deny ID` commands use the same Core adapter and Voice speech queue. A wrong ID does not execute the action.

## Push-to-talk hotkey and conflicts

The setting requires at least two modifiers, including Ctrl or Alt, and exactly one supported letter, number, function key, or named navigation/editing key. Modifiers may be written as `Ctrl`/`Control`, `Alt`, `Shift`, and `Win`/`Windows`/`Super`/`Meta`. The normalized form orders them as Ctrl, Alt, Shift, Win.

Live startup fails closed for:

1. Malformed or ambiguous values, duplicate modifiers, multiple non-modifier keys, or fewer than two modifiers.
2. A conflict with the actual configured `clipboard.hotkey`, or the default `Ctrl+Alt+V` when Clipboard has no override.
3. A conflict with the actual configured `screenshot.hotkey` or Screenshot's default when it has no override.
4. Search's reserved `Alt+Space` and `Ctrl+Alt+Space` shortcuts.
5. A Windows `RegisterHotKey` failure, including a conflict with another application. The error includes the normalized hotkey and OS error; the host never silently substitutes another shortcut.

A press starts push-to-talk. Releasing the non-modifier key or any required modifier ends it. Duplicate press/release notifications are ignored. Scripted tests use `NoopHotkey` or a fake backend and never register a global shortcut.

## Owner steps (Marie's PC) — UNRUN

Use this PR branch. Run the visual, hotkey, app-launch, and real-audio steps only when you intentionally want an overlay, global shortcut, visible app, and microphone/worker access on your desktop. No model or worker download is part of these steps.

### 1. Build and test

Open PowerShell at the repo root:

```powershell
cd apps\jarvis-host
cargo test --locked -- --test-threads=1
cargo run --locked --bin jarvis-host
```

Expected on Windows: **19 passed** = 1 hotkey-gate unit test + 3 app-command + 5 CLI + 6 host/resource/Core + 4 hotkey/config tests. `tests/supervision.rs` reports zero tests there because its three scripted-process fixtures are Unix-only. The Linux run has **23 passed**: the same 19 plus those 3 fixtures and the Linux-only no-registration test. The no-argument command prints `jarvis-host is off by default; no audio or workers were started.` and exits without opening audio, registering a hotkey, or starting workers.

On Windows, also run:

```powershell
cargo test --locked --features native-audio -- --test-threads=1
```

Expected: the same **19 passed** on Windows. These tests still use fake audio, fake launchers, and fake hotkeys; this command does not test a physical microphone, real app launch, or global registration. Windows crash recovery is not verified by the Unix-only process fixtures.

Optional shared-settings check from `apps\settings`: `cargo test --locked -- --test-threads=1` should report **37 passed** (2 unit + 10 provider + 4 Screenshot + 21 store/persistence).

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
    "jarvis.pill.reduced_motion": { "type": "boolean", "value": false },
    "jarvis.host.push_to_talk_hotkey": { "type": "string", "value": "Ctrl+Alt+J" }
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

Expected stdout begins with:

```text
mic-test: scripted fake audio; no real microphone or speaker is used.
mic-test: push-to-talk hotkey setting is Ctrl+Alt+J; global registration is not used.
```

It ends with `mic-test complete: MetricsSnapshot ...` showing one started/completed segment and `errors: 0` in the debug representation. For about two seconds, the Windows pill should show Listening and a changing five-bar level meter, then finish and hide. It must not take focus, must remain click-through, and must have no taskbar button. No real microphone, app launcher, or global hotkey is opened.

Edit only `$config` and set `jarvis.pill.reduced_motion` to `true`, then rerun. Expected: instantaneous state changes and no animated meter/progress. Set it back to `false` for the remaining checks.

### 4. Start live Voice and verify hotkey press/release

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

This step **does use the real default microphone, speaker, separate worker processes, and global hotkey registration**. Startup must resolve both app executables before Voice starts. Expected stderr includes `Push-to-talk global hotkey: Ctrl+Alt+J` and `Push-to-talk: Enter toggles; type Core commands; q then Enter quits.`

Hold `Ctrl+Alt+J`, speak a short phrase, then release `J` or either modifier. Expected: Listening and meter while held, then final transcription, Thinking, Speaking, and Done after release. Also test Enter as the console fallback. If registration fails, paste the exact normalized-hotkey/OS-error line and do not assume the host started.

Optional: append `--wake-ref C:\path\to\your-recorded-jarvis.wav` to use the template wake-word detector instead of push-to-talk. Wake-word mode does not register the global hotkey. This does not establish wake-word accuracy. Add `--tinyasr-french-model PATH` and `--language fr` only with your existing French model.

### 5. Verify confirmed per-user app commands

Close Notepad and Snipping Tool first so a new window is observable. Keep the live host running.

1. Hold the hotkey and say `open notepad`, then release it. Expected: a Core prompt beginning `Confirmation required:` with a pending ID. **Notepad must not open yet.**
2. Say `confirm`, or type `:confirm ID` using the exact displayed ID and press Enter. Expected: Notepad opens in your current session without an admin prompt, followed by a launch response whose window-state verification remains incomplete.
3. Repeat with `take a screenshot` and confirm. Expected: Snipping Tool opens for you to act; no image is captured or saved automatically.
4. Repeat `open notepad`, but say `deny` or type `:deny ID`. Expected: `Action denied; no tool execution was started.` and no new Notepad window.
5. Try a wrong ID once. Expected: an error and no launch; the correct pending action remains available to deny.

These are intentional visible-app tests, not headless evidence. Record exactly what opened before and after each confirmation.

### 6. Check hotkey conflict handling

With the host stopped, edit only `$config`:

1. Set `jarvis.host.push_to_talk_hotkey` to `Ctrl+Alt+V`, the default Clipboard shortcut, and rerun the live command. Expected: exit code 2 and a `conflicts with clipboard.hotkey` error before microphone/worker startup.
2. Restore the host value to `Ctrl+Alt+J` and add `screenshot.hotkey` with the same value. Expected: exit code 2 and a `conflicts with screenshot.hotkey` error. Remove that temporary Screenshot override after the check.
3. Set the host value to `Ctrl+Alt+Space`. Expected: exit code 2 and a `conflicts with Search` error.
4. Set it to `Ctrl+J`. Expected: exit code 2 and an `at least two modifiers` error.
5. Restore `Ctrl+Alt+J`. If another application owns your chosen shortcut, expected behavior is a clear `RegisterHotKey` conflict error rather than silent fallback. Paste that exact error and choose a different value only if you intentionally want to retry.

### 7. Check gaming suppression and opt-in

Use only a non-anti-cheat application you explicitly allowlist in `$games`; this is not an anti-cheat compatibility test.

1. Keep `jarvis.pill.show_over_fullscreen` as `false` and start live Voice as above.
2. Make the allowlisted application foreground and full-screen. After Resource Engine's gaming dwell and the 1-second poll, expect the pill to stay hidden. If it appears, paste the timing and application path; do not assume the allowlist matched.
3. Leave gaming/full-screen. After policy clear and two fresh samples, a new wake may show the pill again.
4. Stop the host, set `jarvis.pill.show_over_fullscreen` to `true` in `$config`, and repeat. Expect the pill to be allowed over the same Gaming state. Lock-screen/`Away` suppression must still win.
5. Repeat with an empty allowlist if useful: Resource Engine will not classify that foreground executable as Gaming, although independent Windows full-screen/presence suppression may still hide the pill.

Do not run this check in a game with anti-cheat unless you explicitly accept that unverified risk.

### 8. Clean up and paste back

Stop the host with `q` then Enter. Close any Notepad/Snipping Tool windows you opened; host shutdown does not close launched apps. Then run:

```powershell
Remove-Item $config, $games
```

Expected host shutdown: a final `jarvis-host stopped: MetricsSnapshot ...` line, a hidden pill, exit code 0, no remaining TinyASR/eSpeak worker processes, and no registered JARVIS hotkey.

Paste back: Windows version and relevant hardware; test totals; exact startup/completion/conflict lines; observed pill states and meter behavior; hotkey press/release behavior; each app phrase and whether the app opened before confirmation, after confirmation, or after denial; focus/click-through/taskbar/DPI observations; whether workers exited; gaming/allowlist timings and both show-over-full-screen results; and any errors. Explicitly say which steps used fake audio and which used your real mic.
