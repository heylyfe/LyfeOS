# JARVIS Core verification evidence

Code-state checks: 2026-12-20 UTC. Branch: `vibe/jarvis-7c32a2`, targeting draft PR #13. Earlier requested `Jarvis`/`vibe/jarvis-72h-baf63c` refs and prior uncommitted files were absent locally and remotely; no prior files were overwritten.

## Environment

- Linux x86_64 sandbox, kernel `6.18.62`; not the owner PC.
- `rustc 1.100.1 (20ddd0171 2026-11-25)`, LLVM 23.1.5.
- `cargo 1.100.1 (3acc79c0c 2026-11-05)`.
- No Windows execution, cross-compilation, physical device, model/runtime download, elevation, or LyfeOS application modification. Standard `rustfmt` and Clippy toolchain components were installed for verification.
- No `llama-server` binary or GGUF is installed in the sandbox. Real inference and real model performance are therefore **not measured**.

## Automated checks

From `apps/jarvis`:

```text
RUSTFLAGS='-D warnings' cargo check --all-targets --locked
Result: passed, no warnings.

cargo test --all-targets --locked
Result: 50 passed; 0 failed; 0 ignored.
  src/llama_server.rs unit tests: 12 passed
  tests/core_flow.rs:            12 passed
  tests/model_resource.rs:       14 passed
  tests/security.rs:              7 passed
  tests/voice_context.rs:         5 passed

cargo clippy --all-targets --locked -- -D warnings
Result: passed.

cargo build --release --locked --bins
Result: passed, including jarvis, jarvis-bench and jarvis-inference-bench.
```

The 12 provider tests use explicit process/HTTP test doubles, plus a real loopback test HTTP server for socket authentication/framing. They cover readiness retry, launch arguments, model identity, one-slot/context checks, request schemas, conversation roles, token/context telemetry fields, Prometheus requirements, weak-key and non-loopback refusal, unmeasured GPU refusal, wrong-model cleanup, abnormal finish, native-tool-call rejection, cancellation cleanup, missing RAM telemetry, bounded/redacted logs, and HTTP content-length/chunked framing. These are not inference quality or speed tests.

Existing coverage includes deterministic English/French routing, real scoped metadata/folder operations, approval/denial/expiry/revalidation, disabled launch, honest unverified receipts, shell/destructive refusal, unavailable adapters, traversal/parent/link rejection, prompt-injection containment, bounded audit/context, strict model JSON/arguments, model self-approval prevention, budgets, specialist-first eviction, pressure, reload cooldown, final/partial voice transcripts, mock TTS and audio validation. New manager tests prove incomplete usage is not zero and telemetry failure after inference evicts immediately.

Formatting:

```text
rustfmt --edition 2021 src/llama_server.rs src/llama_server/tests.rs \
  src/bin/jarvis-inference-bench.rs src/diagnostics.rs src/main.rs
Result: passed.

cargo fmt --all -- --check
Result: reports pre-existing formatting differences across the original crate; unrelated files were not reformatted.
```

## Direct smoke tests

- `jarvis --help` and `jarvis-inference-bench --help`: passed and show explicit local-path requirements.
- `jarvis --port 9931` without the required server/model/key flags: rejected with exit status `2`; no provider was selected.
- Earlier real scoped `file info` against a disposable Linux file: passed with deterministic execution and point-in-time verification.
- Earlier `--demo --once 'please find the synthetic report'`: passed through scripted intent to mock Search and labelled the data synthetic.
- Earlier default `find report` without Search: returned `ToolUnavailable` and exit status `2`; no success was claimed.

## Current scripted/deterministic baseline

Command:

```bash
cargo build --release --locked --bins
target/release/jarvis-bench 2000
```

One fresh Linux-sandbox run after the inference-provider changes:

| Measurement | Mean | p50 | p95 | Max |
|---|---:|---:|---:|---:|
| 2,000 deterministic mock-Search turns (µs) | 5.50 | 5.28 | 6.37 | 43.81 |
| 500 scripted-model no-op turns (µs) | 14.86 | 14.20 | 17.48 | 71.50 |

- Scripted provider: one load and 510 completions including warmups.
- RSS after deterministic turns: 2,572,288 bytes; after scripted model: 2,764,800 bytes.
- Virtual size after scripted model: 3,813,376 bytes.
- Memory scope is current process only, from Linux `/proc/self/status`; no child process or inference is involved.

These numbers are real measurements of deterministic/scripted code on this sandbox, not model inference, owner-hardware, Windows, RAM-budget, VRAM or gaming evidence. Earlier three-run baseline measurements remain in commit `7f55228` and are not represented as current results.

## Real inference status

Implemented but not executed with a model:

- Direct child spawn with user-supplied binary/GGUF/key file and no shell or downloads.
- Loopback bearer authentication, health/model/context validation, one slot, bounded logs and cleanup.
- CPU-only device/operation placement; GPU Auto fails closed without per-process VRAM telemetry.
- JSON-schema intent completions, native-tool-call rejection, strict output/finish validation.
- Load/wall time, token/context, server tokens/s, CPU-time and child RSS telemetry fields.
- `jarvis-inference-bench` real-only command with no scripted fallback.
- Linux child RAM/CPU sampling executed against test processes; Windows native sampling is static analysis only.

Not established: actual GGUF loading, generated-token correctness, model tool-selection quality, real load time, real tokens/s, real model RAM/context consumption, unload reclamation, Vulkan/AMD behavior, dedicated/shared VRAM, Windows compatibility, offline network-blocked behavior, or owner-PC gaming impact.

## What does not work or is not verified

- Operational Search, Monitor, Explorer or Storage integration; all remain unmerged ports/adapters.
- Real ASR, TTS, wake word, audio devices, barge-in and bilingual speech accuracy.
- Windows compilation/execution and the `cfg(windows)` native launcher.
- DXGI/Windows available-memory/foreground telemetry and per-process VRAM accounting.
- Persistent user-approved memory, autonomous multi-step planning and autonomous error recovery.
- Owner-hardware targets, packaging, installation, rollback and distribution license review.

## Next actions

1. Run `jarvis-inference-bench` on the owner-approved pinned runtime and a reviewed small GGUF; record actual hardware, runtime build, model hash/license and all output.
2. Add per-process AMD/Vulkan VRAM telemetry before enabling GPU offload; establish a Windows test worktree.
3. Implement explicit-opt-in persistent memory and tool availability/timeout tests without weakening policy.
4. Connect Search first through its typed API; keep Monitor read-only and Argus MCP off without separate approval.
5. Put any Core/voice JSON endpoint change to the owner and voice agent before implementation; do not edit the voice branch from Core.
