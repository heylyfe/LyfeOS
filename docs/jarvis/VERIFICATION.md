# JARVIS Core verification evidence

Code-state checks: 2026-12-20 UTC. Branch: `vibe/jarvis-7c32a2`, targeting draft PR #13. Commit `d956751` contains the local resource-accounting and inference-cleanup review fixes, and `3a5c590` contains hierarchical primary/specialist escalation. Concurrent remote commits `b7b0631` and `d309f4e` are preserved through a merge. The owner selected the total-resident policy for conflict resolution; the remote Windows launcher fix, resident telemetry and valid lifecycle/process-memory coverage were retained and adapted to that policy.

## Environment

- Linux x86_64 sandbox, kernel `6.18.62`; not the owner PC.
- `rustc 1.100.1 (20ddd0171 2026-11-25)`, LLVM 23.1.5.
- `cargo 1.100.1 (3acc79c0c 2026-11-05)`.
- No Windows execution or cross-compilation. Only `x86_64-unknown-linux-gnu` is installed; no physical device, model/runtime download, elevation, or LyfeOS application modification was used.
- No `llama-server` binary or GGUF is installed in the sandbox. Real inference and real model performance are therefore **not measured**.

## Automated checks

From `apps/jarvis`:

```text
cargo test --all-targets --locked
Result: 98 passed; 0 failed; 0 ignored.
  src/lib.rs unit tests:          25 passed
  tests/core_flow.rs:             12 passed
  tests/escalation.rs:            14 passed
  tests/memory.rs:                 8 passed
  tests/model_resource.rs:        15 passed
  tests/process_memory.rs:         4 passed
  tests/resource_usage.rs:         4 passed
  tests/security.rs:               7 passed
  tests/tool_runtime.rs:           4 passed
  tests/voice_context.rs:          5 passed

RUSTFLAGS='-D warnings' cargo check --all-targets --locked
Result: passed, no warnings.

cargo clippy --all-targets --locked -- -D warnings
Result: passed.

cargo build --release --locked --bins
Result: passed, including jarvis, jarvis-bench and jarvis-inference-bench.

rustfmt --edition 2021 --config skip_children=true apps/jarvis/tests/escalation.rs apps/jarvis/tests/process_memory.rs
Result: new and adapted integration test files formatted.

git diff --check
Result: passed.
```

A rustfmt check also reports pre-existing formatting differences in the original crate. No crate-wide or unrelated-module reformatting was performed, and a clean `cargo fmt --all -- --check` result is not claimed.

## Evidence categories

### Unit and integration tests

The 98 passing tests use scripted providers, synthetic resource samples, explicit process/HTTP test doubles, disposable local files and mock application adapters. They are not real inference tests.

The 25 library tests include Linux status/smaps parsers, optional memory conversion, provider lifecycle, strict schemas, loopback HTTP framing/authentication, timeout and cleanup behavior. The provider tests use explicit process/HTTP doubles; socket tests use a real local test HTTP server, not a model. The four `process_memory.rs` integration tests cover status-only uncertainty, Windows private-commit semantics without an invented working-set split, and a real Linux process whose smaps private/shared resident values reconcile with total resident memory within sampling drift.

Existing coverage includes deterministic English/French routing, scoped metadata/folder operations, approval/denial/expiry/revalidation, disabled launch, honest unverified receipts, shell/destructive refusal, unavailable adapters, traversal/parent/link rejection, prompt-injection containment, bounded audit/context, strict model JSON/arguments, model self-approval prevention, budgets, specialist-first eviction, pressure, reload cooldown, final/partial voice transcripts, mock TTS and audio validation.

Memory tests cover explicit opt-in, no conversation persistence, monotonic IDs, full-store refusal without eviction, reload, deletion, corrupt/versioned input rejection, rollback after failed remember/forget, serialized context bounds, untrusted prompt labelling, audit redaction and Unix `0600` permissions. Tool runtime tests cover policy-filtered definitions, explained availability, cooperative timeout, ignored-cancellation verification/uncertainty and parent-cancellation distinction.

