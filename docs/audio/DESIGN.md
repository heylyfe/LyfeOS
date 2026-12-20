# Audio core design

Status: P2 core prototype. The Windows backend is compile-checked only until it is tested on physical Windows 11 hardware. This is a clean-room design inspired by EarTrumpet's mixer workflow; no EarTrumpet, decibar, or Sonora source is imported.

## Scope

- Enumerate audio render (output) endpoints and report their current availability and default-output selection.
- Enumerate audio sessions on a selected output endpoint as applications, with normalized per-session volume and mute controls.
- Set one application's volume or mute state and set the default output endpoint.
- Emit device connected, disconnected, and default-output-changed notifications so a UI can refresh.
- Provide a deterministic fake backend for Linux tests and a Windows Core Audio backend using WASAPI session/endpoint APIs and `IMMDeviceEnumerator` notifications.

An application is represented by one WASAPI audio session. A process can own multiple sessions; the session instance identifier, process ID, and endpoint ID together form the opaque application identity. A future UI may group sessions by process, but this core does not hide that distinction.

## Non-goals and boundaries

- No process CPU, memory, disk, network, GPU, history, or gaming-profile collection. Argus owns process/system monitoring; Audio must not recreate it.
- No audio capture, recording, effects, DSP, enhancements, spatial audio, routing policies, or background service.
- No driver installation or modification, device removal, endpoint renaming, endpoint visibility changes, exclusive-mode changes, or Windows settings beyond application volume/mute and the default output endpoint.
- No elevation, injection, shell replacement, or automatic changes. Every mutation is an explicit caller request.
- No persisted volume/default-device cache presented as live state. Persistence and UI presentation are separate future work.

## Public model

The `audio_core` library exposes:

- `DeviceId`: an opaque, non-empty endpoint identifier. It is not assumed to survive disconnect/reconnect.
- `DeviceState`: `Active`, `Disabled`, `NotPresent`, or `Unplugged`.
- `OutputDevice`: endpoint ID, display name, and current device state.
- `DeviceSnapshot`: the current endpoint list plus the current default output ID, if any.
- `ApplicationId`: endpoint ID, WASAPI session instance ID, and process ID.
- `ApplicationVolume`: application identity, session display name, normalized volume, and mute state.
- `Volume`: a validated finite scalar in `0.0..=1.0`; invalid and NaN values are rejected before reaching a backend.
- `AudioEvent`: `DeviceConnected`, `DeviceDisconnected`, and `DefaultOutputChanged`. Notifications are hints to requery, not authoritative snapshots.
- `AudioError`: typed unknown/unavailable device, unknown session, access-denied, unsupported-operation, and backend failures. An endpoint disappearing during an operation is an expected recoverable outcome, not a panic.

## Backend contract

`AudioBackend` provides:

1. `output_devices()` returning a `DeviceSnapshot`.
2. `applications(device_id)` returning current session volume/mute state for one endpoint.
3. `set_application_volume(id, volume)` and `set_application_mute(id, muted)`.
4. `set_default_output(device_id)`.
5. `subscribe(listener)` returning an `EventSubscription`; dropping the subscription unregisters the listener.

Device and application mutations take IDs obtained from a recent snapshot. Backends must re-resolve those IDs and verify current availability before mutating. In particular, a cached `IMMDevice`, session pointer, volume, mute value, or default-device value must not be treated as proof that the endpoint still exists.

The contract is intentionally apartment-thread-affine rather than `Send + Sync`, because the Windows implementation uses COM. The fake may still be cloned and exercised concurrently in tests. Listeners must not call back into a backend while a fake backend's internal lock is held; the fake invokes listeners after releasing its locks.

## Freshness and unavailable devices

The Windows backend caches only COM infrastructure needed to issue queries, never audio values:

- Every device snapshot re-enumerates render endpoints, reads each endpoint's current state/name, and separately queries the current default endpoint.
- Every application listing reopens the requested endpoint, activates its current session manager, enumerates current sessions, and calls `GetMasterVolume`/`GetMute` for each session.
- Every mutation reopens the endpoint and re-resolves the session before calling `SetMasterVolume`/`SetMute` or the default-endpoint policy method.
- Device notifications carry no volume, mute, or availability snapshot. A UI responds by calling the trait again and tolerates IDs that vanished since its previous snapshot.
- Unknown, disabled, not-present, and unplugged endpoints are rejected for session access and default switching. Partial enumeration failures are returned as errors rather than silently represented as successful empty state.

A successful mutation describes the API call, not a permanently cached value. A later read remains authoritative because Windows, another application, or the user may change the value at any time.

## Windows mapping and threading

- `IMMDeviceEnumerator` + `EnumAudioEndpoints(eRender, DEVICE_STATE_MASK_ALL)` for output devices; `GetDefaultAudioEndpoint(eRender, eConsole)` for the default used by the mixer. The default role is explicit so the core does not implicitly change communications or other roles.
- `IMMDevice::Activate(IAudioSessionManager2)`, `EnumAudioSessions`, `IAudioSessionControl2`, and `ISimpleAudioVolume` for per-session identity, volume, and mute.
- `IMMNotificationClient` for endpoint added/removed/state/default notifications. Registration is tied to an `EventSubscription` and is unregistered on drop.
- The default-output setter uses the user-mode Core Audio `IPolicyConfig` COM interface and calls only `SetDefaultEndpoint` for `eConsole`. This interface is not a driver interface. Its use is isolated because it is less formally documented than WASAPI; physical Windows validation and an upstream API review remain release gates. No visibility or other policy methods are called.
- COM is initialized for the backend's apartment and released after its last enumerator/subscription reference is gone. Backend and subscription types remain on that thread. Callback code performs no blocking enumeration or mutation; it only forwards an event hint.

The implementation uses Rust FFI generated by the `windows` crates. Windows code is `cfg(windows)`-gated and the Windows dependency is target-specific, so Linux tests do not link to or emulate Windows system DLLs.

## Fake backend and tests

`FakeBackend` is an in-memory state machine, not a second production audio implementation. It supports adding/removing devices and sessions, changing device state/default selection, and inspecting emitted events. Its trait methods enforce the same unknown/unavailable-device and unknown-session rules as the Windows contract.

Tests cover:

- Volume boundary validation, including NaN and infinity.
- Listing devices/default selection and per-application volume/mute round trips.
- Rejecting mutations for missing, disconnected, disabled, and unplugged devices and for stale session IDs.
- Connect, disconnect, and default-change event delivery, including automatic unsubscription on drop.
- Default-device removal producing a safe empty default in the fake and requiring consumers to requery.
- Listener callback behavior without lock re-entrancy deadlocks.

## Verification and delivery gates

- Run `cargo fmt --check`, `cargo test`, and `cargo clippy` for `apps/audio` on Linux.
- Run `cargo check --target x86_64-pc-windows-msvc` for the Windows backend. This proves type/API compilation only; it does not prove COM behavior, device hotplug behavior, or audible output.
- Physical Windows acceptance later must cover two or more output endpoints, per-app volume/mute against the Windows mixer, unplug/reconnect, default changes from both Windows and this core, devices disappearing during calls, and subscription cleanup. Record actual results; do not claim them from cross-compilation.
- No CI workflow exists at the time of this design, so there is no existing workflow to extend. If one is introduced later, it should run the Linux tests and a Windows-target `cargo check` for this crate.
- Performance baseline and accessibility/screenshots apply to a future UI, not this headless core. No benchmark or physical-hardware result is claimed here.

Rollback is removal of the standalone `apps/audio` crate and this design document; no installer, service, driver, or persistent Windows setting is added by the core prototype.
