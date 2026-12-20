# JARVIS Core prototype architecture

Status: isolated owner-authorised prototype on a feature branch. Handoff v3 remains the architecture reference; the Explorer/Monitor/Search product gate is unchanged.

## Request flow

```text
Text or final transcription
  -> input validation and language hint/detection
  -> deterministic English/French router
  -> optional ModelProvider interpretation
  -> strict JSON intent parsing
  -> typed argument validation
  -> independent permission policy
  -> canonical path/context validation
  -> explicit confirmation when required
  -> structured tool execution
  -> postcondition/result verification
  -> deterministic action response
  -> bounded context and audit records
```

A model can propose only a tool call, response, or no-op. It cannot execute a tool, grant a permission, approve a confirmation, or supply the action-success response. Tool responses come from `ExecutionRecord` and `Verification`, not model prose. Direct model responses retain `RouteSource::Model` so callers can distinguish them from deterministic action results.

## Trust and security boundaries

- No shell tool is registered. `PermissionLevel::Destructive` is always denied. Launch and write are disabled by default and always require confirmation.
- Pending approvals have IDs and expiry, are consumed once, and revalidate current policy, arguments, path scope and target state. A failed approval is not blindly retried.
- Paths must be absolute, contain no parent-directory components or controls, and resolve inside an explicitly allowed canonical root. Symbolic links and Windows reparse points are rejected. New targets must not already exist.
- Disabled tools are denied before path-context probing. Allowed path tools validate context before confirmation and again during execution.
- Model JSON has a 16 KiB limit, strict fields and typed per-tool arguments. Unknown tools, extra fields, invalid limits and malformed containers are rejected.
- Search results and other external content are data, not instructions. Tool results are not automatically added to model context or activated.
- Launch receipts are `Unverified`: shell acceptance is not proof of a window/process postcondition. Monitor sensor accuracy is also not independently verified.
- Conversation context is bounded to 32 messages/32 KiB. Audit history is bounded to 256 events and records categories rather than raw user input or tool arguments. Neither is persisted by this prototype.
- Cancellation is cooperative. A side effect that already committed is still verified and reported; cancellation is not represented as rollback.

## Components

| Module | Responsibility |
|---|---|
| `input.rs`, `router.rs` | Bounded input, heuristic language identification, deterministic bilingual routes and safety refusals |
| `context.rs` | Bounded local conversation history |
| `model.rs` | Provider trait, strict intent parser, multi-model residency and scripted test provider |
| `resource.rs` | Manual telemetry samples, pressure/hysteresis state machine and active budgets |
| `tool.rs` | Tool definitions, policy broker, confirmation lifecycle and dispatch |
| `tools.rs` | Scoped file tools and Search/Monitor/launcher tool adapters |
| `security.rs` | Canonical root and link validation |
| `core.rs` | Lifecycle, orchestration, response generation, status and emergency stop |
| `audit.rs` | Bounded structured diagnostics |
| `voice.rs` | Streaming ASR/TTS traits and final-transcript entry point |
| `main.rs` | Interactive and one-shot text client |
| `bin/jarvis-bench.rs` | Reproducible latency/RSS harness |

## Existing LyfeOS integration contracts

| System | Audited ref | Prototype boundary | Actual status |
|---|---|---|---|
| Search | `origin/feature/search` `1cd41bc` | `SearchPort` maps to typed `SearchRequest`/results and cancellation; activation remains a separate caller decision | Port and mocks only; not linked or merged |
| Storage/Search feed | `origin/feature/storage-search-live` `dc870984` | Future adapter may consume versioned read-only `LYFE-STORAGE-FEED 1` through Search rather than parsing the internal cache | Not implemented |
| Explorer | `origin/feature/explorer-p0p1` `e176ddad` | Future typed file-operation adapter; no module imported because no stable assistant library exists | Not implemented; simple scoped metadata/create-folder tools are independent prototype capabilities |
| Monitor | `origin/feature/monitor-argus-launcher` `d9842273` | `MonitorPort::latest` expects one fresh read-only sample; no duplicate polling | Port and mocks only; Argus MCP remains off |
| Voice | No `Jarvis-voice` ref present | `SpeechToText`, `TextToSpeech`, final `TranscriptionResult` | Contract and mocks only |

Unavailable adapters return `ToolUnavailable`; they never emulate success.

## Model and resource management

`ModelManager` supports core and specialist providers. Loading checks estimated aggregate usage against the governor's actual active budget; reported usage is checked after loading and inference. Eviction is specialist-first, then other loaded models as required. Pressure and standby evict all. A 30-second default reload cooldown prevents load storms.

| State | Default private budget | Default total VRAM budget | Model behavior |
|---|---:|---:|---|
| Normal | 1,000,000,000 bytes | 6 GiB | Load on demand; loaded models may remain resident |
| Heavy app | 1,000,000,000 bytes | 4 GiB | Evict specialists; enforce aggregate budget |
| Gaming | 1,000,000,000 bytes | 2 GiB | Evict specialists; enforce aggregate budget |
| Pressure | 0 | 0 | Evict all and block inference |
| Standby | 0 | 0 | Evict all and block inference |

Dedicated and shared VRAM have separate caps as well as the total cap. State transitions use two-sample hysteresis, three-sample normal recovery and a 30-second recovery cooldown; pressure takes one sample. Resource eviction still runs when the originating request token is already cancelled.

These are policy defaults, not measured hardware capabilities. `ResourceSample` is currently caller-supplied. DXGI, Windows commit/available memory, foreground classification and Monitor telemetry are not connected. Provider `shared_bytes` are summed and exposed but do not yet have an independent host-shared-memory cap. No real provider telemetry or isolated worker process exists yet.

## Voice boundary

`docs/jarvis/VOICE-CONTRACT.md` defines JARVIS-VOICE-CONTRACT 1: session/audio/transcription formats, English/French identification, streaming order, backpressure, cancellation/barge-in, errors, TTS chunks and callbacks. Core accepts only final, supported-language, timestamp-valid transcripts. The voice agent owns session/segment matching and audio devices. No ASR/TTS engine is selected or included.

## Deliberate non-goals

No arbitrary OS command executor, elevation, silent destructive action, autonomous workflow, persistent capture, cloud fallback, model download, duplicate Search/Monitor/Explorer engine, or claim of Windows/AMD readiness.