### Review-finding regressions

Memory regressions prove that:

- RSS/`RssAnon` is not reclassified as private resident memory.
- Linux private/shared resident values come only from complete `Private_Clean + Private_Dirty` and `Shared_Clean + Shared_Dirty` smaps fields.
- Partial smaps splits, unavailable Windows split/virtual values and unknown aggregates remain `None`, not zero.
- Finite budgets reject missing required measurements; disabled optional caps do not invent values.
- Cleanup-pending providers remain in aggregate accounting and can be retried without appearing as successfully loaded models.

Linux measurements use `VmRSS`/`VmHWM`/`VmSize` plus complete `smaps_rollup` or full `smaps`. Linux private commit is not inferred. Windows maps working set/peak working set and `PROCESS_MEMORY_COUNTERS_EX.PrivateUsage` as private commit; private/shared working-set split and total virtual size remain unavailable. Windows code is static analysis only.

HTTP/process regressions prove that socket reads observe the remaining request deadline, HTTP timeout and cancellation enter cleanup, crashes are reaped, transport/HTTP-status/malformed-response errors kill the child, reload after a timeout kill works, a not-loaded error touches no process, cleanup is bounded, cleanup failures are explicit, and manager state is reconciled. Direct-child cleanup is guaranteed only when OS kill/wait succeeds and exit is confirmed within the shutdown bound. It is not guaranteed after OS cleanup failure, and no descendant/process-tree guarantee exists. Timeout alone is never treated as proof of process exit.

### Hierarchical escalation tests

The 14 `tests/escalation.rs` tests cover:

- Primary-to-specialist escalation, specialist release and the next turn returning to primary.
- Bounded context handoff and no automatic persistent-memory transfer.
- Specialist sensitive-tool confirmation and identical policy enforcement.
- No primary retry after specialist tool-policy failure.
- Failed specialist load and inference fallback with primary escalation disabled.
- Aggregate resource refusal without specialist load.
- Gaming-mode specialist refusal with primary fallback.
- Cooldown suppression of repeated escalation/loading loops.
- Forbidden specialist-to-specialist escalation.
- Cancellation cleanup with a fresh token and no fallback.
- Cleanup failure blocking tool dispatch and fallback while remaining visible in status.
- Strict escalation reasons/fields and registry role separation.

A separate provider test proves that the real request schema includes `escalate` only when escalation is allowed. These are scripted/double tests, not evidence of LFM or specialist model quality.

### Actual inference tests

None were run. No real GGUF was loaded, no real tokens were generated, and no real model speed, RAM, VRAM, context or owner-hardware measurement is claimed.

## Direct CLI smoke tests

Using the locked release binaries:

- `target/release/jarvis --help`: passed and displayed all specialist configuration flags.
- `target/release/jarvis-inference-bench --help`: passed and retained explicit local server/model/key requirements and no-download/no-mock behavior.
- `target/release/jarvis --demo --once 'please find the synthetic report'`: passed through scripted intent to mock Search; output labelled synthetic data and made no activation or real-integration claim.
- `target/release/jarvis --port 9931`: rejected incomplete primary configuration with exit status `2` and the expected required-flags error.
- Complete specialist flags without a primary: rejected with exit status `2` before inspecting model files.
- Complete primary/specialist flags using the same port: rejected with exit status `2` and the distinct-port error before inspecting model files.

No smoke test downloaded a runtime or model, selected a quant, or started real inference.

## Current scripted/deterministic baseline

Command:

```bash
cargo build --release --locked --bins
target/release/jarvis-bench 2000
```

Fresh Linux-sandbox result:

| Measurement | Mean | p50 | p95 | Max |
|---|---:|---:|---:|---:|
| 2,000 deterministic mock-Search turns (µs) | 21.55 | 21.00 | 33.48 | 91.32 |
| 500 scripted-model no-op turns (µs) | 14.74 | 13.71 | 16.78 | 182.57 |

- Scripted provider: one load and 510 completions including warmups.
- After deterministic turns: resident 2,768,896 bytes; private resident 1,466,368; shared resident 1,302,528; private commit unavailable; virtual 71,135,232 bytes.
- After scripted model: resident 2,879,488 bytes; private resident 1,576,960; shared resident 1,302,528; private commit unavailable; virtual 71,270,400 bytes.
- Memory scope is the current process including its lazy shared watchdog thread, sampled through Linux status/smaps. No child process or inference is involved. Virtual size includes thread/runtime address-space reservations and is not resident RAM.

These are real measurements of deterministic/scripted code on this sandbox, not model inference, owner-hardware, Windows, RAM-budget, VRAM or gaming evidence.

## Real inference status

Implemented but not executed with a model:

- Independent primary and specialist registry entries with arbitrary user-supplied local GGUF paths; no quant or filename assumption.
- Direct child spawn with user-supplied binary/GGUF/key file and no shell, cloud fallback or downloads.
- Loopback bearer authentication, health/model/context validation, one slot, bounded logs and bounded cleanup.
- CPU-only device/operation placement; GPU Auto fails closed without per-process VRAM telemetry.
- Authority-aware JSON-schema intent completions, structured escalation, native-tool-call rejection and strict output/finish validation.
- Load/wall time, token/context, server tokens/s, CPU-time and explicit optional memory telemetry fields.
- `jarvis-inference-bench` real-only command with no scripted fallback.

Not established: actual LFM 3 1.7B or specialist GGUF loading, generated-token correctness, tool selection or escalation quality, real load time, real tokens/s, real model RAM/context consumption, unload reclamation, Vulkan/AMD behavior, dedicated/shared VRAM, Windows compatibility, offline network-blocked behavior, or owner-PC gaming impact.

## GitHub CI status

No `.github` workflow files existed at verification time. `gh pr checks 13 --repo heylyfe/LyfeOS` reported: `no checks reported on the 'vibe/jarvis-7c32a2' branch`. No CI success is claimed.

A minimal Rust workflow could run the locked check/test/Clippy/release commands above with `apps/jarvis` as its working directory. It has not been added because the repository currently has no CI conventions to match; adding one remains an owner decision.

## What does not work or is not verified

- Operational Search, Monitor, Explorer or Storage integration; all remain unmerged ports/adapters.
- Real ASR, TTS, wake word, audio devices, barge-in and bilingual speech accuracy.
- Windows compilation/execution and the `cfg(windows)` native launcher/memory sampling.
- DXGI/Windows available-memory/foreground telemetry and per-process VRAM accounting.
- Autonomous multi-step tool planning or automatic confidence/failure detection. Escalation reasons are model-declared and Core-controlled.
- Autonomous memory writes. Persistent memory is explicit-local-user-only and has no multi-process locking.
- Owner-hardware targets, packaging, installation, rollback and distribution license review.

## Next actions

1. Supply owner-approved pinned runtime and reviewed LFM 3 1.7B/specialist GGUFs; record exact paths, hashes, licenses, quants and all real benchmark output without committing model files.
2. Measure aggregate primary-plus-specialist residency before changing the default 1 GB budget; keep CPU fallback and fail closed on missing telemetry.
3. Add per-process AMD/Vulkan VRAM telemetry before enabling GPU offload; establish a Windows build/test environment.
4. Decide whether to adopt a minimal Rust CI workflow, then report only checks GitHub actually reports.
5. Connect Search first through its typed API; keep Monitor read-only and Argus MCP off without separate approval.
6. Put any Core/voice JSON endpoint change to the owner and voice agent before implementation; do not edit the voice branch from Core.
