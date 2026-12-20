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
Result: 71 passed; 0 failed; 0 ignored.
  src/llama_server.rs unit tests: 17 passed
  tests/core_flow.rs:            12 passed
  tests/memory.rs:                8 passed
  tests/model_resource.rs:       14 passed
  tests/process_memory.rs:        4 passed
  tests/security.rs:              7 passed
  tests/tool_runtime.rs:          4 passed
  tests/voice_context.rs:         5 passed

cargo clippy --all-targets --locked -- -D warnings
Result: passed.

cargo clippy --all-targets --locked --target x86_64-pc-windows-gnu -- -D warnings
Result: passed (type-check only; Windows tests not executed).

cargo build --release --locked --bins
Result: passed, including jarvis, jarvis-bench and jarvis-inference-bench.
```

The 17 provider tests use explicit process/HTTP test doubles, plus a real loopback test HTTP server for socket authentication/framing. They cover readiness retry, launch arguments, model identity, one-slot/context checks, request schemas, conversation roles, token/context telemetry fields, Prometheus requirements, weak-key and non-loopback refusal, unmeasured GPU refusal, wrong-model cleanup, abnormal finish, native-tool-call rejection, cancellation cleanup, server kill on request timeout, transport error, HTTP error status, invalid output and missing metrics, relaunch after a kill, private-versus-resident memory accounting, missing RAM telemetry, bounded/redacted logs, and HTTP content-length/chunked framing. These are not inference quality or speed tests.

Existing coverage includes deterministic English/French routing, real scoped metadata/folder operations, approval/denial/expiry/revalidation, disabled launch, honest unverified receipts, shell/destructive refusal, unavailable adapters, traversal/parent/link rejection, prompt-injection containment, bounded audit/context, strict model JSON/arguments, model self-approval prevention, budgets, specialist-first eviction, pressure, reload cooldown, final/partial voice transcripts, mock TTS and audio validation. Process-memory tests check that private memory is `RssAnon` on Linux and `PrivateUsage` on Windows rather than RSS/working set, that a missing split fails closed, and that a real Linux process's private+shared adds up to RSS. Manager tests prove incomplete usage is not zero and telemetry failure after inference evicts immediately.

Memory tests cover explicit opt-in, no conversation persistence, monotonic IDs, full-store refusal without eviction, reload, deletion, corrupt/versioned input rejection, rollback after failed remember/forget, actual serialized context bounds, untrusted prompt labelling, audit redaction and Unix `0600` permissions. Tool runtime tests cover policy-filtered model definitions, explained availability, cooperative timeout, ignored-cancellation verification/uncertainty and parent-cancellation distinction.

Formatting:

```text
rustfmt --edition 2021 src/llama_server.rs src/llama_server/tests.rs \
  src/bin/jarvis-inference-bench.rs src/diagnostics.rs src/main.rs \
  src/memory.rs src/audit.rs src/lib.rs tests/memory.rs tests/tool_runtime.rs
Result: passed for the listed new/rewritten files.

cargo fmt --all -- --check
Result: reports pre-existing formatting differences across the original crate; unrelated files were not reformatted.
```

## Direct smoke tests

- `jarvis --help` and `jarvis-inference-bench --help`: passed and show explicit local-path requirements.
- Disposable CLI memory session: disabled remember was refused; `:tools` reported policy availability; explicit remember/list/status/forget worked; the versioned file persisted across restart with the expected empty entries after deletion.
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
| 2,000 deterministic mock-Search turns (µs) | 22.11 | 21.26 | 35.24 | 446.32 |
| 500 scripted-model no-op turns (µs) | 14.18 | 13.53 | 16.34 | 41.16 |

- Scripted provider: one load and 510 completions including warmups.
- RSS after deterministic turns: 2,699,264 bytes; after scripted model: 2,826,240 bytes.
- Virtual size after scripted model: 71,245,824 bytes. This includes thread/runtime address-space reservations and is not resident RAM.
- Memory scope is the current process including its lazy shared watchdog thread, from Linux `/proc/self/status`; no child process or inference is involved.
- The first per-call-thread watchdog measured 50.66 µs deterministic p50. Replacing it with the shared scheduler measured 20.70–21.26 µs p50 in two runs while preserving timeout tests. The safety boundary retains a measurable latency cost over the pre-watchdog 5.28 µs baseline.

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
- Autonomous multi-step planning, autonomous memory writes and autonomous error recovery. Persistent memory is explicit-local-user-only and has no multi-process locking.
- Owner-hardware targets, packaging, installation, rollback and distribution license review.

## Next actions

1. Run `jarvis-inference-bench` on the owner-approved pinned runtime and a reviewed small GGUF; record actual hardware, runtime build, model hash/license and all output.
2. Add per-process AMD/Vulkan VRAM telemetry before enabling GPU offload; establish a Windows test worktree.
3. Measure shared-watchdog latency on owner hardware; add memory multi-process locking only if a real multi-writer use case requires it.
4. Connect Search first through its typed API; keep Monitor read-only and Argus MCP off without separate approval.
5. Put any Core/voice JSON endpoint change to the owner and voice agent before implementation; do not edit the voice branch from Core.
