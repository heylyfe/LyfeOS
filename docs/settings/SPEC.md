# Settings specification

## Status and scope

Settings is a P1 standalone app for detailed, persistent preferences. This change delivers the headless Rust settings-store core, the first real providers, and a per-user JSON config backend. The core itself does not change Windows system settings, install a service, elevate a process, or add a user interface; the Settings window adds the reviewed list described in [Windows preferences](#windows-preferences). External Rust dependencies are limited to Serde and its JSON/transitive support crates; the dependency audit records no GPL-family license expressions.

Linux tests use both a fake backend and the real file backend with temporary per-user files. `PerUserConfigBackend` writes only LyfeOS's own JSON config, defaulting to `%LOCALAPPDATA%\LyfeOS\Settings\config.json` on Windows. It declares `AppPreferences`, rejects every privileged request, and contains no registry or system-settings API. Any future system backend requires a separate supported-API safety review.

## Goals

- Give each app a small registration trait and typed setting schemas.
- Provide theme, reduced-motion, Clipboard, Updater, Screenshot and JARVIS pill settings with defaults shared with their owning crates.
- Validate schema, value, backend capability, safety class, and consent before applying a change.
- Persist confirmed values and history across restarts, with explicit config-version migration.
- Record the previous, requested, and actual value of every completed change.
- Show the actual read-back result, including divergence from the requested value.
- Undo changes in last-in, first-out order, with validation, safety checks, and fresh privileged consent.
- Reset a setting to its schema default, including when the stored value is invalid (the repair path used by Recovery).
- Keep detailed Settings separate from a future Control Centre.

## Non-goals

- No Defender, Secure Boot, TPM, or Windows Update configuration.
- No free registry access, kernel components, injection, or security bypasses. The exceptions to "no registry" are two fixed lists: [Windows preferences](#windows-preferences) and [Tracking](#tracking).
- No debloat beyond the fixed list in [Extras of Windows](#extras-of-windows).
- No automatic elevation or silent privileged changes.
- No credential or secret storage.
- No Control Centre implementation in this change.
- No resident service, background rendering, telemetry, or remote configuration.

## Settings versus Control Centre

| Concern | Settings | Control Centre |
| --- | --- | --- |
| Purpose | Detailed browsing, search, explanation, and management of persistent preferences | A small set of frequent, reversible quick controls |
| Data | Full registered schema, current values, validation errors, and change history | Curated shortcuts to settings already registered with Settings |
| Persistence | Settings core owns persistent values and history | No independent value store or history; calls the same Settings core |
| Safety | Full schema and policy checks on every read and write | The same checks; a shortcut cannot grant extra permission |
| Privilege | Explicit prompt immediately before a privileged apply or undo | Explicit prompt immediately before the quick control applies; never remembered silently |
| Delivery | Current app core | Later app, requiring separate UI and integration approval |

### Later Control Centre app specification

Control Centre may expose only pinned, unprivileged app preferences and explicitly approved supported-system controls. Each tile must show the setting name, current actual value, and the result of the last apply. Protected security settings, unsupported registry operations, and multi-step workflows are excluded. The UI must use solid surfaces, keyboard operation, screen-reader labels, visible focus, DPI scaling, adequate contrast, and reduced motion. It must not imitate a Windows security prompt or collect credentials.

Control Centre work starts only after Settings has a reviewed Windows backend and UI. Its initial milestones are: define the curated shortcut manifest, implement the accessible quick-control view, add result and error presentation, then test consent, undo, and persistence through the shared core. It must not duplicate persistence or bypass the Settings policy layer.

## Architecture

The crate is split into six boundaries:

1. **Value and schema:** `SettingValue` supports booleans, signed integers, strings, and string lists. `SettingRule` defines boolean, bounded integer, bounded string, bounded string-list, or choice validation. Every schema has a typed default, safety class, and privilege requirement.
2. **Registry:** apps implement `SettingsProvider` and return their schemas. The registry rejects invalid schemas and duplicate keys. Keys are lowercase, namespaced identifiers such as `explorer.show_hidden`.
3. **Backend:** `SettingsBackend` reads a current value and applies a value. Its declared kind is `AppPreferences`, `WindowsPreferences`, `SupportedSystemApi`, or `Registry`. The core returns the read-back value rather than assuming the requested value was applied.
4. **Policy:** protected keys and classes, unsupported settings, registry writes, backend/class mismatches, and missing consent fail before a backend read or write.
5. **Persistence:** `Persistence` loads and saves a versioned snapshot containing confirmed values, change records, and the next change ID. `MemoryPersistence` supports tests; `FilePersistence` provides local binary persistence using a temporary file and replacement.
6. **Store and history:** `SettingsStore` coordinates validation, apply, read-back, persistence, reports, and undo. `ChangeRecord` stores previous, requested, and actual values plus set/undo relationships.

Apps register settings through this small trait:

```rust
pub trait SettingsProvider {
    fn settings(&self) -> Vec<SettingSchema>;
}
```

The host registers all providers before opening the store. `register_providers` registers the built-in providers below; hosts can register additional providers such as Notifications. Persisted values are checked against the registered schemas at open; unknown keys, wrong types, invalid ranges, and invalid choices reject the snapshot instead of being applied silently. `PerUserConfigBackend::register_provider` registers the same additional schemas with the file backend before it opens. Reading or writing a key without a schema still fails, but a key that another app saved in the shared file is kept as it is and does not stop this app from loading.

## Real providers and defaults

| Provider | Keys and behavior | Defaults |
| --- | --- | --- |
| `ThemeSettingsProvider` | `appearance.theme` is a choice derived from `design_tokens::TokenSet`: light, dark, high-contrast, plus system. `appearance.startup` is `bloom`, `dream` or `cat`: the picture at the first sign-in (`design_tokens::ui::startup`). `theme_background` resolves actual token colors. | System, with light fallback when the consumer cannot supply an OS theme. Bloom. |
| `ReducedMotionSettingsProvider` | `accessibility.reduced_motion` is an app override. `effective_reduced_motion` ORs it with the OS preference so the app cannot disable an OS accessibility request. | False (no additional app override). |
| `ClipboardSettingsProvider` | Exposes entry count, per-entry bytes, total bytes, maximum age, sensitive filtering, hotkey, and excluded apps. `clipboard_config_from_values` produces the shared `ClipboardConfig`/`HistoryConfig`. | 100 entries, 4 MiB per entry, 16 MiB total, 30 days, sensitive filter on, Ctrl+Alt+V, and Clipboard's existing password-manager exclusions. |
| `EchoSettingsProvider` | `echo.drive_enabled` is a per-user boolean read by desktop-agent. A session must also explicitly request Drive consent; a client field alone cannot enable it. `echo.voice_drive` lets tasks spoken with the talk key use Drive; it needs `echo.drive_enabled` and `echo.show_pill`. `echo.agents` (off, needs `echo.show_pill`) lets Claude Code, Codex and similar programs ask for tasks, each confirmed on screen. `echo.engine`, `echo.engine_url`, `echo.model`, their `echo.big_*` pair and `echo.words` choose the engine, models and vocabulary; local unless a cloud engine is picked by name. `echo.cloud_sees_screen` (off) lets a cloud engine see the screen's names, text and picture. | False; Guide remains the default and Confirm/Deny are never auto-approved. |
| `PillSettingsProvider` | `jarvis.pill.enabled`, `jarvis.pill.show_over_fullscreen`, and `jarvis.pill.reduced_motion` are per-user booleans, and `jarvis.pill.companion` is a pet id, a pet code or `none` (default `sunset`), `jarvis.pill.my_pets` lists added pet codes, consumed by `jarvis_pill::settings::config_from_values`/`config_from_backend`. Pill reduced motion is ORed with `accessibility.reduced_motion`. | Enabled, hidden over full screen, and no pill-specific reduced-motion override. |
| `UpdaterSettingsProvider` | `updates.channel`, `updates.pinned_version`, and `updates.automatic`. | Stable, no pinned version, automatic updates off. |
| `ScreenshotSettingsProvider` | Eight `screenshot.*` keys for hotkey, default mode, save folder, auto-save, sound, notification, annotation, and Notepad vault. `screenshot_config_from_values` produces the shared `ScreenshotConfig`. | Print Screen, region, no explicit save folder or vault override, auto-save off, sound on, notification on, annotation off. |

Clipboard age `0` means unlimited (`None` in `HistoryConfig`). Excluded apps use a typed string list and the Clipboard crate's normalization: basename, lowercase, and optional `.exe` removal. The backend sorts and deduplicates them; the read-back report shows the normalized actual value. Lists are capped at 256 items and 260 characters per item. Hotkeys require Ctrl or Alt, allow optional Shift, support one alphanumeric/function/named key, reject Windows-logo shortcuts, and are canonicalized before storage.

The lightweight `clipboard-config` crate preserves the fields, defaults, validation, exclusions, and normalization from `clipboard-history` at commit `17ce9ff657dd12b5ec37dbdd26d0c16d4cdb3baa`. It deliberately excludes the Clipboard UI, capture, and cryptography. PR #22 still has a fixed Ctrl+Alt+V host and must consume this crate before non-default hotkeys can take effect there.

The dependency-free `screenshot-config` crate similarly shares Screenshot's defaults and validation without making Settings depend on the capture app. Screenshot hotkeys default to Print Screen, reject Windows-reserved/dangerous combinations and Ctrl+Alt+V, and canonicalize before storage. Save folders must be empty or absolute local paths; UNC, device, traversal, and reserved-name components are rejected. Screenshot's `config show/set/path` commands use this same store and read values back after writing. See `docs/screenshot/DESIGN.md` for all eight keys and restart semantics. Empty `screenshot.notepad_vault` selects Notepad's default vault; a custom value must be an absolute local path.

## Apply and result sequence

A set operation performs these steps in order:

1. Resolve the registered schema and validate the requested value.
2. Enforce protected-key, safety-class, backend-kind, and privilege policy.
3. Read the previous value, falling back to the schema default when the backend has no value.
4. Return a no-op report without writing when the previous and requested values are equal.
5. Call the backend, then read the actual value back. A missing read-back is an explicit error.
6. Validate the actual value, record any validation divergence, and append a change record containing previous, requested, and actual values.
7. Persist the confirmed actual value and history. Persistence failure is returned in the apply report; it is never presented as a successful save.
8. Return an `ApplyReport` containing the actual value, whether it matches the request, any actual-value validation error, and persistence status. UI must render this report rather than merely echoing the request.

A backend error or read-back failure is surfaced as an error. Backend implementations must make write failure semantics explicit and must not report success without a readable result. A crashed or malicious backend cannot be made transactional by this core; Windows backend review must cover partial-write behavior and recovery.

## Safety policy

| Setting or backend | Core behavior |
| --- | --- |
| Ordinary app preference on `AppPreferences` | Allowed after schema validation |
| Supported system setting on `SupportedSystemApi` | Allowed only for a reviewed schema and supported API |
| `WindowsPreference` on `WindowsPreferences` | Allowed after schema validation. None of them needs privilege |
| Privileged setting | Requires `Consent::Granted` for each apply and each undo |
| Defender, Secure Boot, TPM, or Windows Update key | Always rejected before backend access, even if a schema mislabels it |
| `ProtectedSecurity` class | Always rejected before backend access |
| `Unsupported` class | Always rejected before backend access |
| `Registry` backend | Always rejected before backend access |
| App preference presented by a system backend, or system setting presented by an app backend | Rejected as a backend/class mismatch |

### Windows preferences

`apps/settings/app/src/prefs.rs` holds one fixed list of 55 settings of the signed-in user, the same ones that Windows' own Settings changes. The rules for that list:

- Only `HKEY_CURRENT_USER`, or a documented call such as `SystemParametersInfoW`. Never a machine-wide key, a policy key, a service or a driver.
- Each has a schema with every value it may take, is read back after a change, and can be undone. A change that Windows does not keep is reported as such.
- Nothing about Defender, updates, Secure Boot, TPM, drivers or the Store.
- Nothing is changed until the person changes it, or says yes to Setup's question after the first install.

Where Microsoft documents the names, they were checked against its [Windows 11 settings reference](https://learn.microsoft.com/en-us/windows/apps/develop/settings/settings-windows-11) and [common settings reference](https://learn.microsoft.com/en-us/windows/apps/develop/settings/settings-common), read 2026-12-23. The rest, such as the switches for adverts, are the values that Windows 11's Settings writes. Microsoft does not promise to keep those, so a Windows update can make one stop working. It then says "Windows does not say how this is set" or does nothing; it cannot break the sign-in.

`appearance.dark_when` (`off`, `sunset` or `hours`), `appearance.dark_from` and `appearance.dark_until` are LyfeOS's own. Session looks at them once a minute, except during a game, and changes Windows' light or dark mode only when the evening begins or ends.

`performance.mode` (`normal`, `gaming`, `saver`, `minimal` or `ai`) is LyfeOS's own too. While Saver or Minimal is on, Session turns Windows' animations off, and in Saver it also picks the Power saver plan. Both go back afterwards: [the rules](../session/DESIGN.md#performance-modes).

### Tracking

`apps/settings/app/src/tracking.rs` holds the things that only an administrator can stop, for the whole PC. Usage data, web results in the Start menu, activity history, and sharing updates with other PCs are there since 2026-12-23, when Marie asked for them to be off by default. Recall and Click to Do, AI in Paint, online tips in Windows Settings, and Remote Assistance joined on 2026-12-24 ([why these](TWEAKS.md)). With Recall off, Windows deletes the pictures it saved.

- Only documented policies (under `Software\Policies`, or `Policies` of `CurrentVersion` for Paint and the tips), and one service, `DiagTrack` (Connected User Experiences and Telemetry). Home and Pro read `AllowTelemetry` 0 as 1, so the service is what stops the rest. Microsoft lists it as [OK to disable](https://learn.microsoft.com/en-us/windows/iot/iot-enterprise/optimize/services) for Windows IoT Enterprise, a guide for fixed-purpose devices.
- Settings starts a second copy of itself through the Windows permission prompt. That copy takes the known names only, makes the change and ends. Nothing stays behind with rights.
- On again means the policy values are deleted and the service starts with Windows, as in a new Windows.
- Afterwards the values are read back, and the service manager is asked. What Windows kept is reported.
- Left alone: crash reports (`WerSvc`), Defender, Windows Update, the hosts file, Secure Boot and TPM.
- Known side effect: [Smart App Control](https://support.microsoft.com/windows/smart-app-control-faq-285ea03d-fa88-4d56-882e-6698afdb7003) may be off while optional diagnostic data is off.

### Calendar from the taskbar clock

`apps/settings/app/src/clock.rs` is the only exception to "no injection". Marie asked for it on 2026-12-24 ([decision 0011](../wiki/decisions/0011-taskbar-clock.md)).

- Off by default. Turning it on names the broken taskbar and the banned game account and needs a yes; **Not now** has the keyboard at the start. Without Windhawk, the same question asks to download it, and accepting starts WinGet.
- Settings writes one number of its own in `HKCU\Software\LyfeOS\Calendar`, starts WinGet for Windhawk when asked, and copies the add-on's text. It never writes to Windhawk's files or settings, and has no injector.
- The person limits Windhawk to Explorer and pastes the add-on. Windhawk 1.7.3 has no supported way for another program to do that.
- **Remove** turns it off and uninstalls Windhawk with WinGet.

### Extras of Windows

`apps/settings/app/src/extras.rs` holds the apps that can go. Setup offers them all but Outlook and Weather after the first install, and Enter means yes. Settings, Apps removes or gets back each one.

- For this user only, with Windows' own `PackageManager`, as its Settings app does. The person is told first that what an app saved on the PC goes with it.
- **Get it** opens the app's page in the Store.
- Never on the list: Store, App Installer, Xbox and Gaming Services, WebView2, OneDrive, Sticky Notes.
- **Edge** (Marie asked on 2026-12-23): LyfeOS opens Windows' list of installed apps, where the person presses Uninstall. Microsoft offers that button [in the European Economic Area](https://blogs.windows.com/windows-insider/2025/06/02/updates-to-windows-for-the-digital-markets-act/). Its uninstaller [refuses every other caller](https://learn.microsoft.com/en-us/answers/questions/2136213/edge-uninstallation-fails-through-command-line-but). WinUtil, Win11Debloat and ReviOS get past that with a fake file or a disguised program; LyfeOS does not. It refuses while Edge is the only browser. WebView2, which other apps need, stays.

### Shortcuts

Every LyfeOS shortcut that works from any app comes from one list, [`crates/hotkeys`](../../crates/hotkeys/README.md), and the page is made from that list, so a new shortcut is on it by itself. Shortcuts inside one app (Ctrl+S in Notepad) are not on it, and the keys of a setup stay in Workspaces.

- Pressing a button waits for new keys. Only then Windows shows Settings every key first (`WH_KEYBOARD_LL`), so that keys that are taken do not open their app. Esc, a click on the button or another window in front ends it. Nothing is kept but the chosen keys.
- Keys that Windows, another app or another LyfeOS shortcut has are refused with the reason. So are keys that would break typing, such as Ctrl+C.
- Open apps get a window message and take the new keys at once. JARVIS and Dictation take them when they start.
- **The Windows key** (Marie asked on 2026-12-24) is off by default. How it works is in [Helper](../../apps/helper/README.md). It puts nothing into another program and changes nothing in Windows.

### PC check-up

One page that only reads, each time it opens (`checkup.rs`):

- Memory: the speed now against the speed it is sold for. Both come from the BIOS tables (`GetSystemFirmwareTable`, no administrator). With EXPO or XMP off many BIOSes name only the slow standard speed, so the number in the part number, such as `F5-6000J3038F16G`, counts too. A name without such a number gives no warning.
- Each screen: its refresh rate against the highest at the same size, with a button to Windows' own page.

- The graphics card: whether it plans its own work (HAGS, asked with `D3DKMTQueryAdapterInfo`), and the version and age of a Radeon driver. LyfeOS does not ask AMD for the newest one; a driver older than 90 days gets a hint, and a button opens AMD's page.
- Crashes of the last 30 days, from Windows' own System log: blue screens (`WER-SystemErrorReporting` 1001), hardware errors (`WHEA-Logger`, without its information lines) and sudden stops (`Kernel-Power` 41). Nothing leaves the PC.

LyfeOS never changes the BIOS and does not set the refresh rate.

### Tweaks

Their own page since Marie asked for it on 2026-12-24. [All 90 tweaks we looked at](TWEAKS.md), and why most are not here. Each is a switch that goes back the same way, and those of this user also have an Undo.

**Did a change help my game?** (`measure.rs`, `frames.rs`) is the before and after test. A second copy of Settings, started through the Windows permission prompt, waits up to 5 minutes for a game on the whole screen, lets it run for 10 seconds, and then listens for a minute to when it hands over a picture. A sound marks the beginning and the end.

- It listens with Event Tracing for Windows, to the DXGI, Direct3D 9 and graphics kernel providers, as [PresentMon](https://github.com/GameTechDev/PresentMon) (MIT) does. The event numbers were looked up there; no code was taken. Nothing is loaded into the game.
- It writes no file as administrator: the answer is the number the copy ends with. Settings keeps the last two in `measure.json`.
- "The slowest moments" is the rate of the slowest hundredth of the pictures. A difference under 5% counts as none.
- Limits: frames made up by the driver (AFMF) are not seen, and a game whose window belongs to another process than its pictures is not measured.

**If something misbehaves** has switches that are no speed-up but can cure a fault. Two are in the power plan of this user. Two are for the whole PC and ask for permission (`whole_pc.rs`): fast startup (`HiberbootEnabled`), and Energy Efficient Ethernet of cable cards (`*EEE`, [Microsoft's name for it](https://learn.microsoft.com/en-us/windows-hardware/drivers/network/standardized-inf-keywords-for-power-management)). On again puts back what the card's maker chose.

**Power mode of Windows** uses `PowerSetUserConfiguredACPowerMode`, which Windows 10 does not have; there the row says so. **Less delay for games in a window** changes one name in `DirectXUserGlobalSettings` and keeps the others. Microsoft does not document that text.

### What opens at sign-in

`apps/settings/app/src/startup.rs` names the six places: this user's and everyone's `Run` keys (also the 32-bit one), both Startup folders, and Store apps. Switching one off writes what Task Manager writes (`StartupApproved`, or `State` of a Store app's task) and nothing is removed. Microsoft does not document those values, so each is read back.

- Those for everyone need the Windows permission prompt. The second copy of Settings takes one place and one name, and only if that name is in the list there.
- Scheduled tasks and services that start with Windows are not shown.
- `windows.apps.background` (Store apps in the background) is one switch for all of them. Windows 11 has no such switch in its own Settings, only one for each app, so it needs a check on a real PC.

Ideas compared, no code copied (read 2026-12-23): [Atlas](https://github.com/Atlas-OS/Atlas) (b0b090c, GPL-3.0), [ReviOS playbook](https://github.com/meetrevision/playbook) (c9cdbd1, CC BY-SA 4.0), [WinUtil](https://github.com/ChrisTitusTech/winutil) (aae4578, MIT), [Win11Debloat](https://github.com/Raphire/Win11Debloat) (c257c53, MIT), [tiny11builder](https://github.com/ntdevlabs/tiny11builder) (no licence file).

Protected key prefixes are `windows.defender`, `windows.secure_boot`, `windows.tpm`, and `windows.update`. Both the key guard and the schema class are required; classification alone is not trusted.

The crate is headless and cannot display a prompt itself. `Consent::Granted` is the boundary between UI and core: a UI may construct it only after asking immediately before the operation. The prompt must name the setting, previous and requested values, required privilege, supported API, and undo behavior. Consent is not persisted. A denied or absent prompt must result in no backend call.

Read-only security status, if ever needed, belongs in a separately reviewed feature using supported APIs and explicit user action. It is not part of this core.

## Reversible change log

Each completed set appends a `Set` record with:

- monotonically increasing ID and setting key;
- previous value;
- requested value;
- actual read-back value;
- an optional link to the set record being undone.

Records are immutable; undo appends a new record instead of rewriting history. `undo_last` selects the newest set record that has no confirmed undo record. It validates the old value against the current schema, repeats all safety and consent checks, applies the old value, reads back the result, and appends an `Undo` record. The undo record itself stores its own previous, requested, and actual values. It links to the original set, and counts as confirmed only when its actual result is valid and matches the restoration request. Divergence remains visible and leaves the original set eligible for a later undo attempt.

`reset_to_default` applies the schema default through the same sequence as a set, with one difference: it does not require the current stored value to pass validation, so a corrupted value can be repaired. Protected, unsupported, registry and mismatched settings are still refused before any backend access, and privileged settings still need consent. The reset is recorded as a `Set` record whose previous value may be invalid. Undo of such a record is refused by validation, so an invalid value is never restored; undo of a reset from a valid value works normally. Resetting a value that is already the default is a no-op with no write and no history.

`undo` reverts one chosen change. It is refused while a newer change of the same setting stands, so reverting an older value cannot overwrite a newer one unnoticed. `record_outside_changes` adds values that another app saved without this history, such as Control Centre's theme, so they can be undone too. Redo, history deletion, and silent log compaction are not supported. If a schema has been removed or changed so the old value is no longer valid, undo fails closed.

`ChangeRecord` implements `Display`; its description includes the operation, key, previous value, actual value, and requested value. `ApplyReport` separately exposes the actual result and persistence state for immediate presentation.

## Persistence and recovery

`FilePersistence` stores confirmed values and reversible history in a binary format with length limits and trailing-data checks. String lists use value tag 3; the format remains version 1 because the core has not been released outside the draft PR. Saves write and sync a temporary file in the same directory before replacement. Unix replacement uses `rename`; Windows replacement uses a same-directory backup and restores it if installing the new file fails.

`PerUserConfigBackend` separately stores actual provider values in typed, namespaced JSON. Version 2 is the first format written for these real providers. Its `values` map uses tagged `SettingValue` objects and rejects unknown fields, invalid values for keys it knows, and files over 1 MiB. The default Windows path is `%LOCALAPPDATA%\LyfeOS\Settings\config.json`; Linux tests always supply an explicit temporary path. The backend never reads or writes Clipboard history, the registry, or OS configuration.

Several apps share both files. Each save takes `<file>.lock` for itself (`settings::Lock`, up to 5 seconds, freed by the system when a program ends), reads the file again and changes only its own value or adds only its own record, so two apps saving at once lose nothing. History records of settings that another app registers are kept and not refused. `tests/together.rs` covers this. One limit: the version 1 upgrade on a plain read does not take the lock.

For migration compatibility, version 1 is defined as a flat prototype document with `theme`, `reduced_motion`, and a `clipboard` object containing `max_entries`, `max_age_seconds`, `hotkey`, and `excluded_apps`. On first access, a valid v1 file is upgraded immediately to v2: `high_contrast` becomes `high-contrast`, hotkeys and app names are normalized, null age becomes `0`, and newly introduced retention/sensitive-filter fields receive Clipboard defaults. Migration creates no user-change history entry. Invalid v1 data and unknown future versions fail without rewriting the file. No released per-user file exists on `main`; the v1 shape is an explicit compatibility decision for this draft, not a claim about a deployed format.

Both file backends use same-directory temporary files and `sync_all`. The Windows host must test crash recovery, ACL inheritance, backup inclusion, and concurrent-process behavior on the target filesystem. Saves by several apps take a lock (see above); tested on Linux and in Wine, not on Windows. Callers must check available space and avoid credentials in setting values. Invalid snapshots are never applied to system settings automatically.

The complete history is retained so every completed change remains reversible. A future export or compaction feature requires an explicit product decision and must not silently discard undo information.

## Verification

Linux tests cover the original fake backend and the real per-user file backend. Provider tests verify token-derived choices and colors, Clipboard and Screenshot defaults/conversions, pill toggle defaults/persistence/undo, normalization, restart persistence, LIFO undo, validation without file changes, privileged/unknown-write rejection, v1→v2 migration, and fail-closed handling of invalid or future files. Screenshot integration tests separately verify that additionally registered Notification schemas and Screenshot keys share one per-user file. Clipboard config, Screenshot config, and design-token suites run independently.

Run from the repository root:

```text
cargo fmt --manifest-path apps/settings/Cargo.toml -- --check
cargo test --manifest-path apps/settings/Cargo.toml
cargo clippy --manifest-path apps/settings/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path crates/clipboard-config/Cargo.toml
cargo test --manifest-path crates/screenshot-config/Cargo.toml
cargo test --manifest-path crates/design-tokens/Cargo.toml
cargo check --manifest-path apps/settings/Cargo.toml --target x86_64-pc-windows-msvc --all-targets
```

The MSVC command is a compile-check, not a claim that Windows behavior has been run. Install the target with `rustup target add x86_64-pc-windows-msvc` when needed. Final Windows validation requires physical Windows 11 testing of the per-user path, ACLs, file replacement and migration, plus accessibility review. Any future system backend or privileged behavior requires separate explicit approval.

## Milestones and acceptance criteria

1. **Core and real providers (this change):** typed registration, fail-closed policy, theme/reduced-motion/Clipboard providers, per-user versioned config, migration, actual-result reports, reversible history, Linux tests, and MSVC compile-check.
2. **Settings UI:** accessible detailed browser, schema explanations, apply reports, history, and undo; no OS integration.
3. **Owner-crate integration:** Screenshot consumes `screenshot-config` and exposes validated `config show/set/path` commands. Clipboard still must consume `clipboard-config` and register its configurable hotkey; UI consumers must resolve System theme and OR reduced motion with OS preferences.
4. **Control Centre (later):** curated quick controls using only the reviewed shared core. Any system backend remains a separate approval gate.

This increment is accepted when all Linux tests and lint checks pass, the MSVC all-target compile-check passes, protected and privileged tests prove no unapproved backend call occurs, migration preserves valid v1 values without rewriting invalid files, and a reopened store reproduces values and history. No performance or Windows compatibility claim is made without measurements. The initial core-overhead budget to measure during UI integration is below 5 ms per operation excluding backend and storage I/O, with no idle resident process; this is a budget, not a benchmark result.
