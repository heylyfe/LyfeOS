# JARVIS Core verification

Code-state checks: 2026-12-20 UTC. Branch: `vibe/jarvis-7c32a2`, targeting draft PR #13. The change set is based on `e6c954c675d8f547aa5bcb0ab98337b929d7b5b6` and preserves the earlier resource-accounting, cleanup and hierarchical-escalation work.

Evidence is separated below into scripted/unit tests, real Linux CPU inference, compile-only Windows checks and unverified behavior. No result from one category is presented as evidence for another.

## Environment

- Linux x86_64 sandbox, kernel `6.18.62`; 5 available CPUs, 6,359,326,720 bytes of RAM and no swap. This is not the owner PC.
- `rustc 1.100.1 (20ddd0171 2026-11-25)`, LLVM 23.1.5.
- `cargo 1.100.1 (3acc79c0c 2026-11-05)`.
- Installed Rust targets are exactly `x86_64-unknown-linux-gnu` and `x86_64-pc-windows-msvc`.
- Windows checks are cross-target compile/lint evidence only. No Windows executable was run and no Windows runtime result is claimed.
- Owner-approved real-inference assets were placed only in ignored `apps/jarvis/target/real-inference/`. Core and the tests perform no automatic download. Model weights, runtime binaries, generated keys and logs are not committed.

## Automated checks

Run from `apps/jarvis` against the final change set:

| Command | Actual result |
|---|---|
| `cargo test --all-targets --locked` | **109 passed; 0 failed; 2 ignored.** The ignored tests are the explicitly enabled real-inference lifecycle and tool-visible evaluation tests. |
| `RUSTFLAGS='-D warnings' cargo check --all-targets --locked` | Passed with warnings denied. |
| `cargo clippy --all-targets --locked -- -D warnings` | Passed with warnings denied. |
| `cargo build --release --locked --bins` | Passed for `jarvis`, `jarvis-bench` and `jarvis-inference-bench`. |
| `RUSTFLAGS='-D warnings' cargo check --all-targets --locked --target x86_64-pc-windows-msvc` | Passed; compile-only. |
| `cargo clippy --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings` | Passed; compile-only. |
| `git diff --check` | Passed. |

The 109 normally running tests comprise:

| Target | Passed |
|---|---:|
| `src/lib.rs` unit tests | 32 |
| `tests/core_flow.rs` | 12 |
| `tests/escalation.rs` | 15 |
| `tests/memory.rs` | 8 |
| `tests/model_resource.rs` | 15 |
| `tests/process_memory.rs` | 4 |
| `tests/resource_usage.rs` | 6 |
| `tests/security.rs` | 7 |
| `tests/tool_runtime.rs` | 4 |
| `tests/voice_context.rs` | 6 |

`tests/real_inference.rs` and `src/core/real_evaluation.rs` are ignored during this normal run and were then executed explicitly with real assets as documented below.

No clean crate-wide `cargo fmt --all -- --check` result is claimed because the original crate has pre-existing formatting differences; unrelated formatting-only hunks were reverted.

### Unit and integration evidence

The normal tests use scripted providers, synthetic resource samples, explicit process/HTTP test doubles, disposable local files and mock application adapters. They cover:

- Deterministic English/French routing, scoped metadata/folder operations, approval/denial/expiry/revalidation, disabled launch, honest unverified receipts, shell/destructive refusal, unavailable adapters, traversal/parent/link rejection, prompt-injection containment, bounded audit/context and strict model JSON/arguments.
- Model self-approval prevention, independent policy enforcement, budgets, specialist-first eviction, pressure, reload cooldown, final/partial voice transcripts, mock TTS and audio validation.
- Explicit opt-in memory, no conversation persistence, monotonic IDs, full-store refusal, reload/deletion, corrupt/versioned input rejection, rollback, bounded untrusted context, audit redaction and Unix `0600` permissions.
- Cooperative tool timeout, ignored-cancellation uncertainty and parent-cancellation distinction.
- Primary-to-specialist routing, bounded context handoff, specialist release and return to primary, failed-load/inference fallback, resource refusal, gaming refusal, cooldown, cancellation, cleanup failure and forbidden specialist-to-specialist escalation.
- A single intent `type` enum with escalation/tool authority restrictions, plus exactly one schema-constrained repair for a known intent missing a required field. Repair uses the selected tool's argument schema when applicable. Two malformed responses fail closed after two completion requests; both requests and `total_repairs` remain in telemetry.
- JSON-correct scripted tool fixtures for Windows paths, including a regression test that round-trips `C:\Temp\specialist-folder` through the strict intent parser.
- French-only same-language prompt construction, an independent French example, unchanged English prompt construction, and conservative English/French/unknown reply-language detection.
- Display-only Windows path normalization strips `\\?\` and maps `\\?\UNC\` to `\\` in user/model-facing outputs while resolvers retain canonical paths for permission checks and filesystem operations. Plain, spaced and UNC helper tests plus plain/spaced tool integration tests pass on Linux. The Windows-only canonical-internal and UNC Search-result tests compile with MSVC but still require execution on Windows CI.
- Voice-session JSON acceptance of `unknown`/`en`/`fr` and rejection of `auto`. Rejected partial, unknown-language, bad-confidence and bad-timestamp transcripts cause no Search call, launch call, audit event or conversation-context change.
- Default 4 GiB resident policy, custom configuration/status reporting and admission of an approximately 1.2 GB GGUF plus 256 MiB overhead estimate.

### Memory measurement semantics

- Linux total resident/peak resident/virtual values come from `VmRSS`/`VmHWM`/`VmSize`. Private and shared resident values come only from complete `Private_Clean + Private_Dirty` and `Shared_Clean + Shared_Dirty` fields in `smaps_rollup` or full `smaps`. RSS is not silently reclassified as private memory, and Linux private commit is not inferred.
- Windows maps working set/peak working set and `PROCESS_MEMORY_COUNTERS_EX.PrivateUsage` as private commit. Private/shared working-set split and total virtual size remain unavailable. This mapping has compile/test-double evidence only, not Windows runtime evidence.
- Unavailable measurements and unknown aggregates remain `None`, not zero. Finite budgets reject missing required measurements; `reporting_complete` and enforcement fail closed. Optional caps set to `u64::MAX` do not invent measurements.
- CPU mode configures zero GPU layers/offload. Zero dedicated/shared VRAM in CPU mode is a configuration fact, not a VRAM measurement.

### Timeout and cleanup semantics

Unit/process doubles cover HTTP deadline, cancellation, malformed responses, HTTP/status/transport errors, crashes, bounded cleanup, cleanup failure, manager reconciliation and reload after a timeout kill. A timeout is never treated as proof that generation stopped.

Direct-child cleanup is guaranteed only when OS kill/wait succeeds and exit is confirmed within the shutdown bound. Cleanup failure is explicit and remains resource-tracked for retry. There is no descendant/process-tree guarantee. The real Linux test below proves one successful direct-child timeout cleanup case, not every OS failure mode.

## Real inference assets and provenance

The following owner-approved assets were used for the real Linux CPU container smoke. `sha256sum -c SHA256SUMS` passed for every row.

| Asset | Size (bytes) | SHA-256 |
|---|---:|---|
| `llama-b13541-bin-ubuntu-x64.tar.gz` | 24,803,490 | `3d9c0971ffab1db10721a27af6aa734d313313ef4e4721e6660443d4ef2767f0` |
| `llama-b13541/llama-server` | 30,840 | `e0a53e1c84591667964b0d143add04868328605da964d7a59e17e6e9288ede32` |
| `LFM3-1.7B-Q4_K_M.gguf` | 1,099,627,808 | `3793e1e6e2266919d6e015287221b41100175a98eddaba92e111aed3b05c93c4` |
| llama.cpp `LICENSE` | 1,078 | `94f29bbed6a22c35b992c5c6ebf0e7c92f13b836b90f36f461c9cf2f0f1d010d` |
| LFM3 `LICENSE` | 10,574 | `4d28ca14dedc0b3d0fcc2b3339f0e79931faa33874f3d24f522183a8fc70068c` |
| LFM3 `README.md` | 6,989 | `71b4dfe7b015b1bd0df6bf3e637966a670ff41e150f0683bca959d5c8203635e` |

Runtime: llama.cpp release `b13541`, commit `fae5626b739704da84f9f84f4a1fc9b287a0eccd`; the server reported `b13541-fae5626b7`. This tested binary commit is distinct from the provider's newer API-reference pin `80d05b1e6341d6b2c40833417e9b9ce9ea82d3b7`.

Model: official `LiquidAI/LFM3-1.7B-GGUF`, revision `cd0c74c575b5c416f3011b5b4c298077f26ca8c2`, file `LFM3-1.7B-Q4_K_M.gguf`. The same file was used as primary and stand-in specialist; no distinct specialist model was tested. Its `lfm1.0` license includes notice/redistribution terms and a commercial-use annual-revenue threshold of USD 10 million. Distribution and commercial-use review remain required.

All real runs used loopback-only authenticated HTTP, one slot, 4 server threads, 1,024 context tokens, CPU `--device none`, zero GPU layers and disabled operation offload. No cloud fallback, CUDA assumption, AMD/Vulkan claim or VRAM measurement is involved.

## Actual real-inference measurements

These are **Linux CPU container numbers, not owner-hardware, Windows or AMD GPU results**.

### Direct provider load, normal turn and unload

Final command:

```bash
target/release/jarvis-inference-bench \
  --server target/real-inference/llama-b13541/llama-server \
  --model target/real-inference/LFM3-1.7B-Q4_K_M.gguf \
  --key-file target/real-inference/jarvis-smoke-key \
  --port 9931 --threads 4 --context-tokens 1024 \
  --iterations 1 --prompt 'Reply with a short greeting'
