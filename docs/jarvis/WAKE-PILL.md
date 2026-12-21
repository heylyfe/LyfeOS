# JARVIS wake pill

Marie's idea: when JARVIS is woken, a pill pops up at the top of the screen to show when he is ready to listen and what he is doing. Crate: `apps/jarvis-pill`.

Status: **library + Windows overlay + demo. Not wired into a running JARVIS yet. Nothing has run on Windows**; the Windows code is compile-checked only (`cargo check --target x86_64-pc-windows-msvc`).

## States

| State | Shown | Enters on | Leaves |
|---|---|---|---|
| Hidden | nothing | start, cancel, timeouts | wake word |
| Listening | rose dot + 5-bar mic meter | `WakeWord` | final transcript; 5.5 s with no speech → hide |
| Thinking | three dots that fill once (0.6 s apart) and stay | `TranscriptionFinal` (non-empty) | playback starts / text answer; 60 s → error "No answer" |
| Speaking | rose progress line over the speech length | `PlaybackStarted` | `PlaybackFinished` |
| Done | green check | playback finished or text answer | 0.9 s → hide |
| Error | "!" in the error colour | any Voice error except `cancelled` | 2.5 s → hide |

Events that arrive while hidden (a stray `PlaybackFinished`, say) never pop the pill up; only a wake does.

## Decisions (defaults, change freely)

- **Shape**: solid ink pill, 1 DIP dark border, 40 DIP tall, 96–248 DIP wide by state, 8 DIP below the top of the work area of the monitor with the foreground window. No glass, blur or shadow.
- **Colours** come from `crates/design-tokens`: ink surface, paper glyphs, rose mark (same rose as the Setup welcome), dark-theme success/error for done/error.
- **Motion** uses the motion tokens: grow 300 ms, morph 200 ms, shrink 200 ms, standard easing `cubic-bezier(0.2,0,0,1)`. 60 Hz only while the outline moves, 24 Hz for the meter/progress (token cap). **No loops**: thinking dots fill once, speaking is a progress line. Hidden pill requests no frames.
- **Reduced motion**: every change is instant, the meter stays still, dots show full, no progress line.
- **JARVIS off** (`enabled = false`): nothing shows, inputs are ignored, and turning it off hides the pill mid-animation.
- **Full-screen and games**: hidden when Windows reports busy/full-screen/presentation (`SystemPresence::Busy`) or Resource Engine reports `Gaming`, and when the PC is locked (`Away`). Roadmap rules out gaming overlays and anti-cheat cannot be tested from here. Opt in with `show_over_fullscreen`. A failure that cannot be shown is returned as a `notifications-core` Warning (`source: jarvis`) for the caller's `Notifier`.
- **Error text**: fixed short phrases per Voice error code; raw messages (which can contain paths) are never shown. The software painter draws icons only (no font yet); `PillFrame.error` carries the phrase for a renderer that has text.
- **Mic meter**: `set_mic_level_dbfs` takes levels Voice already computes (e.g. `vad::rms_dbfs`). The pill never opens an audio device.

## Overlay (Windows)

Layered popup window with `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`, `HTTRANSPARENT` hit-test, `MA_NOACTIVATE`, shown with `SW_SHOWNOACTIVATE`. Per-monitor DPI v2 set on the overlay thread only. Pixels go in through `UpdateLayeredWindow` with per-pixel alpha. Per user, no admin, no hooks, no registry writes, nothing installed. Dependencies: `windows-sys =0.61.2` (already pinned by Voice), path crates only; no new third-party crates.

## Wiring (follow-up)

1. In the process that owns the Voice pipeline, forward each `VoiceEvent` through `input_from_voice` into `PillModel::apply`.
2. Call `set_presence` from `notifications_core::windows::WindowsPresence` and Resource Engine policy.
3. Read `enabled` and `reduced_motion` from Settings (JARVIS toggle, Windows "Animation effects").
4. Loop: sleep until `next_wakeup()` or the next event, then `tick`, `frame`, `Overlay::show`/`hide`.
5. Later: a UIA live-region announcement so Narrator users hear the state.

## Owner steps (Marie's PC)

From the repo root on the `vibe/main` checkout:

1. `cd apps\jarvis-pill`
2. `cargo test --locked` — expect 12 passed.
3. `cargo run --release --bin jarvis-pill-demo` — a pill appears top centre for about 12 s: listen, think, speak, done, then an error. Check: it does not take focus (keep typing in Notepad), clicks go through it, no taskbar button.
4. Move a window to your second monitor (if any), click it, run again: the pill should follow that monitor and look sharp at its scaling.
5. Settings → Accessibility → Visual effects → Animation effects **off**, then `cargo run --release --bin jarvis-pill-demo -- --reduced-motion`: states change without movement.
6. Tell me anything that looks off (position, size, colours, taskbar on top).
