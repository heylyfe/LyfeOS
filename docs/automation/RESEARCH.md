# Automation research

Research date: 2026-12-20. This is a documentation review, not a hands-on evaluation. No compared product was installed or tested, and no Windows 11 result is claimed. The Windows owner checklist in `WINDOWS-TEST.md` remains a separate, explicit runtime gate.

## Product versions and licences

| Project | Version used for this comparison | Upstream and licence |
|---|---|---|
| [Power Automate](https://learn.microsoft.com/en-us/power-automate/triggers-introduction) | Cloud service current on 2026-12-20; trigger documentation dated 2026-12-01. Desktop DLP documentation names 2.14.173.21294 or later for that feature. | Proprietary Microsoft service with [user and capacity licences](https://learn.microsoft.com/en-us/power-platform/admin/power-automate-licensing/types). Documentation terms do not make the service open source. |
| [AutoHotkey](https://github.com/AutoHotkey/AutoHotkey/releases/tag/v2.0.35) | Stable v2.0.35, published 2026-12-19. Documentation submodule revision [34c1ad7868846c02a60d3781f159d2df06a5abe3](https://github.com/AutoHotkey/AutoHotkeyDocs/tree/34c1ad7868846c02a60d3781f159d2df06a5abe3). | [GPL Version 2 license text](https://github.com/AutoHotkey/AutoHotkey/blob/v2.0.35/license.txt). No source code was imported. |
| [Windows Task Scheduler](https://learn.microsoft.com/en-us/windows/win32/taskschd/trigger-types) | Task Scheduler 2.0 / `TASK_TRIGGER_TYPE2`; current API documentation dated 2026-08-26. The component version otherwise follows Windows. | Proprietary Microsoft Windows component; see [Microsoft Licensing Terms](https://www.microsoft.com/licensing/terms). |
| [Keyboard Maestro](https://www.keyboardmaestro.com/main/) | 11.1.1, identified by the current product page title on 2026-12-20. | Proprietary commercial, per-user licence for up to five Macs; [store and licence terms](https://www.keyboardmaestro.com/main/store). All rights reserved. |

Implementation crates and CI actions are recorded separately in `docs/THIRD_PARTY.md`.

## Trigger comparison

“Native” means the product documents the trigger directly. A script, connector, or external wrapper can add more behavior, but that also adds a new trust and failure boundary.

| Trigger | Power Automate | AutoHotkey v2 | Task Scheduler 2.0 | Keyboard Maestro 11 | Automation default |
|---|---|---|---|---|---|
| **Hotkey** | Instant/manual flows start from a button or request, not a general OS-wide hotkey. Desktop flows also support confirmed external URL/shortcut invocation. | Native global hotkeys and context-sensitive hotkeys. | No general hotkey trigger in `TASK_TRIGGER_TYPE2`. | Native hotkey, typed-string, palette, and application/window-scoped macro groups. | Manual invocation only. A future hotkey must be an explicit user-defined descriptor delivered by a trusted host, never a listener installed by a recipe. |
| **Schedule** | Native Recurrence trigger for scheduled cloud flows. | `SetTimer` repeats or runs once after a millisecond interval; it is not a calendar scheduler and can be delayed by load or long threads. | Native time, daily, weekly, monthly, boot, logon, idle, and event triggers. | Native Cron trigger based on time, day, or date. | No schedule listener. A schedule requires separate owner approval, visible next-run time, and the same dry-run/approval boundary. |
| **File change** | Connector-specific triggers such as SharePoint library changes; this is not a universal arbitrary-local-folder watcher. | No dedicated file-change trigger was found in the tagged documentation. Polling can be built with `SetTimer`, with its delay and overlap caveats. | No direct file-change value in the documented trigger enumeration; event-log or script wrappers are separate mechanisms. | Native Folder trigger for additions/removals. | No watcher. Any future watcher needs scoped folders, event coalescing, stale-event rejection, and explicit consent. |
| **App start** | `Launch app` is a desktop-flow action, not evidence of a general app-start trigger. External desktop-flow invocation has a confirmation option. | Window existence/wait functions can implement polling workarounds, but window state is not a reliable process-start identity. | No direct app-start value in the documented trigger enumeration; event-log or script wrappers are separate mechanisms. | Native Application trigger for launch, quit, activate, deactivate, and periodic states. | No application monitor. Process identity and unauthorised-window exclusions would be prerequisites. |

Primary trigger sources: [Power Automate triggers](https://learn.microsoft.com/en-us/power-automate/triggers-introduction), [AutoHotkey Hotkeys](https://github.com/AutoHotkey/AutoHotkeyDocs/blob/34c1ad7868846c02a60d3781f159d2df06a5abe3/docs/Hotkeys.htm), [AutoHotkey SetTimer](https://github.com/AutoHotkey/AutoHotkeyDocs/blob/34c1ad7868846c02a60d3781f159d2df06a5abe3/docs/lib/SetTimer.htm), [Task Scheduler trigger types](https://learn.microsoft.com/en-us/windows/win32/taskschd/trigger-types), and [Keyboard Maestro features](https://wiki.keyboardmaestro.com/manual/Features).

## Actions and safety comparison

| Product | Action model | Safety mechanisms found | Important gap for this project |
|---|---|---|---|
| Power Automate | Connector and desktop actions composed into cloud/desktop flows. | Run-after conditions, retry policies, Terminate, approvals, run history, environment roles, and connector/desktop-action DLP classification. | Retries can repeat side effects. There is no universal dry-run or undo for connector, file, and desktop effects. |
| AutoHotkey | A general scripting language with hotkeys, `Run`, file functions, window control, and input simulation. | Exceptions, `Suspend`, `Pause`, context-sensitive hotkeys, and `FileMove` defaulting to no overwrite. | Suspension does not stop an already-running thread. `FileRecycle` can permanently delete in documented cases. There is no central permission manifest, dry-run, or action undo. |
| Task Scheduler | Program/COM actions with triggers, conditions, settings, principals, and XML definitions. | Security contexts, task DACLs, non-elevated defaults where configured, conditions, history, and exportable definitions. | XML import is executable configuration, not a safe preview. Highest-privilege tasks and stored credentials increase impact; there is no general action undo. |
| Keyboard Maestro | Hundreds of macOS actions with conditions, loops, variables, subroutines, and application/window-scoped macro groups. | Macro debugger, cancellation, action timeouts, failure-abort options, security permissions, and safe-import UI. Editor Undo is not undo of executed file/app side effects. | Broad native capability and shared macros still require user review; there is no universal transactional action model. |

Primary safety sources: [Power Automate error handling](https://learn.microsoft.com/en-us/power-automate/guidance/coding-guidelines/error-handling), [Power Automate DLP](https://learn.microsoft.com/en-us/power-automate/prevent-data-loss), [AutoHotkey FileMove](https://github.com/AutoHotkey/AutoHotkeyDocs/blob/34c1ad7868846c02a60d3781f159d2df06a5abe3/docs/lib/FileMove.htm), [FileRecycle](https://github.com/AutoHotkey/AutoHotkeyDocs/blob/34c1ad7868846c02a60d3781f159d2df06a5abe3/docs/lib/FileRecycle.htm), [Suspend](https://github.com/AutoHotkey/AutoHotkeyDocs/blob/34c1ad7868846c02a60d3781f159d2df06a5abe3/docs/lib/Suspend.htm), [Task Scheduler security contexts](https://learn.microsoft.com/en-us/windows/win32/taskschd/security-contexts-for-running-tasks), and [Keyboard Maestro menus](https://wiki.keyboardmaestro.com/manual/Menus).

AutoHotkey’s website blocked automated reading during this review. Its tagged GitHub documentation submodule and release API were used instead; no mirror or archive was used.

## Shareable recipe format

Use a versioned JSON envelope around the existing typed `Plan`:

```json
{
  "format": "automation-recipe",
  "version": 1,
  "description": "Copy one explicitly reviewed file",
  "plan": {
    "id": "copy-example",
    "name": "Copy example",
    "trigger": {
      "id": "manual-copy",
      "name": "Manual copy",
      "kind": "Manual"
    },
    "actions": [
      {
        "id": "copy-file",
        "kind": "builtin.file.copy",
        "permission": {
          "capability": "file.copy",
          "resource": "[\"/canonical/source.txt\",\"/canonical/folder/source.txt\"]"
        },
        "input": {
          "source": { "Text": "/canonical/source.txt" },
          "folder": { "Text": "/canonical/folder" }
        },
        "reason": "Copy the reviewed file"
      }
    ]
  }
}
```

Rules:

- `format` and `version` are mandatory and validated. Input is capped at 64 KiB and unknown envelope fields are rejected.
- Recipes contain no approvals, credentials, connection secrets, run IDs, audit entries, or worker handles.
- Absolute paths and exact resources remain visible for review. A recipe is untrusted input, not portable proof that the same resource is safe on another PC.
- Basic `Recipe::from_json` returns only a `Plan`. `RecipeLibrary` import additionally returns only a dry-run report and JARVIS-readable summary; neither type has an execute method. The host must inspect the report, resolve any policy mismatch, and obtain a new explicit approval.
- Basic export is unsigned. The optional `SignedRecipe` and library-signature format uses canonical recipe bytes and Ed25519 strict verification, with key IDs, SHA-256 recipe IDs, and a prominent unsigned warning. A signature establishes signer identity, not safety or approval; see `IDEAS.md`.

## Safe undo model

None of the compared products provides a universal undo for executed external side effects. Editor undo, Recycle Bin, backups, and connector-specific compensation are useful but are not transactions.

Use explicit, identity-checked receipts:

1. **Record:** operation, exact source and destination, expected SHA-256 identities, and human instructions. Mark open/app/external effects as not reliably reversible.
2. **Verify before any manual undo:** copy requires both source and destination to match their recorded hashes; move requires the destination hash to match and the original source path to be absent. Reject symlinks and unexpected files.
3. **Stop on mismatch:** never delete, overwrite, or move a changed or ambiguous file. Verification itself is read-only.
4. **Require new consent:** verification is not approval. Any future undo executor needs its own dry-run, exact permission, child worker, and audit events.
5. **Handle dependencies:** independent actions are reviewed in reverse order; dependent or external effects are marked blocked rather than guessed.
6. **Audit:** record receipt creation, verification success/failure, and any later manually approved outcome. Never log file contents or credentials.

The implemented file-action increment provides receipts and read-only verification only. It deliberately does not delete or move files during verification and does not claim crash-proof transactions. Logical idea actions use `IdeaUndoReceipt` for explicit manual notes and read-only verification; retention pruning and external app effects are marked as not automatically reversible.

## Top two platform-independent increments

1. **Versioned recipe export/import with dry-run-only use.** This adapts the sharing benefits of Power Automate templates and Keyboard Maestro export while adding explicit format validation, visible resources, and no embedded approval.
2. **SHA-256 identity-checked undo receipts.** This addresses the common undo gap without pretending that verification is execution or that every action is reversible.

Hotkeys, file watchers, and app monitors are intentionally not implemented: they need OS-specific ownership, lifecycle, and consent work and must not appear implicitly through a shared recipe. `IDEAS.md` adds scheduled-backup and game-detection proposal planners only; neither installs a listener or executes without the existing approval path.
