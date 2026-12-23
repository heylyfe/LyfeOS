# Automation core design

Status: a window (see below) over a core prototype with isolated workers, three built-in file actions, shareable dry-run-only recipe libraries with optional Ed25519 identity signatures, identity-checked undo receipts, and six logical idea planners with fake adapters. JARVIS can propose and read back dry runs only. No desktop automation, general shell, network access, elevation, autonomous execution, or real idea adapter is included.

## Window, macros and routines

`apps/automation/app` is the window; `apps/automation/macros` holds what a macro is, without any Windows code, so JARVIS can read names too. Safety rules and limits are in [the app's README](../../apps/automation/app/README.md).

- **Macros** replay the user's own mouse and keyboard. They are outside this core: they have no typed actions, no permissions and no undo. Only the user can record one, with the button, the hotkey, or by saying "watch me do ..." to JARVIS and then yes. They play after a press, a hotkey, or a yes to JARVIS.
- **Routines** are `Plan`s of the built-in open, copy and move actions. The window shows the whole dry run, and its Yes is the approval. Each step runs in `automation-worker`. The audit log is `%APPDATA%\LyfeOS\Automation\history.txt`.

The rest of this document is about the core only.

## Goal and non-goals

The automation core executes a finite, ordered plan only after explicit user approval. A user or host defines the trigger and every action in advance. The core does not infer intent, watch for events, generate actions, or expand permissions.

Non-goals:

- No schedules, listeners, file watchers, hotkey hooks, game monitors, sensor drivers, or autonomous triggers. Typed schedule/detector inputs in `IDEAS.md` only propose plans for separate approval.
- No loops, conditional branches, dynamic action generation, or planner-selected execution.
- No general shell, arbitrary process execution, broad file access, clipboard access, credentials, elevation, or UI injection.
- No implicit continuation, automatic retry, or automatic undo after failure.
- No security boundary against a malicious host, worker executable, or in-process caller. The host must protect the composition root, approval authority, stop-reset authority, policies, and launchers.

Children inherit the host user's operating-system privileges. Exact-resource permissions constrain this core's behavior; they are not reduced OS tokens or a sandbox. A future deployment needing hostile-code isolation must add OS-level sandboxing separately.

## Explicit triggers

`Plan` contains one `Trigger`. `TriggerKind` is limited to `Manual` and `UserDefined`. A user-defined trigger is data, not a subscription. The core has no event loop and never decides that a trigger occurred. The trusted host authenticates the user gesture, presents the dry run, obtains consent, and supplies the resulting single-use approval. Model output, screen text, and web content cannot satisfy this requirement.

The optional `network-trigger` feature can map a read-only gaming health transition into `UserTrigger { source: "network.gaming", event: "entered-unstable" | "entered-bad" | "recovered-good" }`. `NetworkHealthTrigger` only reads `GamingHealthSource`; it cannot poll a probe or select a target. The first valid snapshot and all unknown/stale snapshots emit nothing, and only a later edge into the configured state emits an event. The host must still create the plan, dry-run it, and obtain explicit approval; this feature adds no listener, action, network permission, or autonomous execution.

## Plan model and dry run

A `Plan` has a stable ID, name, trigger, and bounded `Vec<Action>`. Each `Action` contains an ID, registered kind, exact `Permission`, typed `Value` inputs, and a human-readable reason. Limits remain 32 actions, 32 input fields, 32 collection items, four input levels, and 4096 characters per text value.

`AutomationApi::dry_run` calls only side-effect-free `ActionPolicy` methods. It never calls `WorkerLauncher::launch`. Every planned action appears in order with its complete input, reason, requested permission, allow/deny decision, and, when valid, an `ActionPreview` containing a summary and undo notes. `DryRunReport::render_text` formats those details for people and JARVIS reviewers without launching work. Global issues cover the plan, trigger, active run, and emergency stop. An allowed report still requires explicit approval.

## Policies, permissions, and approval

The immutable registry binds each action kind to an `ActionPolicy` and a `WorkerLauncher`:

- `ActionPolicy::required_permission` computes the exact capability and resource from the typed action.
- `ActionPolicy::describe` returns dry-run output and undo notes without side effects.
- `WorkerLauncher` only starts and communicates with a worker.

`Permission` uses exact capability and resource equality. Wildcards and inherited grants are rejected. Built-ins encode canonical UTF-8 paths as a JSON array in the resource string, avoiding ambiguous path concatenation. Non-UTF-8 resolved paths are rejected.

`ApprovalAuthority` remains separate from execution callers. Approval is single-use and bound to the complete plan plus one grant per action ID, kind, and exact permission. Every action needs a grant. Start and dispatch revalidate the plan and current policy result. The child independently recomputes and verifies the built-in permission immediately before side effects, limiting dry-run/approval/dispatch time-of-check/time-of-use gaps. Filesystem races are still handled with no-overwrite primitives.

## JARVIS dry-run-only adapter

`JarvisCoreAdapter` exposes only `propose_plan`, through both an inherent method and the object-safe `JarvisPlanner` trait. Its `Api` field is private and has no accessor. It has no start, cancel, emergency-stop, approval, handler-registration, audit-reading, or stop-reset method.

The host-only `AutomationApi` retains execution and stop operations. `PlanApprover` and `EmergencyStopReset` are separate capability traits implemented by `ApprovalAuthority` and `SafetyController`. A compile-time `static_assertions` test proves `JarvisCoreAdapter` implements none of `AutomationApi`, `PlanApprover`, or `EmergencyStopReset`; a runtime test proves proposals produce only dry-run audit events and no worker calls.

`JarvisFrontEnd` adds only proposal and `JarvisRecipeSummary::read_aloud` generation. Summaries list every action, reason, exact permission, decision, undo note, signature warning, and the fact that nothing ran. `ApprovalUiPort` belongs to the host UI, not JARVIS. A second compile-time test proves `JarvisFrontEnd` also lacks execution, approval, and reset traits; a fake-UI test records read-back before UI approval before any fake effect.

This is capability separation, not a sandbox. An out-of-process JARVIS connection must use authenticated per-user IPC and serialize only the planner operation and typed plan/report types. Approval and run IDs are not worker protocol messages.

## Isolated action workers

Every approved side-effecting action uses one new child process. In-process `ActionHandler` dispatch has been removed. The host explicitly supplies the worker executable path; the core does not search for or download executables. `automation-worker` is the production built-in worker. `automation-fake-worker` exists only with the `test-workers` feature.

The protocol is one versioned JSON request and one JSON response per child, over stdin/stdout, with a 64 KiB message cap. A request contains only the protocol version and one typed `Action`. Responses contain either `ActionOutput` or an error string. Stderr is null. Protocol/setup failures kill the child and fail the action. Trusted workers must respond before exiting and must not share protocol handles with descendants. If a worker exits without a response while a descendant keeps stdout open, missing-response detection can block until cancellation; this known limitation is not claimed to be safe.

### Windows

The launcher creates a Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, opens the child process, and assigns it with `AssignProcessToJobObject` before sending the action request. The production worker performs no action before that request. Cancellation calls `TerminateJobObject`, then waits for the child, killing the worker and job members.

A successful response clears kill-on-close before handles are released so a default application opened by a completed action is not killed when the worker exits. Failed responses, malformed responses, setup failures, and cancellation retain kill-on-close and terminate the job. Nested-job restrictions or assignment failures reject the action rather than running outside the job.

### Linux

The launcher uses `CommandExt::process_group(0)` to create a new process group. Cancellation calls `kill(-pgid, SIGKILL)` and waits for the child, killing the worker and descendants that remain in the group. Failed exits and protocol errors also terminate the group. A descendant that deliberately creates a new session or process group can escape; this is termination for trusted workers, not hostile-code containment.

There is no arbitrary execution timeout. Cancellation and emergency stop are the termination mechanisms. A result returned after stop is indeterminate because side effects may already have occurred. Emergency stop does not undo completed actions or close an application opened by an earlier successful action.

## Execution and safe failure

Only one run is active. For each action the engine checks stop state, revalidates the grant and current policy permission, audits before launch, launches one worker, and waits while polling cancellation. Worker errors and panics stop the run without retries; later actions remain not run. Audit failure before launch fails closed, and audit failure after launch stops later actions and reports that preceding side effects cannot be undone by the core.

`cancel(run_id)` kills the active child through its platform boundary and prevents subsequent actions. `emergency_stop` additionally latches globally, invalidates outstanding approvals, and blocks new approvals and runs. Only host-only `SafetyController::reset_emergency_stop` clears the latch after the active slot is released. The JARVIS adapter has no stop or reset operation.

## Built-in actions

All built-ins reject extra or missing inputs, non-regular sources, symlink sources, and non-UTF-8 resolved paths. Destination folders are canonicalized. Existing destinations, including dangling symlinks, are never overwritten.

| Action | Inputs | Exact resource | Behavior and dry-run/undo notes |
|---|---|---|---|
| `builtin.file.copy` | `source`, `folder` | `file.copy` with `[canonical source, canonical destination]` | Creates the destination with `create_new`, copies bytes, and calls `sync_all`. Source is unchanged. Normal copy/sync errors remove the new partial file; a hard kill can leave a partial file. Source and destination SHA-256 hashes must match before a receipt is issued. `sync_all` on the file is not a directory-sync or crash-transaction guarantee. |
| `builtin.file.move` | `source`, `folder` | `file.move` with `[canonical source, canonical destination]` | Uses `hard_link` followed by source unlink, requiring same-filesystem hard-link support and preventing overwrite races. Cross-filesystem moves fail. A kill or source-unlink failure can leave both names. Source and destination SHA-256 hashes are compared before a receipt is issued; hashing failure or a content change is reported as an uncertain completed move. |
| `builtin.file.open` | `path` | `file.open` with `[canonical source]` | Uses `ShellExecuteW` on Windows and direct `xdg-open` execution on Linux, without a command shell. Preview warns about macros/add-ins and external effects. There is no reliable automatic undo; close the app and manually reverse app-side changes. Only trusted files should be opened. |

Automated tests never open a real application. An ignored Windows owner test opens a plain text file only when the owner explicitly sets its environment opt-in. Copy and move execution tests use temporary files and the real child worker.

## Recipes and undo receipts

`Recipe` wraps a typed `Plan` in the `automation-recipe` version 1 envelope documented in `RESEARCH.md`. Import caps input at 64 KiB, rejects unknown envelope fields and unsupported versions, and returns only a plan for dry-run review. Recipes contain no approvals or secrets and have no execute method. Absolute resources and policy results must be reviewed on the destination PC.

`RecipeLibrary` adds a versioned `library.json` manifest and flat recipe files. Each entry declares name, description, exact permissions, risk label, and an optional signature. Import rejects traversal, duplicates, description drift, and permission-set drift, then calls only `JarvisCoreAdapter::propose_plan`. It returns a dry-run report and plain-language summary, never an execution handle. Five logical `example.*` recipes cover rename by date, sort downloads, copy to backup, archive old files, and open project folders; tests use fakes on both platforms rather than claiming real adapters.

`RecipeSigner` and `RecipeSignatureVerifier` abstract optional signing. The Ed25519 implementation signs canonical recipe bytes and uses `verify_strict`; verified imports record key ID and SHA-256 recipe ID. Invalid signatures, wrong keys, missing verifiers, and tampering fail closed. Unsigned imports remain dry-run-only and always carry `UNSIGNED_RECIPE_WARNING`. Signatures establish identity, not safety or approval, and no private keys are committed. See `IDEAS.md` and `THIRD_PARTY.md` for format decisions and provenance.

Copy and move outputs can contain an `UndoReceipt` with action ID, operation, exact paths, SHA-256 identities, and manual instructions. `verify_undo` is read-only: copy requires both recorded identities to match; move requires the destination identity to match and the original source to be absent. Relative paths, symlinks, changed content, and unexpected files stop verification. Receipts are unsigned and must be reviewed as untrusted data. Verification is not approval and never deletes or moves a file; any future undo executor requires a new dry-run, exact permission, isolated worker, and audit trail. See `RESEARCH.md` for the full model.

Logical idea workers use the separate optional `ActionOutput::idea_undo`/`IdeaUndoReceipt` so file-specific hash fields are not stretched to app, sensor, or job state. `IdeaUndoVerifier` is read-only. Backup pruning and external effects explicitly state when automatic undo is impossible.

## Logical idea cores

`IDEAS.md` specifies six proposal-only cores: owned-job gaming pause/restore, four-part project open, default-off scheduled backups with SHA-256 and retention previews, notification-only sensor alerts, JARVIS read-back with UI-only approval, and read-only end-of-day audit summaries. Their detector, sensor, device, settings, fingerprint, and Resource Engine ports have fake tests. Planners never call effect ports, and real future effects must remain inside approved isolated workers. `IdeaPolicy` derives permissions and previews from typed targets rather than recipe-supplied prose and rejects capability substitution or protected gaming jobs. Scheduled backups are default off and every occurrence requires fresh approval. Gaming cannot name Defender, Windows Update services, anti-cheat, or any job outside LyfeOS updates/backups/indexing.

## Audit log

Audit events retain dry run, approval, run lifecycle, action dispatch/result, cancellation, emergency stop, and reset. Entries include sequence, UTC Unix timestamp, optional run/plan/action IDs, exact permission, event kind, and bounded diagnostic detail. Action inputs, outputs, credentials, and approval tokens are not logged. `MemoryAuditLog` is bounded and fails when full rather than dropping history. Production requires durable, append-only, access-controlled storage with retention and redaction policy. Audit failures fail closed before side effects and stop later actions afterward. `EndOfDaySummary` only reads entries in a host-supplied range and produces a bounded friendly summary; it does not alter the trail.

## Dependencies and verification

Direct external dependencies are exactly pinned; the optional `network-trigger` feature uses the repository's `network-diagnostics` 0.1.0 path crate. `Cargo.lock` records the complete dependency graph and checksums. See `docs/THIRD_PARTY.md` for sources, revisions, licenses, and audit limits. Unsafe code in this crate is limited to required OS calls for job/process termination and `ShellExecuteW`; the optional Network dependency contains the separately reviewed Windows probe FFI.

From `apps/automation`:

```text
cargo test --locked --features test-workers,network-trigger
cargo clippy --locked --features test-workers,network-trigger --all-targets -- -D warnings
cargo check --locked --target x86_64-pc-windows-msvc --features test-workers,network-trigger --all-targets
```

The current head passes 48 Linux tests, Clippy with warnings denied, formatting, and the MSVC all-target compile-check. Coverage includes the original engine guarantees, JARVIS restrictions, real child-process copy/move, process-group termination, recipe/library validation, five fake examples, Ed25519 tamper rejection, authoritative logical-policy previews, all six idea cores, default-off backups, and hash-mismatch stop-before-prune behavior. The new idea effects are fakes; no real game, sensor, scheduler, project device, or Resource Engine/Settings adapter was contacted.

With the optional `network-trigger` feature from PR #49 (gaming ping monitor), three more fake-backed tests run: bad/unstable/recovery edges, existing `UserTrigger` compatibility and stale-baseline reset, plus proof that trigger reads do not probe. No live gaming probe or physical Windows result is claimed.

[Previous-head CI run 50652046465](https://github.com/heylyfe/LyfeOS/actions/runs/50652046465), completed 2026-12-20, reported success for both jobs at the earlier 34-test head. Its `windows-latest` log recorded 34 passed and 1 ignored, including `emergency_stop_kills_the_worker_job_object ... ok` and the real copy/move tests. This is historical evidence, not a Windows runtime result for the current head. `owner_open_default_app` remained ignored and has not run. The MSVC cross-check does not link or certify a Windows executable, and the owner checklist remains a separate gate.
