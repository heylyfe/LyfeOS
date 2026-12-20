# JARVIS Core verification evidence

Final code-state checks: 2026-12-20 UTC. Branch: `vibe/jarvis-7c32a2`. The requested `Jarvis`/`vibe/jarvis-72h-baf63c` refs and prior uncommitted files were absent locally and remotely; no prior files were overwritten.

## Environment

- Linux x86_64 sandbox, kernel `6.18.62`; not the owner PC.
- `rustc 1.100.1 (20ddd0171 2026-11-25)`, LLVM 23.1.5.
- `cargo 1.100.1 (3acc79c0c 2026-11-05)`.
- No Windows execution, cross-compilation, physical device, model download, elevation, or OS/application modification.

## Final automated checks

From `apps/jarvis`:

```text
RUSTFLAGS='-D warnings' cargo check --all-targets --locked
Result: passed, no warnings.

cargo test --all-targets --locked
Result: 36 passed; 0 failed; 0 ignored.
  tests/core_flow.rs:       12 passed
  tests/model_resource.rs:  12 passed
  tests/security.rs:         7 passed
  tests/voice_context.rs:    5 passed

cargo build --release --locked --bins
Result: passed.
```

Coverage includes deterministic English/French routing, real scoped metadata/folder operations, approval/denial/expiry/revalidation, disabled launch, honest unverified receipts, shell/destructive refusal, unavailable adapters, cancellation, traversal/parent/link rejection, repeated-space paths, prompt-injection containment, bounded audit/context, strict model JSON and arguments, model self-approval prevention, custom budgets, specialist-first eviction, pressure with a cancelled token, reload cooldown, final/partial voice transcripts, mock TTS, and audio validation.

Blocked checks:

```text
cargo fmt --all
Result: not run; rustfmt component is not installed.

cargo clippy --all-targets --locked -- -D warnings
Result: not run; clippy component is not installed.
```

No component installation was attempted. `RUSTFLAGS='-D warnings' cargo check` is the available compiler-warning check, not a substitute for Clippy or formatting.

## Direct smoke tests

- Real scoped `file info` against a disposable 21-byte Linux file: passed; deterministic execution and point-in-time verification were returned.
- `--demo --once 'please find the synthetic report'`: passed through scripted model intent to mock Search; output explicitly identified synthetic data.
- Default `find report` without a Search adapter: returned `ToolUnavailable` text and process exit status `2`; no success was claimed.
- Interactive confirmation and denial are covered by automated tests using disposable directories and recording launchers.

## Final release benchmark

Command for each of three independent processes:

```bash
cargo build --release --locked --bins
target/release/jarvis-bench 2000
```

Each run measures 2,000 deterministic mock-Search turns plus 10 warmups and 500 scripted-model no-op turns plus 10 warmups. These are real measurements of this prototype on the Linux sandbox, not model inference benchmarks.

| Run | Deterministic mean/p50/p95/max (µs) | Scripted model mean/p50/p95/max (µs) | RSS after model (bytes) |
|---|---|---|---:|
| 1 | 5.87 / 5.59 / 6.74 / 92.40 | 14.68 / 13.98 / 17.10 / 46.07 | 2,756,608 |
| 2 | 6.20 / 5.69 / 6.92 / 87.96 | 14.85 / 14.10 / 17.63 / 52.20 | 2,846,720 |
| 3 | 6.40 / 5.77 / 7.63 / 158.70 | 14.70 / 13.95 / 16.80 / 67.97 | 2,777,088 |

Across runs:

- Deterministic p50 range: **5.59–5.77 µs**; p95 range: **6.74–7.63 µs**.
- Scripted-model p50 range: **13.95–14.10 µs**; p95 range: **16.80–17.63 µs**.
- Post-model current-process RSS range: **2,756,608–2,846,720 bytes** (about **2.63–2.71 MiB**).
- Virtual size after model: **3,809,280 bytes** in all three runs.

Memory is read from Linux `/proc/self/status` (`VmRSS`, `VmHWM`, `VmSize`). The benchmark starts no child processes. RSS is not Windows private commit, and these small scripted paths do not establish the 1 GB assistant target. Scripted provider usage is not real model telemetry. VRAM, dedicated/shared GPU memory, GPU spill, cold/warm real-model load, unload reclamation, CPU idle/active, power, ASR/TTS latency, and gaming FPS/frame times were not measured.

## What works now

- Runnable interactive and one-shot text input.
- Deterministic safe routes and visible no-action/refusal/error outcomes.
- Real read-only metadata and confirmed single-folder creation inside explicit roots.
- Structured tool dispatch with independent policy, argument/path validation, confirmation and verification.
- Working model-provider and multi-model residency abstractions with scripted providers.
- Resource-state policy, specialist eviction, pressure shutdown and reload cooldown logic.
- Bounded context/audit, cancellation and emergency stop APIs.
- Voice integration traits and a mock final-transcript-to-core-to-TTS path.
- Reproducible tests and benchmark harness.

## What does not work or is not verified

- Real offline inference, model files, llama.cpp/Strata/Unsloth integration and actual model loading/unloading.
- Operational Search, Monitor, Explorer or Storage integration; all remain unmerged ports/adapters.
- Real ASR, TTS, wake word, audio devices, barge-in and bilingual speech accuracy.
- Windows compilation/execution and the `cfg(windows)` native launcher.
- DXGI/Windows memory/foreground telemetry and isolated inference worker processes.
- Owner-hardware RAM/VRAM/gaming targets and offline network-blocked verification.
- Accessibility/UI, packaging, installation, rollback and distribution license review.

## Next actions

1. Put the voice contract to the owner/voice agent and version any changes before implementation.
2. Add a pinned, licensed real inference worker with authenticated local IPC and actual process-tree/DXGI telemetry.
3. Connect Search first through its typed API; keep Monitor read-only and leave Argus MCP off without separate approval.
4. Establish a Windows test worktree, compile/test the native launcher, then measure real models on the owner hardware.
5. Run rustfmt/Clippy when their components are available and complete dependency/SBOM/license review before distribution.
