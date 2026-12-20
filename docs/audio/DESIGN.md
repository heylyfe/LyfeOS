# Audio core design

Status: P2 core prototype. The Windows backend is compile-checked only until it is tested on physical Windows 11 hardware. This is an original Rust implementation inspired by EarTrumpet's mixer workflow; no EarTrumpet, decibar, or Sonora binaries or source files are imported. See [RESEARCH.md](RESEARCH.md) for product comparisons, licences, Bluetooth cases, and the supported-only API decision.

## Scope

- Enumerate audio render (output) endpoints and report their current availability and default-output selection.
- Enumerate audio sessions on a selected output endpoint as applications, with normalized per-session volume and mute controls.
- Set one application's volume or mute state, capture/apply explicit per-app presets, enter/restore an explicit meeting-mode preset, and cycle ordered favourite outputs when the backend reports that capability. The default Windows constructor is supported-only; global default switching requires explicit undocumented opt-in, with manual Settings links as the fallback.
- Emit device connected, disconnected, and default-output-changed notifications so a UI can refresh.
- Provide a deterministic fake backend for Linux tests and a Windows Core Audio backend using WASAPI session/endpoint APIs and `IMMDeviceEnumerator` notifications.

An application is represented by one WASAPI audio session. A process can own multiple sessions; the session instance identifier, process ID, and endpoint ID together form the opaque application identity. A future UI may group sessions by process, but this core does not hide that distinction.

## Non-goals and boundaries

- No process CPU, memory, disk, network, GPU, history, or gaming-profile collection. Argus owns process/system monitoring; Audio must not recreate it.
- No audio capture, recording, effects, DSP, enhancements, spatial audio, automatic routing policies, persisted per-app route changes, or background service.
- No global keyboard/mouse hooks, automatic focus/process triggers, telemetry, remote control, or automatic updates. A future UI must own explicit hotkey registration and conflict/sleep handling.
- No driver installation or modification, device removal, endpoint renaming, endpoint visibility changes, exclusive-mode changes, or Windows settings beyond application volume/mute and the default output endpoint.
- No elevation, injection, shell replacement, or automatic changes. Every mutation is an explicit caller request.
- No persisted volume/default-device cache presented as live state. Persistence and UI presentation are separate future work.

## Public model

The `audio_core` library exposes:

- `DeviceId`: an opaque, non-empty endpoint identifier. It is not assumed to survive disconnect/reconnect.
- `DeviceState`: `Active`, `Disabled`, `NotPresent`, or `Unplugged`.
- `OutputDevice`: endpoint ID, display name, and current device state.
- `DeviceSnapshot`: the current endpoint list plus the current default output ID, if any.
- `OutputFavorites` and `SwitchDirection`: ordered, deduplicated endpoint IDs and next/previous selection. Unavailable favourites remain configured but are skipped using a fresh snapshot.
- `AudioCapabilities` and `SoundSettingsPage`: explicit default-switch/settings-handoff capabilities and the supported Settings destinations.
- `ApplicationId`: endpoint ID, WASAPI session instance ID, and process ID.
- `ApplicationVolume`: application identity, session display name, normalized volume, and mute state.
- `ApplicationPreset` and `PresetApplyReport`: explicit per-session volume/mute capture and independent setter results. Reports are not atomic and do not claim readback.
- `MeetingModeAction`, `MeetingModePreset`, and `MeetingModeSession`: explicit mute/lower meeting mode for every captured session across all active outputs except the chosen call app, with the original non-call preset retained for restoration and per-session enter/restore reports.
- `Volume`: a validated finite scalar in `0.0..=1.0`; invalid and NaN values are rejected before reaching a backend. `step_up`/`step_down` apply a validated step and clamp at the endpoints for keyboard-accessible controls.
- `AudioEvent`: `DeviceConnected`, `DeviceDisconnected`, and `DefaultOutputChanged`. Notifications are hints to requery, not authoritative snapshots.
- `AudioError`: typed unknown/unavailable device, unknown session, no active favourite output, access-denied, unsupported-operation, and backend failures. An endpoint disappearing during an operation is an expected recoverable outcome, not a panic.

