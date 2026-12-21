# jarvis-pill

The JARVIS wake status pill: when JARVIS is woken, a small solid pill grows at the top centre of the screen, shows **listening → thinking → speaking → done** (or **error**), then shrinks away.

- `PillModel`: state machine + animation timeline, driven by explicit `Instant`s (testable, no sleeps).
- `input_from_voice`: Voice contract events → pill inputs.
- `paint`: software painter (premultiplied BGRA) and the `PillRenderer` seam for a future UI framework.
- `windows::Overlay` (Windows only): topmost, click-through, never takes focus, per-monitor DPI, no admin.

```bash
cargo test --locked
cargo run --release --bin jarvis-pill-demo -- --frames out/      # any OS: PPM frames
cargo run --release --bin jarvis-pill-demo                       # Windows: real overlay, 12 s
cargo run --release --bin jarvis-pill-demo -- --reduced-motion
```

Design, decisions, wiring and owner test steps: [docs/jarvis/WAKE-PILL.md](../../docs/jarvis/WAKE-PILL.md).