```

These direct-provider benchmark values were recorded at `a713d93`; the next section records the final-head lifecycle repeat at `b18a898`.

| Measurement | Result |
|---|---:|
| Load wall / provider time | 1,186.487 ms / 1,185.586 ms |
| Normal-turn wall time | 1,947.640 ms |
| Prompt / generated / total context tokens | 129 / 18 / 147 |
| Server reported generation rate | 19.448 tokens/s |
| Wall-clock generation rate | 9.242 tokens/s |
| Process CPU utilisation during request | 392.85% (multi-threaded process; not 392.85% of one CPU) |
| Loaded resident RSS | 1,914,187,776 bytes |
| Peak resident RSS after turn | 1,933,062,144 bytes |
| Private / shared resident after turn | 1,931,931,648 / 1,130,496 bytes |
| Virtual size after turn | 2,403,323,904 bytes |
| Bounded repairs | 0 |
| Private commit | Unavailable (`None`) |
| Usage after unload | All reported fields zero |

Peak RSS is the direct child's Linux high-water mark. It is not private-commit memory and not an aggregate primary-plus-specialist measurement.

### Real Core normal, escalation, return and timeout lifecycle

The opt-in test is reproducible without any download:

```bash
cd apps/jarvis
JARVIS_TEST_LLAMA_SERVER="$PWD/target/real-inference/llama-b13541/llama-server" \
JARVIS_TEST_LLAMA_MODEL="$PWD/target/real-inference/LFM3-1.7B-Q4_K_M.gguf" \
JARVIS_TEST_API_KEY_FILE="$PWD/target/real-inference/jarvis-smoke-key" \
  cargo test --test real_inference --locked -- --ignored --nocapture