## Backend contract

`AudioBackend` provides:

1. `output_devices()` returning a `DeviceSnapshot`.
2. `applications(device_id)` returning current session volume/mute state for one endpoint.
3. `set_application_volume(id, volume)` and `set_application_mute(id, muted)`.
4. `set_default_output(device_id)`.
5. `subscribe(listener)` returning an `EventSubscription`; dropping the subscription unregisters the listener.
6. `capabilities()` and `open_sound_settings(page)` for honest supported-only behavior and explicit user-assisted fallback.
7. `cycle_default_output(favorites, direction)` for fresh active-favourite selection, capability checking, and default readback. It never opens Settings automatically.

`ApplicationPreset::capture_for_device` reads current sessions through the trait. `ApplicationPreset::apply` attempts volume and mute independently for every entry, continues after errors, and returns per-entry setter results; it does not include default/routing changes or claim atomic application/readback.

`MeetingModePreset::capture` takes a fresh output snapshot, rejects a missing/inactive call device before any mutation, and captures sessions from every active output. `capture_for_device` and `enter_for_device` provide an explicitly device-scoped alternative. `MeetingModePreset::enter` performs the all-active-output capture and one meeting-preset application, returning a `MeetingModeSession` with the enter report and retained restore preset. `MeetingModeAction::Mute` preserves each targeted volume and sets mute; `Lower(cap)` reduces volumes above the cap, never raises quieter apps, and preserves mute. Both operations reuse `ApplicationPreset::apply`, so volume and mute setter results are reported independently for every targeted session.

The call app is identified by its full `ApplicationId` and excluded from both the meeting and restore presets, so exemption is session-specific like the existing mixer model. It is never written, preserving any adjustments made during the call. Restoration covers every captured non-call session, including sessions whose enter operation failed, and may be retried after an unavailable device returns. Sessions on outputs that are already inactive at capture and sessions created after capture are not added or changed. Capture/validation errors return before mutation. After capture succeeds, enter and restore continue after stale sessions/unavailable devices during setter calls and return per-session results; neither is atomic nor proof of readback. Meeting mode enumerates through `output_devices`/`applications` and mutates only through `set_application_volume`/`set_application_mute`, never default-device, routing, driver, or undocumented interfaces.

Device and application mutations take IDs obtained from a recent snapshot. Backends must re-resolve those IDs and verify current availability before mutating. In particular, a cached `IMMDevice`, session pointer, volume, mute value, or default-device value must not be treated as proof that the endpoint still exists.

The trait does not require `Send + Sync`, allowing the Windows implementation to remain apartment-thread-affine through `Rc`; the fake is independently `Send + Sync` and may be cloned across threads. Fake listeners run after internal locks are released, so they can requery without lock re-entrancy deadlocks.

## Freshness and unavailable devices

The Windows backend caches only COM infrastructure needed to issue queries, never audio values:

- Every device snapshot re-enumerates render endpoints, reads each endpoint's current state/name, and separately queries the current default endpoint.
- Every application listing reopens the requested endpoint, activates its current session manager, enumerates current sessions, queries `ISimpleAudioVolume` from each session control, and calls `GetMasterVolume`/`GetMute`. Sessions that do not expose `ISimpleAudioVolume` are omitted from the mixer; other enumeration failures are returned as errors rather than silently represented as successful empty state.
- Every session mutation reopens the endpoint and re-resolves the session before calling `SetMasterVolume`/`SetMute`. Meeting-mode capture enumerates current sessions on every active output before constructing its meeting/restore presets, and every enter/restore setter still re-resolves its endpoint and session. Every allowed default mutation reopens the active endpoint; quick cycling also uses a fresh favourite snapshot and requeries the actual default afterward. Supported-only default calls return `Unsupported` before mutation. Missing sessions and unavailable endpoints produce distinct errors.
- Device notifications carry no volume, mute, or availability snapshot. A UI responds by calling the trait again and tolerates IDs that vanished since its previous snapshot. Added/removed callbacks map directly to connected/disconnected hints; state callbacks map active to connected and every non-active state to disconnected, meaning logically unavailable rather than necessarily physically removed. Notifications can be duplicated and can mention non-render endpoints because the native callback does not supply a flow for every event; consumers must filter through a fresh `output_devices()` snapshot.
- Unknown, disabled, not-present, and unplugged endpoints are rejected for session access and default switching. `ISimpleAudioVolume` controls shared-mode sessions only; exclusive-mode streams are not modified and any resulting API error is returned.

