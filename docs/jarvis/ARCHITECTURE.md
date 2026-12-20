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
- Conversation context is bounded to 32 messages/32 KiB and is not persisted. Audit history is bounded to 256 events and records categories rather than raw user input, memory text, or tool arguments. Persistent memory is a separate explicit-opt-in store, never an automatic conversation log.
- Tool cancellation is cooperative and bounded by a shared-scheduler watchdog with a 30-second default timeout. Parent cancellation remains distinct from timeout. Late results are verified but return an explicit uncertain-timeout error because side effects may have committed. Real inference cancellation terminates the isolated server child. Cancellation is not rollback.
- The real provider accepts only loopback connections, reads a user-supplied API-key file, verifies server health/model identity/context, disables web UI/agent/built-in tools, and rejects native model tool calls. Its JSON-schema proposal still passes through Core's independent intent parser and policy broker.
- Inference resource telemetry must be complete. Missing RAM/VRAM data is not zero and triggers refusal/eviction. CPU mode explicitly disables devices and operation offload; GPU Auto mode is refused until per-process VRAM telemetry exists.

## Components

| Module | Responsibility |
|---|---|
| `input.rs`, `router.rs` | Bounded input, heuristic language identification, deterministic bilingual routes and safety refusals |
| `context.rs` | Bounded local conversation history |
| `memory.rs` | Explicit-opt-in bounded persistent user memory with atomic replacement |
| `model.rs` | Provider trait, strict intent parser, multi-model residency and scripted test provider |
| `llama_server.rs` | Isolated real `llama-server` lifecycle, authenticated loopback HTTP, JSON-schema completions and inference telemetry |
| `diagnostics.rs` | Linux/Windows child process RAM and CPU-time sampling |
| `resource.rs` | Manual telemetry samples, pressure/hysteresis state machine and active budgets |
| `tool.rs` | Tool definitions, policy availability, confirmation lifecycle, dispatch and cooperative watchdog |
| `tools.rs` | Scoped file tools and Search/Monitor/launcher tool adapters |
| `security.rs` | Canonical root and link validation |
| `core.rs` | Lifecycle, orchestration, response generation, status and emergency stop |
| `audit.rs` | Bounded structured diagnostics |
| `voice.rs` | Streaming ASR/TTS traits and final-transcript entry point |
| `main.rs` | Interactive and one-shot text client with optional real CPU inference |
| `bin/jarvis-bench.rs` | Scripted/deterministic latency/RSS harness |
| `bin/jarvis-inference-bench.rs` | Real user-supplied server/GGUF load, token, context, RAM and CPU harness |

## Existing LyfeOS integration contracts

| System | Audited ref | Prototype boundary | Actual status |
|---|---|---|---|
| Search | `origin/feature/search` `1cd41bc` | `SearchPort` maps to typed `SearchRequest`/results and cancellation; activation remains a separate caller decision | Port and mocks only; not linked or merged |
| Storage/Search feed | `origin/feature/storage-search-live` `dc870984` | Future adapter may consume versioned read-only `LYFE-STORAGE-FEED 1` through Search rather than parsing the internal cache | Not implemented |
| Explorer | `origin/feature/explorer-p0p1` `e176ddad` | Future typed file-operation adapter; no module imported because no stable assistant library exists | Not implemented; simple scoped metadata/create-folder tools are independent prototype capabilities |
| Monitor | `origin/feature/monitor-argus-launcher` `d9842273` | `MonitorPort::latest` expects one fresh read-only sample; no duplicate polling | Port and mocks only; Argus MCP remains off |
| Voice | No `Jarvis-voice` ref present | `SpeechToText`, `TextToSpeech`, final `TranscriptionResult` | Contract and mocks only |

Unavailable adapters return `ToolUnavailable`; they never emulate success.

## Memory and tool runtime

`MemoryStore` is absent unless the caller explicitly supplies a file. `JarvisCore::remember` and `forget` are direct local-user operations, not registered tools, and normal turns never call them. Entries have monotonic IDs and timestamps, with 32-entry, 1,024-byte/512-character per-entry and 16 KiB total-text bounds. Full stores reject new writes rather than evicting silently. Versioned JSON is validated on load, including unknown fields, IDs and bounds.

