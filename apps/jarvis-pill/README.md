# jarvis-pill

The JARVIS wake status pill: when JARVIS is woken, a small solid pill grows at the top centre of the screen, shows **listening → thinking → speaking → done** (or **error**), then shrinks away.

- `PillModel`: state machine + animation timeline, driven by explicit `Instant`s (testable, no sleeps).
- `apply_voice_event`: forwards Voice contract events into the pill; `input_from_voice` exposes the mapping.
- `settings`: builds `PillConfig` from the shared on/off, full-screen, and reduced-motion preferences.
- `paint`: software painter (premultiplied BGRA) and the `PillRenderer` seam for a future UI framework.
- `windows::Overlay` (Windows only): topmost, click-through, never takes focus, per-monitor DPI, no admin.

```bash
cargo test --locked
cargo run --release --bin jarvis-pill-demo -- --frames out/      # any OS: PPM frames
cargo run --release --bin jarvis-pill-demo                       # Windows: real overlay, 12 s
cargo run --release --bin jarvis-pill-demo -- --reduced-motion
cargo run --release --bin jarvis-pill-demo -- --settings /path/to/config.json
```

The demo consumes scripted `VoiceEvent` values, not a microphone or model. There is no long-running JARVIS host yet. **Nothing has run on Windows**; see the UNRUN owner steps for physical verification.

Design, decisions, wiring and owner test steps: [docs/jarvis/WAKE-PILL.md](../../docs/jarvis/WAKE-PILL.md).
