# Automation ideas: dry-run-first cores

Status: Linux-tested logical cores and fake adapters on draft PR #39. These ideas do not install listeners, schedulers, game detectors, sensor drivers, desktop automation, or real Resource Engine/Settings adapters. No new Windows runtime result is claimed without a Windows CI log or the owner checklist.

## Shared safety boundary

Every idea builds an ordinary bounded `Plan`. `AutomationApi::dry_run` evaluates the registered `ActionPolicy` without launching a worker. Only the existing host-only approval path can turn that exact plan into a single-use approval, and only `AutomationApi::start` can dispatch it. Plan construction, detection, sensor reading, settings previews, recipe import, and JARVIS summaries never call an effect port.

The idea traits are composition boundaries, not new privileges. Tests implement them with fakes inside fake `ActionWorker`s. A future real side-effecting adapter must be invoked inside the existing isolated child-worker boundary after approval; registering an in-process real effect would violate `DESIGN.md`. Children still inherit the host user's OS privileges, so exact-resource permissions are not an OS sandbox.

`IdeaPolicy` derives each logical action's fixed capability and exact resource from its kind and typed targets, then cross-checks the explicit `capability` and `resource` inputs and action permission. It generates dry-run summaries and undo notes itself rather than trusting recipe prose. Gaming additionally requires the exact three-job list and rejects protected-job injection. Tests cover capability substitution, misleading summary/undo text, and Defender injection. This makes tampering visible; it does not make an untrusted recipe author trustworthy. The UI must show the exact resource and obtain informed consent.

Side-effecting fake workers return `ActionOutput::idea_undo`, an `IdeaUndoReceipt` containing action ID, kind, summary, instructions, and small string state values. `IdeaUndoVerifier` is a read-only verification boundary. A receipt is not approval and does not automatically reverse anything. External effects that cannot be undone say so explicitly.

## 1. Gaming mode switch

**Trigger and plan.** `GameDetector::current_game` is a host-supplied read port. `GamingModePlanner::detect` compares a sample with the previous playing state. A transition returns a pause or resume plan; an unchanged state returns no plan. The core does not poll processes or windows.

**Actions and adapters.** `OwnedJob` has exactly three values: `AutomationUpdate`, `AutomationBackup`, and `AutomationIndexing`. `OwnJobController` can pause or resume only that slice. `ResourceEngineAdapter::set_gaming_mode` is a separate trait for the future Resource Engine connection. The exact resource is `lyfeos-own:updates,backups,indexing`.

**Safety decisions.** Every transition requires its own dry run and UI approval. Game start therefore produces a proposal, not an automatic pause; game exit produces a restore proposal, not an automatic resume. Defender, Windows Update services, anti-cheat, other applications, and unrelated system services are not representable as `OwnedJob` values and must never be added to this adapter.

**Undo and limits.** Pause receipts instruct the host to resume only the same owned jobs; resume receipts instruct the reverse only after a new request. Receipts record logical state, not proof that an external scheduler actually changed state. No physical game detection, Resource Engine IPC, anti-cheat compatibility, or Windows service behavior has been tested. The fake test proves call scope and approval ordering only.

## 2. Project open

**Trigger and plan.** One manual `ProjectRequest` produces four ordered actions: folder, terminal session, workspace layout, and audio output. Empty targets are rejected.

**Actions and adapters.** `ProjectFolderPort`, `TerminalSessionPort`, `WorkspaceLayoutPort`, and `AudioOutputPort` are independent traits. Their exact permissions are respectively `project.folder.open`, `project.terminal.open`, `project.workspace.open`, and `project.audio.set`, each bound to its own target string.

**Safety decisions.** All four actions appear in one dry run and all four require explicit grants. A failure stops later actions under the existing engine rules. The core does not choose a terminal command, inject keys, change system-wide audio, or open arbitrary documents.