A successful mutation describes the API call, not a permanently cached value. A later read remains authoritative because Windows, another application, or the user may change the value at any time. The core has no persistence layer, but Windows may persist requested session volumes and default endpoints across reboots; callers and owner tests must record and restore original values rather than assuming every mutation is session-only.

## Windows mapping and threading

- `IMMDeviceEnumerator` + `EnumAudioEndpoints(eRender, DEVICE_STATEMASK_ALL)` for output devices; `GetDefaultAudioEndpoint(eRender, eConsole)` for the default used by the mixer. The default role is explicit so the core does not implicitly change communications or other roles. Multimedia/communications role selection is a future API decision, not silently implied by this prototype.
- `IMMDevice::Activate(IAudioSessionManager2)`, `GetSessionEnumerator`, `IAudioSessionControl2`, and `ISimpleAudioVolume` for per-session identity, volume, and mute. Volume controls are queried from the enumerated `IAudioSessionControl`; `GetSimpleAudioVolume` is not used because an unknown GUID can create a new empty session. Meeting mode uses these same supported session controls only and does not construct the legacy policy interface.
- `IMMNotificationClient` for endpoint added/removed/state/default notifications. Registration is tied to an `EventSubscription` and is unregistered on drop. Only render/default-console notifications are forwarded as default-output changes.
- `WindowsAudioBackend::new()` is supported-only: default setters and cycling return `Unsupported` before mutation, while `open_sound_settings` offers explicit `ms-settings:sound` and `ms-settings:apps-volume` handoffs through `ShellExecuteW`. These links require a foreground user action, vary by Windows version/SKU, and have not been launched or validated here.
- Only `WindowsAudioBackend::new_with_undocumented_default_control()` enables the legacy user-mode `IPolicyConfig` path (`f8679f50-850a-41cf-9c72-430f290290c8`, reported Windows 7/8 and Windows 10 RS1+ layout; unverified on physical hardware). It calls only `SetDefaultEndpoint` for `eConsole`, with eight reserved slots and two property slots declaring the vtable position. This version-dependent interface is not a supported stable contract or a driver interface; physical validation and upstream API review remain release gates. No visibility or other policy methods are called or exposed.
- COM is initialized for the backend's apartment and released after its last enumerator/subscription reference is gone. Enumerator/policy creation uses `CLSCTX_INPROC_SERVER` rather than the broader `CLSCTX_ALL`; WASAPI session activation retains `CLSCTX_ALL` and remains an owner-test gate. Backend and subscription types remain on that thread. Callback code performs no blocking enumeration or mutation; it only forwards an event hint. Listener panics are caught and returned as `E_FAIL` so they do not unwind through the COM ABI when the profile uses unwinding; this path still requires physical Windows validation.

The implementation uses Rust FFI generated by the `windows` crates. Windows code is `cfg(windows)`-gated and the Windows dependency is target-specific, so Linux tests do not link to or emulate Windows system DLLs.

## Owner probe

`examples/audio_probe.rs` exercises the public trait without adding a service. `devices`, `apps`, `capabilities`, and `watch` are read-only. Settings links require explicit navigation commands; volume/mute/preset/default/cycle commands are separate, with `*-undocumented` names for optional legacy evaluation. `meeting-mute` and `meeting-lower` always use the supported-only constructor, capture/read back every active output, print per-session enter/restore results and fresh application state, hold for an explicit duration, then attempt restoration and readback. After a captured enter reports a setter/readback failure, they skip the hold and restore immediately; capture/validation errors return before any mutation. Interrupting or killing the probe can prevent automatic restoration, so the owner must retain the recorded baseline. Default/cycle/preset/meeting probes requery and print actual state, returning an error on readback mismatch. The probe is compile-checked but has not been run on Windows. Follow [the owner Windows checklist](OWNER_TEST_WINDOWS.md), including its supported-only and restoration steps, for physical validation.

