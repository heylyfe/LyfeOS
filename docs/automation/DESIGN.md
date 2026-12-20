# Automation core design

Status: headless core prototype with isolated workers and three built-in file actions. JARVIS can propose dry runs only. No desktop automation, general shell, network access, elevation, or autonomous execution is included.

## Goal and non-goals

The automation core executes a finite, ordered plan only after explicit user approval. A user or host defines the trigger and every action in advance. The core does not infer intent, watch for events, generate actions, or expand permissions.

Non-goals:

- No schedules, listeners, file watchers, hotkey hooks, or autonomous triggers.
- No loops, conditional branches, dynamic action generation, or planner-selected execution.
- No general shell, arbitrary process execution, broad file access, clipboard access, credentials, elevation, or UI injection.
- No implicit continuation, automatic retry, or automatic undo after failure.
- No security boundary against a malicious host, worker executable, or in-process caller. The host must protect the composition root, approval authority, stop-reset authority, policies, and launchers.

Children inherit the host user's operating-system privileges. Exact-resource permissions constrain this core's behavior; they are not reduced OS tokens or a sandbox. A future deployment needing hostile-code isolation must add OS-level sandboxing separately.

## Explicit triggers

`Plan` contains one `Trigger`. `TriggerKind` is limited to `Manual` and `UserDefined`. A user-defined trigger is data, not a subscription. The core has no event loop and never decides that a trigger occurred. The trusted host authenticates the user gesture, presents the dry run, obtains consent, and supplies the resulting single-use approval. Model output, screen text, and web content cannot satisfy this requirement.

## Plan model and dry run

A `Plan` has a stable ID, name, trigger, and bounded `Vec<Action>`. Each `Action` contains an ID, registered kind, exact `Permission`, typed `Value` inputs, and a human-readable reason. Limits remain 32 actions, 32 input fields, 32 collection items, four input levels, and 4096 characters per text value.

`AutomationApi::dry_run` calls only side-effect-free `ActionPolicy` methods. It never calls `WorkerLauncher::launch`. Every planned action appears in order with its complete input, reason, requested permission, allow/deny decision, and, when valid, an `ActionPreview` containing a summary and undo notes. Global issues cover the plan, trigger, active run, and emergency stop. An allowed report still requires explicit approval.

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

This is capability separation, not a sandbox. An out-of-process JARVIS connection must use authenticated per-user IPC and serialize only the planner operation and typed plan/report types. Approval and run IDs are not worker protocol messages.

## Isolated action workers

Every approved side-effecting action uses one new child process. In-process `ActionHandler` dispatch has been removed. The host explicitly supplies the worker executable path; the core does not search for or download executables. `automation-worker` is the production built-in worker. `automation-fake-worker` exists only with the `test-workers` feature.

The protocol is one versioned JSON request and one JSON response per child, over stdin/stdout, with a 64 KiB message cap. A request contains only the protocol version and one typed `Action`. Responses contain either `ActionOutput` or an error string. Stderr is null. Protocol/setup failures kill the child and fail the action.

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
| `builtin.file.copy` | `source`, `folder` | `file.copy` with `[canonical source, canonical destination]` | Creates the destination with `create_new`, copies bytes, and calls `sync_all`. Source is unchanged. Normal copy/sync errors remove the new partial file; a hard kill can leave a partial file. Preview says to verify identity/content before deleting only the new destination. |
| `builtin.file.move` | `source`, `folder` | `file.move` with `[canonical source, canonical destination]` | Uses `hard_link` followed by source unlink, requiring same-filesystem hard-link support and preventing overwrite races. Cross-filesystem moves fail. A kill or source-unlink failure can leave both names. Preview says to verify identity before moving back or removing either name. |
| `builtin.file.open` | `path` | `file.open` with `[canonical source]` | Uses `ShellExecuteW` on Windows and direct `xdg-open` execution on Linux, without a command shell. Preview warns about macros/add-ins and external effects. There is no reliable automatic undo; close the app and manually reverse app-side changes. Only trusted files should be opened. |

The open action is dry-run tested only; tests never open a real application. Copy and move execution tests use temporary files and the real child worker.

## Audit log

Audit events retain dry run, approval, run lifecycle, action dispatch/result, cancellation, emergency stop, and reset. Entries include sequence, UTC Unix timestamp, optional run/plan/action IDs, exact permission, event kind, and bounded diagnostic detail. Action inputs, outputs, credentials, and approval tokens are not logged. `MemoryAuditLog` is bounded and fails when full rather than dropping history. Production requires durable, append-only, access-controlled storage with retention and redaction policy. Audit failures fail closed before side effects and stop later actions afterward.

## Dependencies and verification

Direct dependencies are exactly pinned; `Cargo.lock` records the complete dependency graph and checksums. See `docs/THIRD_PARTY.md` for sources, revisions, licenses, and audit limits. Unsafe code is limited to required OS calls for job/process termination and `ShellExecuteW`.

From `apps/automation`:

```text
cargo test --features test-workers
cargo clippy --features test-workers --all-targets -- -D warnings
cargo check --target x86_64-pc-windows-msvc --features test-workers --all-targets
```

The 27 tests cover the original engine guarantees, compile-time and runtime JARVIS restrictions, built-in previews and exact permissions, real child-process copy/move in temporary directories, fake-worker success/failure/missing responses, and Linux process-group killing of a fake worker and its grandchild. Windows Job Object code is MSVC compile-checked but still requires native Windows runtime tests. The cross-check does not link or certify a Windows executable.