**Undo and limits.** Receipts say to close only newly created items and restore recorded prior layout/audio where supported. They do not claim that every terminal, window manager, or audio API supports reliable undo. Tests use fakes and verify order, exact permissions, zero pre-approval calls, and receipts; no real folder, terminal, workspace, or audio device was opened.

## 3. Scheduled backups

**Default and settings.** `BackupSettings::default()` has `enabled: false`, no sources or destination, `BackupSchedule::Manual`, and `keep_versions: 3`. Retention must be 1–32. Enabling requires 1–8 sources, a distinct non-overlapping destination, and a valid daily schedule. `SettingsMenuModel` exposes enabled, folders, destination, schedule, retention, and a plain preview. `SettingsMenuAdapter` is the future Settings-crate boundary; there is no direct Settings dependency.

**Preview and schedule.** `BackupPlanner::preview` returns `Disabled` without reading fingerprints when off. When enabled, it returns exact copy actions and exact retention candidates. `BackupFingerprint::sha256` is read-only; a real folder adapter must define and test a deterministic recursive-manifest hash rather than pretending a folder is a single file. Every copy input requires destination SHA-256 verification.

The schedule is a typed descriptor, not a running timer. A host scheduler may later deliver a trigger, but each occurrence still produces a fresh preview and requires separate UI approval. There is no autonomous or pre-authorized recurring execution in this core.

**Retention and failure.** The new version counts toward N. The newest N−1 existing versions are retained and every older candidate is listed explicitly. Pruning is high risk and is not automatically undoable; a receipt can only point to an independent verified copy. Source/destination overlap and duplicate destination names are rejected. Path checks are lexical and case-folded for safety; a real host must still canonicalize and revalidate paths inside the worker to address symlinks, races, and platform-specific path semantics.

A destination hash mismatch fails the copy and stops all later actions, including pruning. Tests prove default-off behavior, settings content, exact copies/prunes, receipts, overlap rejection, and mismatch fail-closed behavior with fakes. No real drive, scheduler, or recursive folder hash was tested.

## 4. Low disk and high temperature alerts

**Sensors.** `SensorPort` returns optional `DiskSample` and `TemperatureSample` values with exact resource names. Disk space is an integer byte count and temperature is integer millidegrees Celsius; unknown values remain `None`. Thresholds are host-supplied rather than invented universal defaults.

**Action boundary.** Crossing a threshold creates an `AlertNotice` and an `automation.alert.notify` action for that exact sensor resource. The only registered idea action is notification. There is no cleanup, process-kill, thermal, power, or file-deletion corrective action in this planner.

**Approval and undo.** Even the notification waits for the normal dry run and UI approval. Any later corrective action requires a separate plan, dry run, exact permission, and approval. Receipts cover dismissing only the recorded notification; they do not claim to reverse external system changes. Fake tests cover simultaneous low-disk/high-temperature notices, no pre-approval notification, and no plan for unknown/normal samples. No physical sensor was read.

## 5. JARVIS front end

`JarvisFrontEnd::propose` accepts a plan and returns `JarvisProposal` containing the existing `DryRunReport` and a `JarvisRecipeSummary`. `read_aloud` states the recipe name, risk, each action/reason/exact permission/decision/undo note, and “No action has run.” It does not hide denied actions or issues.

`ApprovalUiPort` is a separate host-UI boundary. `JarvisFrontEnd` has no start, approve, cancel, stop, reset, audit, or launcher method and does not hold an approval authority. Compile-time assertions prove it implements neither `AutomationApi`, `PlanApprover`, nor `EmergencyStopReset`. The runtime fake records proposal/read-back, UI approval, then execution in that order.

For recipe-library imports, the summary also carries signature status. A verified signature establishes signer identity only, not safety or approval. JARVIS still cannot turn either kind of summary into execution.

## 6. End-of-day summary