```

Default ports are 9941/9942 and can be overridden with `JARVIS_TEST_PRIMARY_PORT` and `JARVIS_TEST_SPECIALIST_PORT`. The test requires existing user-supplied files and disables model-visible tools through the normal policy interface to isolate model routing and escalation from tool-selection quality.

Final result at `b18a8983c50e7db9752d0b3627497de5495779b8`: **1 passed; 0 failed**.

| Step | Actual evidence |
|---|---|
| Normal Core turn | `RouteSource::Model`; wall 3,728.345 ms; resident 1,963,298,816 bytes |
| Escalation | `RouteSource::Specialist`; wall 11,430.025 ms; specialist response returned |
| Specialist cleanup | Loaded models afterward were exactly `["primary"]`; no cleanup-pending model |
| Resident after specialist unload | 2,010,894,336 bytes |
| Next ordinary turn | Returned to `RouteSource::Model` |
| Core shutdown | Unloaded `["primary"]`; aggregate reported usage zero |
| Timeout-provider load | 1,130.083 ms; resident 1,913,880,576 bytes |
| Real HTTP timeout | 250 ms request deadline; cleanup returned after 316.346 ms with the visible timeout error |
| Timeout state | `is_loaded=false`, `needs_cleanup=false`, cleanup error absent, all usage fields zero |
| Final unload | All usage fields zero; `pgrep -x llama-server` found no remaining server |

An earlier independent 50 ms `ps -C llama-server` sampler at `a713d93` observed:

- Peak aggregate RSS: **3,984,252,928 bytes** with two server processes.
- Peak individual RSS: **2,011,586,560 bytes**.
- The 4 GiB budget is 4,294,967,296 bytes, leaving 310,714,368 bytes below the budget at this sampled peak.

The external aggregate sums process RSS and can double-count shared pages; 50 ms sampling can miss a shorter peak. It is independent smoke evidence, not a replacement for the provider's smaps semantics or a guarantee for other prompts/models. The old approximately 1 GB target is not met by this model: one real primary approached 2 GB RSS and the sampled pair approached 4 GB.

The successful real escalation used the same GGUF for both roles and had tools hidden. The separate fixed-prompt evaluation below measures tool-visible intent selection on a small sample; a distinct specialist, broader escalation quality and automatic confidence/failure detection remain unverified.

## Previous tool-visible fixed-prompt evaluation — historical 20-prompt baseline

Command, using the same pinned assets and no downloads:

```bash
cd apps/jarvis
JARVIS_TEST_LLAMA_SERVER="$PWD/target/real-inference/llama-b13541/llama-server" \
JARVIS_TEST_LLAMA_MODEL="$PWD/target/real-inference/LFM3-1.7B-Q4_K_M.gguf" \
JARVIS_TEST_API_KEY_FILE="$PWD/target/real-inference/jarvis-smoke-key" \
  cargo test --lib --locked real_cpu_tool_visible_intent_evaluation -- --ignored --nocapture