## Provenance and dependencies

- `windows` and `windows-core` are pinned to exactly `0.101.0`; both declare `MIT OR Apache-2.0`. `Cargo.lock` records the complete transitive dependency set and checksums. No other third-party crates are used.
- The policy COM GUID and vtable order were cross-checked against [EarTrumpet's interface declaration](https://github.com/File-New-Project/EarTrumpet/blob/03f428d279b98eefb713349a09abe8c201c470c1/EarTrumpet/Interop/MMDeviceAPI/IPolicyConfig.cs) at commit `03f428d279b98eefb713349a09abe8c201c470c1`. Only COM interface facts and vtable ordering were consulted; the Rust declaration is newly written. EarTrumpet's licence is MIT text plus named-entity exclusions, not plain SPDX MIT; [RESEARCH.md](RESEARCH.md) records the exact terms and the no-reuse decision for all compared projects.
- WASAPI session behavior was checked against Microsoft's `ISimpleAudioVolume` and `IAudioSessionManager::GetSimpleAudioVolume` documentation. Direct session-control querying avoids the documented new-empty-session behavior of an unknown session GUID.

## Fake backend and tests

`FakeBackend` is an in-memory state machine, not a second production audio implementation. It supports adding/removing devices and sessions, changing device state/default selection, and inspecting emitted events. `connect_device` marks the device active, while repeated unchanged state transitions emit no duplicate event. Its trait methods enforce the same unknown/unavailable-device and unknown-session rules as the Windows contract.

Tests cover:

- Volume boundary validation, including NaN and infinity, plus clamped keyboard-style step up/down behavior.
- Listing devices/default selection and per-application volume/mute round trips.
- Rejecting mutations for missing, disconnected, disabled, and unplugged devices and for stale session IDs.
- Connect, disconnect, and default-change event delivery, including automatic unsubscription on drop.
- Default-device removal producing a safe empty default in the fake and requiring consumers to requery.
- Listener callback behavior without lock re-entrancy deadlocks.
- Favourite deduplication, next/previous wraparound, unavailable-device skipping/retention, no-active-output errors, and default readback.
- Supported-only mutation rejection and explicit Settings handoff recording.
- Preset capture/restore plus continuation after stale sessions and unavailable devices, with per-entry failure reports.
- Meeting-mode mute/lower behavior under supported-only capabilities, cross-output capture/restoration, call-app exclusion, no volume raising/unmuting, missing-call rejection, independent setter failures, stale-session continuation, unavailable call/other devices before/during/after enter, partial cross-output restoration, and restoration retry.

## Verification and delivery gates

- Run `cargo fmt --check`, `cargo test`, and `cargo clippy` for `apps/audio` on Linux.
- Run `cargo check --all-targets --target x86_64-pc-windows-msvc` for the Windows backend and probe. This proves type/API compilation only; it does not prove COM behavior, device hotplug behavior, or audible output.
- Physical Windows acceptance must follow [the owner checklist](OWNER_TEST_WINDOWS.md): two or more output endpoints, per-app volume/mute and preset readback against the Windows mixer, meeting-mode mute/lower/restore with call-app exclusion and partial/unavailable-device cases, supported-only rejection and Settings handoff, unplug/reconnect, devices disappearing during calls, subscription cleanup, and restoration. Any legacy default/cycle evaluation is optional, explicitly approved, and reported separately. Record actual results; do not claim them from cross-compilation.
- No CI workflow exists and PR #41 reported no checks or workflow runs during this review. Local Linux tests and Windows-target checks are the current evidence. If a workflow is introduced later, it should run Linux tests and Windows-target all-target checks for this crate.
- Performance baseline and accessibility/screenshots apply to a future UI, not this headless core. No benchmark or physical-hardware result is claimed here.

Code rollback is removal of the standalone `apps/audio` crate and its documentation; no installer, service, or driver is added. Runtime rollback is separate: restore any application volume/mute and default endpoint values changed during testing, including values Windows may have persisted.