Persistence writes and syncs a unique same-directory temporary file, renames any original to a backup, then renames the temporary file into place. Failed writes restore the prior in-memory state and attempt to restore the original file. New files use `0600` on Unix. The design does not provide multi-process locking or directory-fsync power-loss durability. Model context receives at most 4 KiB of actual serialized JSON from the newest entries, labelled as untrusted data. Memory audit details contain IDs/categories only.

`ToolRegistry::availability` reports registered tools and policy reasons; `definitions` filters model-visible tools to currently allowed ones. Adapter health remains a separate runtime concern. Execution uses a per-call cancellation token registered with one lazy global scheduler. The scheduler sleeps when idle and checks deadlines/parent cancellation while tasks are active. Fast calls cancel their registration without creating threads. A cooperative timeout stops compliant tools; an ignored cancellation returns late, is verified, and produces `Timeout` with possible-commit warning.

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

These are policy defaults, not measured hardware capabilities. `ResourceSample` is currently caller-supplied. DXGI, Windows commit/available memory, foreground classification and Monitor telemetry are not connected. Provider `shared_bytes` are summed and exposed but do not yet have an independent host-shared-memory cap. `ResourceUsage::reporting_complete` is mandatory: incomplete real-provider telemetry fails closed and causes eviction rather than being summed as zero.

## Real inference provider

`LlamaServerProvider` implements `ModelProvider` without linking a runtime into Core. The owner supplies the server binary, GGUF and API-key file. `StdProcessBackend` spawns the server directly with argument arrays, never a shell. The pinned server argument reference is `llama.cpp` commit `80d05b1e6341d6b2c40833417e9b9ce9ea82d3b7`.

The child receives explicit model/context/port/thread arguments, one inference slot, `--metrics`, `--no-webui`, `--no-agent`, `--no-context-shift`, and CPU-only `--device none --gpu-layers 0 --no-op-offload`. Built-in server tools and MCP remain disabled. Stdout/stderr are captured into a bounded 16 KiB operational log with API-key redaction and per-line limits.

The provider polls authenticated loopback `/health`, then validates `/props` model path, one slot, sleeping state and context capacity. Completion requests carry bounded conversation history and tool definitions, disable thinking where supported, and require the Core intent JSON schema. Native `tool_calls`, abnormal finish reasons, malformed JSON, oversized output, missing timings and missing Prometheus counters are errors. Cancellation, request timeout, transport errors, HTTP error status, invalid model output and telemetry failure during a completion all kill the child, because the server state is unknown and a timed-out request may still be generating; `ModelManager` reconciles providers that unload themselves on errors.

`InferenceTelemetry` records load/wall time, prompt/cache/generated/context tokens, server tokens/s and CPU utilisation where available. `diagnostics.rs` samples child memory through native APIs. Only private memory counts against the private budget: `RssAnon` on Linux and `PrivateUsage` (private commit) on Windows. File-backed pages, mainly the memory-mapped GGUF, are reported as `shared_bytes` (`RssFile + RssShmem` on Linux, working set minus private on Windows). RSS/peak RSS and working set are still reported as telemetry. If the private/shared split is unavailable, usage is incomplete and the governor fails closed. The admission estimate in `ModelSpec::estimated_private_bytes` still includes the full model file size, so admission remains conservative. CPU mode has no VRAM consumption by configuration. GPU Auto mode is refused because no per-process dedicated/shared VRAM sampler exists. Real model execution, Windows behavior, AMD/Vulkan offload and owner-hardware measurements remain unverified.

## Voice boundary

`docs/jarvis/VOICE-CONTRACT.md` defines JARVIS-VOICE-CONTRACT 1: session/audio/transcription formats, English/French identification, streaming order, backpressure, cancellation/barge-in, errors, TTS chunks and callbacks. Core accepts only final, supported-language, timestamp-valid transcripts. The voice agent owns session/segment matching and audio devices. No ASR/TTS engine is selected or included.

## Deliberate non-goals

No arbitrary OS command executor, elevation, silent destructive action, autonomous workflow, persistent capture, cloud fallback, model download, duplicate Search/Monitor/Explorer engine, or claim of Windows/AMD readiness.