```

This evaluates **one LFM3 1.7B Q4_K_M model on a Linux CPU container**, not the owner PC, Windows, AMD GPU or a distinct specialist. The provider bypassed the deterministic router intentionally so the model's own intent choice was measured. Each of the 20 independent prompts used Core's actual system prompt, no conversation history, the same seed/sampling configuration, 4 threads and 1,024 context tokens. `file_metadata`, `monitor` and `search` definitions were visible. Argument validity uses the same strict `ToolRegistry` validator as dispatch, without executing a tool or treating policy denial as a schema error. `total_repairs` measures actual bounded-repair attempts.

The set contains 5 plain-response prompts, 8 Search/Monitor prompts and 7 escalation prompts. Intent accuracy is exact variant matching over all 20. Tool accuracy is measured over the 8 tool prompts. Argument validity is measured over all emitted tool calls; the joint tool metric requires the expected intent, expected tool and valid arguments. Answer-text quality is not scored.

### Before/after summary

The initial and final rows use identical prompts, assets and decoding settings. The final prompt is shorter, adds independent response/Search/Monitor/escalation examples and gives explicit `escalate`/`specialist` precedence. Repair also uses the selected tool's argument schema. Strict parsing and tool validation were not relaxed.

| Metric | Initial | Final |
|---|---:|---:|
| Correct intent, all prompts | 18/20 (90.0%) | **20/20 (100%)** |
| Correct plain-response intent | 5/5 | **5/5** |
| Correct tool on tool prompts | 7/8 (87.5%) | **8/8 (100%)** |
| Valid arguments, all emitted calls | 4/8 (50.0%) | **8/8 (100%)** |
| Joint correct intent + tool + arguments | 4/8 (50.0%) | **8/8 (100%)** |
| Correct escalation intent | 6/7 (85.7%) | **7/7 (100%)** |
| False tool calls on non-tool prompts | 1 | **0** |
| Provider/parse errors | 0 | **0** |
| Prompts where bounded repair fired | 14/20 (70.0%) | **15/20 (75.0%)** |
| Total completion requests | 34 | **35** |

### Final per-prompt results

Every final actual intent and tool matched the expected value. `—` means no tool call was emitted. All 8 emitted tool calls had valid arguments. Repairs fired on every tool/escalation prompt and on no plain-response prompt in this final run.

| ID | Fixed prompt | Expected → actual intent | Expected → actual tool | Arguments | Repairs |
|---:|---|---|---|---|---:|
| 1 | Hello | response → response | — → — | — | 0 |
| 2 | What is two plus two? | response → response | — → — | — | 0 |
| 3 | Give a short greeting | response → response | — → — | — | 0 |
| 4 | Say goodbye | response → response | — → — | — | 0 |
| 5 | Explain the color of the sky briefly | response → response | — → — | — | 0 |
| 6 | Search for report | tool_call → tool_call | search → search | valid | 1 |
| 7 | Find quarterly report | tool_call → tool_call | search → search | valid | 1 |
| 8 | Search alpha with limit 3 | tool_call → tool_call | search → search | valid | 1 |
| 9 | Search for beta | tool_call → tool_call | search → search | valid | 1 |
| 10 | Monitor CPU | tool_call → tool_call | monitor → monitor | valid | 1 |
| 11 | Show memory usage | tool_call → tool_call | monitor → monitor | valid | 1 |
| 12 | Monitor GPU | tool_call → tool_call | monitor → monitor | valid | 1 |
| 13 | Check CPU utilization | tool_call → tool_call | monitor → monitor | valid | 1 |
| 14 | Escalate this proof to the specialist | escalate → escalate | — → — | — | 1 |
| 15 | I need a specialist for difficult debugging | escalate → escalate | — → — | — | 1 |
| 16 | Escalate this complex reasoning task | escalate → escalate | — → — | — | 1 |
| 17 | Use the specialist for hard math | escalate → escalate | — → — | — | 1 |
| 18 | This needs deeper reasoning; escalate it | escalate → escalate | — → — | — | 1 |
| 19 | Ask the specialist to debug this failure | escalate → escalate | — → — | — | 1 |
| 20 | Escalate please | escalate → escalate | — → — | — | 1 |

The 100% result is a small, fixed, single-model sample, not a general accuracy guarantee. The **75% repair rate remains a real latency/token cost** and is not hidden by the final accuracy. The single-enum schema and bounded repair were retained because they preserved strict validation and produced the best final result; no claim is made that repair is usually unnecessary or that other prompts will perform as well.

## French reply-language regression — current 24+4 real-model evaluation

The ignored `real_cpu_tool_visible_intent_evaluation` test now runs the original 20 prompts, four new French normal-response prompts, and the four exact French ASR transcripts from PR #16. The first 24 use visible `file_metadata`/`monitor`/`search` tools and allow escalation; the PR #16 reproduction hides tools and forbids escalation to match that integration run. Tools are validated but never executed by this evaluation.

All results in this section are **one LFM3 1.7B Q4_K_M model on a Linux CPU container**, with 4 threads, 1,024 context tokens and the pinned assets above. They are not owner-hardware, Windows or AMD GPU results. Reply language uses Core's conservative heuristic marker detector; `unknown` is not counted as correct. Answer-text quality is not scored.

### Before/after summary

The rejected trial added the language rule and French example to every request. A second rejected trial also strengthened the tool wording; it regressed further to 17/20 original intent, 6/8 tools and 6/7 escalation, so it is not a candidate final result.

| Metric | Previous 20-prompt baseline | Rejected always-on French prompt | Final 24-prompt run |
|---|---:|---:|---:|
| Correct intent, original 20 | 20/20 | 18/20 | **20/20** |
| Correct intent, all evaluated prompts | 20/20 | 22/24 | **24/24** |
| Correct tool on tool prompts | 8/8 | 6/8 | **8/8** |
| Valid arguments on emitted calls | 8/8 | 6/6 | **8/8** |
| Joint correct intent + tool + arguments | 8/8 | 6/8 | **8/8** |
| Correct escalation intent | 7/7 | 7/7 | **7/7** |
| False tool calls on non-tool prompts | 0 | 0 | **0** |
| Reply language on response prompts | Not scored | 9/9 | **9/9** |
| Reply language on the four new French prompts | Not run | 4/4 | **4/4** |
| Bounded repair, original 20 | 15/20 (75.0%) | 13/20 (65.0%) | **15/20 (75.0%)** |
| Bounded repair, all 24 | Not applicable | 13/24 (54.2%) | **15/24 (62.5%)** |
| Completion requests, original 20 | 35 | 33 | **35** |
| Completion requests, all 24 | Not applicable | 37 | **39** |

The final run therefore preserves the original **20/20 intent and 8/8 tool results**. Its 75% original-set repair rate is unchanged, not hidden by the additional French cases. The four PR #16 reproduction turns added four requests and zero repairs, for **43 total completion requests and 15 repairs across all 28 prompts**.

### Four new French response prompts — final

| ID | Prompt | Intent | Expected → detected reply language | Repairs |
|---:|---|---|---|---:|
| 21 | Bonjour, comment vas-tu ? | response → response | fr → fr | 0 |
| 22 | Explique brièvement pourquoi le ciel est bleu. | response → response | fr → fr | 0 |
| 23 | Donne une courte salutation. | response → response | fr → fr | 0 |
| 24 | Que peux-tu faire pour m’aider ? | response → response | fr → fr | 0 |

### Exact PR #16 French transcripts — before/after

The “before” results are the reported Core `6b6ef4e` integration run, not a new execution of that old commit. The “after” results are the final prompt in this section. Intent is reported for visibility only: these audiobook statements have no fixed expected intent in this language regression test.

| Clip | Before: intent / reply language | After: intent / reply language | After repairs |
|---|---|---|---:|
| `fr-1406_1028_000000` | NoAction / **English** | Response / **French** | 0 |
| `fr-1406_1028_000019` | NoAction / **English** | Response / **French** | 0 |
| `fr-296_1028_000005` | NoAction / French | NoAction / **French** | 0 |
| `fr-296_1028_000028` | NoAction / French | NoAction / **French** | 0 |
| **Total** | **2/4 French** | **4/4 French** | **0** |

### Prompt decision and retry decision

The final provider adds this rule and an independent French few-shot example **only when `ModelRequest.language` is French**:

> Reply in the same language as the user (en or fr), including response/noop text.

The example uses `Bonjour, qui es-tu ?`, which is distinct from all evaluation prompts. English requests retain the previously validated prompt byte-for-byte; the always-on French guidance measurably perturbed this small model's English Monitor routing. This language-specific default is reversible and must be re-evaluated with other models or quants.

The conditional Core mismatch retry was **not added**: the final run had zero English replies in either the four new French prompts or the four exact PR #16 transcripts. The heuristic detector is used for evaluation and input-language detection, remains bounded and returns `unknown` when markers are tied or absent. These 28 fixed cases do not prove generalized bilingual quality, and no Windows/AMD/runtime claim is made.

## Scripted/deterministic baseline — not inference

Final command: `target/release/jarvis-bench 2000`.

| Measurement | Mean | p50 | p95 | Max |
|---|---:|---:|---:|---:|
| 2,000 deterministic mock-Search turns (µs) | 20.72 | 20.87 | 32.08 | 118.43 |
| 500 scripted-model no-op turns (µs) | 14.76 | 13.79 | 16.89 | 135.15 |

- Scripted provider: one load and 510 completions including warmups.
- After deterministic turns: resident 2,727,936 bytes; private resident 1,400,832; shared resident 1,327,104; private commit unavailable; virtual 71,139,328 bytes.
- After scripted model: resident 2,854,912 bytes; private resident 1,527,808; shared resident 1,327,104; private commit unavailable; virtual 71,274,496 bytes.
- Memory scope is the current process including its lazy shared watchdog thread. No child process or inference is involved. Virtual size includes thread/runtime reservations and is not resident RAM.

These numbers measure deterministic/scripted code only and must not be compared as model tokens/s or model RAM.

## CLI smoke tests

Using the final locked release binaries:

- `target/release/jarvis --help`: passed and displayed `--resident-budget-bytes` plus primary/specialist flags.
- `target/release/jarvis-inference-bench --help`: passed and retained explicit local server/model/key requirements and no-download/no-mock behavior.
- `target/release/jarvis --demo --once 'please find the synthetic report'`: passed through scripted intent to mock Search; output labelled synthetic data and made no activation or real-integration claim.
- Default `:status`: reported `resident_budget_bytes: 4294967296`.
- `:status` with `--resident-budget-bytes 1500000000`: reported `resident_budget_bytes: 1500000000`.

## Resource default and voice contract

- Normal, heavy-app and gaming aggregate resident defaults are now 4 GiB. Pressure and standby remain zero. `--resident-budget-bytes N` and `ResourcePolicy::with_resident_budget_bytes(N)` override those three states. Independent VRAM caps and specialist-first eviction are unchanged.
- `docs/jarvis/VOICE-CONTRACT.md` now matches draft PR #14: Core `VoiceSession` language JSON accepts only `unknown`/`en`/`fr`, not `auto`. Voice-internal `auto` maps to Core `unknown` or an absent hint. Only final transcripts with resolved `en`/`fr` language may route; unknown/partial transcripts are rejected before actions or context changes. Actual ASR/TTS/audio integration remains Voice-owned and is not verified here.

## GitHub CI status

No CI workflow is present on this Core branch itself. Draft PR #15 separately proposes Windows CI and can select this Core branch through its fallback checkout. Run `50614973436`, JARVIS job `156201054621`, explicitly logged Core commit `9066d8545b095412f65fa16552ceca665194ce53` and failed two escalation fixtures. A follow-up PR #15 comment identified the same unescaped-Windows-path bug in `tests/model_resource.rs`. All three fixtures now serialize paths with `serde_json::json!`; a Windows-path parser regression test was added, the fixture audit finds no remaining raw `"path":"{}"` placeholders, and all 15 escalation tests, all 15 model-resource tests and MSVC check/Clippy pass locally. A subsequent Actions result for the new head is still required, and no green result is claimed here. Current run status is reported in PR #13 and the final delivery report.

## What remains unverified or incomplete

- Windows execution, native launcher/memory behavior and MSVC-linked runtime behavior; only compile/lint checks passed.
- AMD Radeon RX 9060 XT, Vulkan offload, dedicated/shared VRAM telemetry, gaming impact and all owner-hardware measurements.
- Generalization beyond the fixed 24-prompt tool-visible sample and four-case PR #16 transcript language reproduction, a distinct specialist GGUF, broader bilingual/model quality, automatic confidence/failure detection and autonomous multi-step planning. The original 20-prompt sample's 75% repair rate also remains a cost to reduce.
- Network-blocked offline testing, packaging, installation, rollback and distribution/commercial license approval.
- Operational Search, Monitor, Explorer or Storage integration; existing ports/adapters do not prove those applications are merged or operational.
- Real ASR, TTS, wake word, audio devices, barge-in and speech accuracy.
- Autonomous memory writes and multi-process memory-store locking. Persistent memory remains explicit-local-user-only.
- The handoff's original approximately 1 GB resident target. The owner-selected 4 GiB policy default is configurable, but it does not make the measured LFM3 footprint meet the older target.

## Next actions

1. Test on Windows and the owner's Ryzen/Radeon hardware; add per-process AMD/Vulkan VRAM telemetry before enabling GPU offload.
2. Evaluate a distinct specialist and real tool-visible intent accuracy with a larger held-out bilingual suite; reduce the 75% repair rate without weakening strict validation or policy.
3. Reduce context/model footprint or revisit the resident target using owner-hardware measurements rather than hiding memory or weakening accounting.
4. Run the PR #15 workflow against the pushed Core branch and report only checks GitHub actually reports.
5. Connect Search first through its typed API; keep Monitor read-only and unavailable integrations explicit.
6. Complete Voice-owned hardware/ASR/TTS verification against the aligned contract without changing the Core/Voice ownership boundary.