`EndOfDaySummary::from_audit` is a pure projection of existing `AuditEntry` values over a host-supplied `[start, end)` Unix-millisecond range. The host chooses the timezone-appropriate range; the core does not assume a local timezone. It counts all matching successes, failures, indeterminate outcomes, cancellations, and emergency stops, while limiting displayed detail lines to eight.

The result has a short headline, friendly lines, `read_aloud`, and one restrained whimsical paper-crane note. An emergency stop changes the note to say the crane stays folded while the stop is latched. Its read-only receipt says to regenerate from retained audit entries; no automation state changes and no worker is needed. Tests cover range exclusion, full counts beyond the display cap, emergency wording, and the read-only receipt.

## Recipe library, signatures, and five examples

A library folder contains `library.json` plus flat `.json` recipe files. The versioned `automation-recipe-library` manifest declares library name/description and, per recipe, file, name, description, exact required permissions, a `low`/`medium`/`high` risk label, and an optional signature. Manifest and recipe files are capped at 64 KiB. Absolute paths, separators, parent traversal, duplicate files, and duplicate permissions are rejected.

Import checks that the manifest description equals the recipe description and that declared permissions exactly equal the plan's permission set. It then calls only `JarvisCoreAdapter::propose_plan` and returns the recipe, dry-run report, signature status, and plain-language summary. `RecipeLibrary` has no execution, approval, or stop-reset method. Risk labels are reviewer-supplied metadata, not an automatic safety proof: low means limited/reversible local effects, medium means multi-file or moving effects, and high means external/app effects or irreversible retention.

`SignedRecipe` and manifest signatures cover `Recipe::canonical_bytes()` after typed parsing with unknown envelope/plan/trigger/action/permission fields rejected. `RecipeSigner` and `RecipeSignatureVerifier` are traits. `Ed25519RecipeSigner` and `Ed25519RecipeVerifier` use `ed25519-dalek 2.2.0` and `verify_strict`; a verified import records key ID and a SHA-256 recipe ID. Invalid signatures, wrong keys, missing verifiers, and typed-content tampering fail closed. Unsigned import remains available but always returns `UNSIGNED_RECIPE_WARNING`. No private key or real-world signature is committed; tests generate deterministic test keys at runtime.

“Canonical” here means compact `serde_json` serialization of the typed `Recipe`, not RFC 8785 or a signature over raw file bytes. Whitespace and object order can differ without changing the verified typed value; duplicate-map-key and integer handling follow `serde_json`. Every signer and verifier must therefore use the same typed data model, and a signature does not prove that a reviewer saw identical raw JSON. Signing also does not make an invalid plan executable; the dry run remains mandatory.

The five logical examples in `apps/automation/examples/recipes` are:

| Recipe | Risk | Fake-tested effect and undo note |
|---|---|---|
| Rename by date | Medium | Rename one chosen folder; restore recorded original names. |
| Sort downloads | Medium | Categorize one downloads folder; move files back to recorded paths. |
| Copy to backup | Low | Copy one file and verify SHA-256; remove only the verified destination copy. |
| Archive old files | Medium | Move old files to an archive; restore original paths, with no retention deletion. |
| Open project folders | High | Open folder/terminal/workspace/audio; close only created items and restore prior state where supported. |

These examples use `example.*` kinds and logical `/example/...` resources so the same tests run on Linux and Windows without real files or applications. They are templates for fake-policy/fake-worker tests, not claims that real rename, sort, archive, or project-open adapters already exist.

## Reference provenance

The signed-recipe idea reuses the canonical-JSON and strict-verification approach from Updater on `vibe/main`; the settings model is informed by Settings; gaming and sensor boundaries are informed by Resource Engine. Exact commit `e7243f01a22d0dc608c343fc3d1405d92f114547`, URLs, versions, licence status, and the BSD-3-Clause Ed25519 dependency are recorded in `docs/THIRD_PARTY.md`. No source file from those crates was copied and no direct path dependency was added.
