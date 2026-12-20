# Automation core design

Status: headless core prototype. No operating-system actions, desktop automation, shell execution, network access, or JARVIS integration is included.

## Goal and non-goals

The automation core executes a finite, ordered plan only after explicit user approval. A user or a host application defines the trigger and every action in advance. The core does not infer intent, watch for events, generate new actions, or expand its own permissions.

Non-goals:

- No schedules, background listeners, file watchers, hotkey hooks, or autonomous triggers.
- No loops, conditional branches, dynamic action generation, or planner-selected tools.
- No general shell, arbitrary process execution, broad file access, clipboard access, credentials, elevation, or UI injection.
- No implicit continuation, automatic retry, or automatic compensating action after failure.
- No privilege boundary against malicious in-process code. The host must not give an untrusted caller the composition root, approval authority, stop-reset authority, or action handlers.

Real action adapters must be added separately and must use supported, non-elevated APIs with operating-system-enforced resource scopes. Registering a handler does not grant that handler additional operating-system privileges.

## Explicit triggers

`Plan` contains exactly one `Trigger`. `TriggerKind` is limited to:

- `Manual`: a person explicitly invokes the plan.
- `UserDefined`: a host-delivered event explicitly defined by the user, with a named source and event.

A user-defined trigger is data, not a subscription. The core has no event loop and never decides that a trigger occurred. The trusted host must authenticate the user gesture or event, show the dry run, obtain consent, and pass the resulting single-use approval to the typed API. Screen text, model output, web content, and other untrusted input cannot satisfy this requirement.

## Plan and action model

A `Plan` has a stable ID, name, trigger, and a bounded `Vec<Action>`. Each `Action` contains:

- A stable action ID and registered action kind.
- A human-readable reason explaining why this action is in the plan.
- An exact `Permission` pair: capability and resource.
- A bounded, typed `Value` input tree containing booleans, integers, text, lists, and maps.

Plans are sequential and finite. Action outputs return to the caller but are not written to the audit log because they may be sensitive. Defaults reject empty IDs, names and reasons, duplicate action IDs, empty plans, excessive nesting or collection sizes, unknown action kinds, and permission mismatches. Initial limits are 32 actions, 32 input fields per action, 32 items per collection, four levels of input nesting, and 4096 characters per text value.

## Dry run

`AutomationApi::dry_run` performs no handler calls. Its report contains every action in plan order, including invalid or denied actions, with:

- The complete typed action and its reason.
- The exact requested permission.
- An allow decision or a typed denial reason.

Global issues cover the plan and trigger. A report is executable only when there are no global issues, every action is allowed, no run is active, and emergency stop is not latched. An allowed dry-run action still requires explicit approval; dry run is not consent.

## Permission and approval boundaries

The host composition root registers each action kind exactly once, bound to one exact permission and one `ActionHandler`. The registry is immutable after `CoreBuilder::build`.

`Permission` uses exact capability and resource equality. There are no wildcards, inherited grants, role escalation, or permission requests in `ActionContext`. A handler registration whose permission differs from the action's requested permission is denied during dry run.

`ApprovalAuthority` is separate from the JARVIS-facing `AutomationApi`. After presenting the dry run, the trusted user interface calls `ApprovalAuthority::approve` with the exact plan, the action IDs being approved, and explicit consent. The resulting `Approval` is single-use and stored by the core with:

- The complete plan, preventing plan substitution.
- One `ActionGrant` per approved action, binding action ID, action kind, and exact permission.

Starting a run requires grants for every action. Approval and dispatch both revalidate the complete plan. Dispatch rechecks each action's grant and handler binding immediately before invocation. A caller cannot add an action, change its input or resource, or reuse an approval for another plan.

`ActionContext` exposes only the current action, its grant, and its cancellation token. It does not expose the registry, approval authority, stop reset, or other actions.

## Typed JARVIS interface

`AutomationApi` is an object-safe trait with only these operations:

- `dry_run`.
- `start`, which requires an existing `Approval`.
- `cancel` for a specific run.
- `emergency_stop`.
- `emergency_stopped` for status.

A future JARVIS adapter can therefore request dry runs and execute only user-approved plans. It receives no method to register handlers, mint approvals, read the audit log, change permissions, or reset emergency stop. Those powers remain with the host composition root, `ApprovalAuthority`, and `SafetyController`.

This is capability separation within the process, not a sandbox. A future out-of-process JARVIS connection must use authenticated per-user IPC and expose only this trait's operations.

## Execution and safe failure

Only one run may be active. `start` returns a `RunHandle` immediately; `wait` joins the worker and returns a typed report. Every action has a report status: succeeded, failed, not run, or indeterminate.

The worker:

1. Checks cancellation and emergency stop before every action.
2. Revalidates the exact action grant and registered permission.
3. Appends an action-started audit event before calling the handler.
4. Calls the handler once with the cancellation token.
5. Checks stop state again after the handler returns.
6. Audits the result and stops on the first failure.

Handler errors and panics stop the run. Later actions remain not run. There are no retries. If a handler returns after cancellation or emergency stop, its result is marked indeterminate because a side effect may already have occurred; the core does not claim it was rolled back. Audit failure before dispatch fails closed. Audit failure after dispatch stops later actions and is reported explicitly because the preceding side effect cannot be undone by the core.

## Cancellation and emergency stop

`cancel(run_id)` latches cancellation for that run and prevents subsequent dispatch. `emergency_stop` is global and latching: it cancels the active run, invalidates all outstanding approvals, and blocks new approvals and runs. Dry run remains available for inspection but is marked non-executable. Audit reading remains available for diagnosis.

Only `SafetyController::reset_emergency_stop` clears the latch, and only after the active run has finished execution and released its active slot. `AutomationApi` intentionally has no reset method.

In-process Rust cannot safely kill an arbitrary thread. Handlers must therefore honor `CancellationToken` and return promptly. An action that has not passed its dispatch check is not started; an action that passed is treated as in flight and its token is cancelled. Emergency stop does not claim to undo or forcibly terminate uncooperative native code. Before real side-effecting adapters are added, they must run in an isolated, terminable worker process or provide an equivalent hard-stop boundary. A handler that returns after stop is treated as indeterminate, never as a clean success. Panic containment requires Rust's unwinding panic strategy; aborting builds need process isolation.

## Audit log

`AuditLog` is a host-supplied trait. Events include dry run, approval, run start and finish, cancellation requests, action dispatch and result, emergency stop, and reset. Entries carry a sequence number, UTC Unix timestamp, optional run/plan/action IDs, exact permission where relevant, event kind, and a bounded diagnostic message. Action inputs, outputs, credentials, and consent tokens are not logged.

`MemoryAuditLog` is bounded and intended for tests. It rejects appends when full rather than silently discarding history. Production adapters must provide durable, append-only, access-controlled storage and must define retention and redaction policy. Audit failure fails closed before side effects and stops the run after side effects. Cancellation and emergency stop take effect even if their own audit append fails; the returned error reports that failure. A failed reset audit re-latches emergency stop.

## Verification

Linux tests use only fake handlers and cover dry-run completeness, exact permissions, partial approval rejection, ordered execution, failure and panic containment, audit failure before and after dispatch, cancellation, latched emergency stop, explicit reset, concurrent-run rejection, and the object-safe typed interface.

From `apps/automation`:

```text
cargo test
cargo check --target x86_64-pc-windows-msvc --all-targets
```

The crate uses only the Rust standard library, so the MSVC check cross-compiles all targets without linking a Windows executable. A native Windows MSVC build and real adapter tests remain required before deployment; the Linux cross-check is not a runtime certification.
