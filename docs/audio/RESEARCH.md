# Audio improvement research

Research checked 2026-12-20 UTC. This is a source comparison for engineering planning, not legal advice or a claim that any product was executed. No Windows 11 runtime result is claimed. Primary project sources and Microsoft documentation are preferred; unofficial EarTrumpet download/impersonator sites found during search were rejected.

## Decision summary

- **Copy ideas, not implementations or assets.** Build an independent Rust core. EarTrumpet's custom licence exclusions, Volume²'s no-derivatives licence and partial repository, and SoundSwitch's GPLv3-or-later code make source/asset reuse inappropriate without a separate owner legal review.
- **Keep the first two improvements small and explicit:** favourites-based quick output cycling with availability fallback, and per-app volume/mute presets with per-session failure reports.
- **Do not put global hotkeys, low-level keyboard/mouse hooks, automatic foreground/process triggers, telemetry, remote control, or automatic updates in this core.** A future UI can map an explicit user action to these core operations.
- **Treat Bluetooth and hotplug events as hints.** Re-read active endpoints and sessions, retain favourite IDs while unavailable, skip inactive targets, and report stale-session/device failures without panicking or claiming an atomic result.
- **Make supported-only behaviour the default.** The existing undocumented default-device path must be explicit opt-in, isolated, and identified as unverified on physical Windows.

## Product comparison

| Source | Useful ideas to copy independently | What to skip and why |
|---|---|---|
| [EarTrumpet README at `3e76d912`](https://github.com/File-New-Project/EarTrumpet/blob/3e76d9128c4d6279edcbcc421396dd8cd0097d85/README.md) | Standalone per-app mixer; clear default/output feedback; moving an app between outputs as a user concept; configurable actions/hotkeys in a future accessible UI. | Peak meters and always-on visualization; Store/automatic updates; Bugsnag crash collection documented in [PRIVACY.md](https://github.com/File-New-Project/EarTrumpet/blob/3e76d9128c4d6279edcbcc421396dd8cd0097d85/PRIVACY.md); internal policy COM variants; source, icons, and translations. Per-app routing needs the same undocumented policy family, so it is not a supported-only feature. |
| [Volume² official site](https://irzyxa.blogspot.com/) and [26.2 release](https://irzyxa.blogspot.com/2026/11/volume2-26-2-release.html) / [26.3 release](https://irzyxa.blogspot.com/2026/12/volume2-26-3-release.html) | Favourite devices that remain configured while unplugged; next/previous filtering to active favourites; per-app volume/output concepts; confirmation before a default switch; explicit schedules/presets; full keyboard operation. | Proprietary application code and all assets; remote web control/QR pairing; routine data collection in [Privacy.md](https://github.com/irzyxa/Volume2/blob/a787a6580b83228d229ca67fe777b0a89cdea23e/Privacy.md); global mouse hooks, OSD/brightness work, enhancements, elevation, and automatic schedule execution in the core. |
| [SoundSwitch README at `559c0549`](https://github.com/Belphemur/SoundSwitch/blob/559c0549497d2a8216e3b085cfbb123b3cb7c173/README.md) and [profile documentation](https://github.com/Belphemur/SoundSwitch/blob/559c0549497d2a8216e3b085cfbb123b3cb7c173/website/src/usage/profiles.md) | Ordered device cycling; explicit profiles/presets; device-availability validation and fallback; saving/restoring prior state; distinguishing global defaults from per-app rules; confirmation and clear notifications in a future UI. | GPL source and separately licensed icons; global keyboard hooks; process/window/foreground monitoring that would overlap Argus; forced profiles that fight Windows' default heuristics; auto-updater and telemetry; recording/microphone scope for this output-focused crate. |
| [Microsoft Volume mixer guidance](https://support.microsoft.com/en-us/windows/hardware/audio/fix-app-audio-not-working-while-system-sounds-work-in-windows) and [Settings URI reference](https://github.com/MicrosoftDocs/windows-dev-docs/blob/b71781ecae073a85f8ed9bc032f6f23e9433e5c6/hub/apps/develop/launch/launch-settings.md) | Show active audio sessions rather than every installed app; distinguish app output from system default; provide a manual Settings handoff; record and restore original values. | Reset-all-apps actions, driver/enhancement/exclusive-mode changes, hidden UI automation, and any claim that opening Settings changes a device automatically. URI availability varies by Windows version and SKU. |

### Presets and hotkeys: boundary

SoundSwitch's [profile volume design](https://github.com/Belphemur/SoundSwitch/blob/559c0549497d2a8216e3b085cfbb123b3cb7c173/docs/design/profile/2026-11-21-profile-volume-settings.md) usefully distinguishes an explicit preferred value from Windows' last-remembered value and discusses restoring the previous state. Volume² similarly offers scheduled configuration and per-app targets. The safe core feature is therefore **capture and apply only when the caller explicitly requests it**, with previous-state capture available to the caller. Automatic re-application on every focus/device event would overwrite manual adjustments and is rejected for this prototype.

SoundSwitch's [hotkey fallback design](https://github.com/Belphemur/SoundSwitch/blob/559c0549497d2a8216e3b085cfbb123b3cb7c173/docs/hotkey-hybrid-hook-fallback.md) documents sleep/resume, registration conflicts, UI-thread deadlocks, UIPI, bitness, and hook-timeout problems. Those are reasons to keep global hooks out of this core, not to reproduce its fallback hook. A future UI must own hotkey registration, conflict handling, accessibility, and sleep/resume testing.

## Licence and redistribution review

| Project | Evidence at the reviewed revision | Decision |
|---|---|---|
| EarTrumpet | [LICENSE at `3e76d912`](https://github.com/File-New-Project/EarTrumpet/blob/3e76d9128c4d6279edcbcc421396dd8cd0097d85/LICENSE) contains the MIT text **plus express reproduction/distribution/derivative-work exclusions for Yellow Elephant Productions, Tidal Media Inc., and Articent Group LLC**. GitHub reports `NOASSERTION`, so calling it plain SPDX MIT would be incomplete. | Do not copy code, documentation, icons, or translations. Independent feature concepts only. Preserve this notice in any future reuse review; the named exclusions need owner legal review. |
| Volume² | [License.txt at `a787a658`](https://github.com/irzyxa/Volume2/blob/a787a6580b83228d229ca67fe777b0a89cdea23e/License.txt) grants use/distribution but prohibits modification and derivative works; ownership remains with Alexandr Irza. The [README](https://github.com/irzyxa/Volume2/blob/a787a6580b83228d229ca67fe777b0a89cdea23e/README.md) says the repository contains only languages and OSD/tray/meter skins, not the application core. | Treat as proprietary/all-rights-reserved for our purposes, not as an open-source core. No code or asset reuse. High-level workflow ideas only. Feature sources: tag `26.2.0.476` at `5f894d52480e6e52f03777f6ed484f69583b5180` and tag `26.3.0.480` at `8e52fe7ed55fc6b22eba06d0cbdbf865875b9a61`. |
| SoundSwitch | [LICENSE.txt at `559c0549`](https://github.com/Belphemur/SoundSwitch/blob/559c0549497d2a8216e3b085cfbb123b3cb7c173/LICENSE.txt) is GPL version 3; the [README grant](https://github.com/Belphemur/SoundSwitch/blob/559c0549497d2a8216e3b085cfbb123b3cb7c173/README.md) says version 3 **or later**. The README also lists separate icon/asset licences, including CC BY-NC-SA 4.0, CC BY 4.0, and ISC. | No source or asset reuse in this PR. Copyleft, notice, source-offer, and asset obligations require separate review before any future adoption. Independent behaviour concepts only. |
| Microsoft documentation | Microsoft Learn/Support pages and the [MicrosoftDocs settings source at `b71781ec`](https://github.com/MicrosoftDocs/windows-dev-docs/blob/b71781ecae073a85f8ed9bc032f6f23e9433e5c6/hub/apps/develop/launch/launch-settings.md) are references for API behavior and URIs. | Link to documentation; do not copy sample code, icons, or prose into the implementation. No Microsoft code is imported. |

## Is the undocumented default-device interface avoidable?

### Settled answer

**For enumeration, reading the default, per-session volume/mute, and routing this process's own streams: yes. For silently setting the system-wide default or another application's persisted output: no supported equivalent was found in the reviewed Microsoft API documentation.**

- The documented [`IMMDeviceEnumerator` method list](https://learn.microsoft.com/en-us/windows/win32/api/mmdeviceapi/nn-mmdeviceapi-immdeviceenumerator) contains `EnumAudioEndpoints`, `GetDefaultAudioEndpoint`, `GetDevice`, and notification registration/unregistration. It has no `SetDefaultAudioEndpoint` method. [`GetDefaultAudioEndpoint`](https://learn.microsoft.com/en-us/windows/win32/api/mmdeviceapi/nf-mmdeviceapi-immdeviceenumerator-getdefaultaudioendpoint) is a getter and distinguishes `ERole` values.
- [`ISimpleAudioVolume`](https://learn.microsoft.com/en-us/windows/win32/api/audioclient/nn-audioclient-isimpleaudiovolume) documents per-session master volume/mute. It does not set an endpoint or another process's route. Microsoft also notes that session volume changes can persist across restarts.
- [Microsoft's stream-routing guidance](https://learn.microsoft.com/en-us/windows/win32/coreaudio/getting-the-default-device-endpoint-for-stream-routing) allows a WASAPI client to open an explicit endpoint with `GetDevice` and handle notifications for **its own streams**. That is a valid own-process design, but it does not change Windows' default or route other processes.
- EarTrumpet's reviewed [`AudioPolicyConfigService`](https://github.com/File-New-Project/EarTrumpet/blob/3e76d9128c4d6279edcbcc421396dd8cd0097d85/EarTrumpet/DataModel/WindowsAudio/Internal/AudioPolicyConfigService.cs) calls `SetPersistedDefaultAudioEndpoint` for per-app routing. Its [21H2 variant](https://github.com/File-New-Project/EarTrumpet/blob/3e76d9128c4d6279edcbcc421396dd8cd0097d85/EarTrumpet/Interop/MMDeviceAPI/IAudioPolicyConfigFactoryVariantFor21H2.cs) and [downlevel variant](https://github.com/File-New-Project/EarTrumpet/blob/3e76d9128c4d6279edcbcc421396dd8cd0097d85/EarTrumpet/Interop/MMDeviceAPI/IAudioPolicyConfigFactoryVariantForDownlevel.cs) use different IIDs. This is direct evidence of version-specific internal interfaces, not a supported stable contract.
- `IPolicyConfig`, `IAudioPolicyConfigFactory`, and `SetPersistedDefaultAudioEndpoint` must therefore remain isolated legacy opt-in code. Compile success does not validate their runtime layout or behavior.

### Supported-only fallback

1. Expose capabilities honestly. A supported-only backend reports that it cannot set the default output; `set_default_output` and quick cycling return `AudioError::Unsupported` **before any mutation**.
2. On an explicit foreground user action, offer Microsoft's documented Settings links: `ms-settings:sound` for output selection and `ms-settings:apps-volume` for Volume mixer/per-app routing. The [URI reference](https://github.com/MicrosoftDocs/windows-dev-docs/blob/b71781ecae073a85f8ed9bc032f6f23e9433e5c6/hub/apps/develop/launch/launch-settings.md) lists both and warns that availability varies. Never launch these from a background event or hotkey handler; [Microsoft's URI-launch guidance](https://learn.microsoft.com/en-us/windows/apps/develop/launch/launch-default-app) requires user initiation and foreground control.
3. Keep presets to documented per-session volume/mute. Do not insert a default-device or per-app route into a “supported” preset and silently ignore it. A future preset schema can mark those entries **manual** and show the Settings handoff.
4. If own-process routing is needed later, implement explicit-endpoint WASAPI stream routing and label it as such. Never present it as global default switching or routing another app.
5. Keep the existing policy path only behind a clearly named undocumented opt-in constructor for owner evaluation. The default constructor is supported-only.

## Bluetooth and hotplug edge cases to design for

| Case | Evidence and implementation response |
|---|---|
| Reconnect creates a new endpoint or loses prior preferences | [Microsoft's default-selection documentation](https://learn.microsoft.com/en-us/windows-hardware/drivers/audio/default-audio-endpoint-selection) says driver/reference/pin/sink changes can make an endpoint appear new and trigger a default change. Treat endpoint IDs as opaque and potentially stale; never assume a friendly name or old ID survives reconnect. Requery before every switch/preset application. |
| A2DP versus hands-free profile | [Microsoft Bluetooth Classic Audio](https://learn.microsoft.com/en-us/windows-hardware/drivers/bluetooth/bluetooth-classic-audio) documents up to three Windows 10 endpoints and stereo audio being discarded when HFP starts. Windows 11 unifies A2DP/HFP endpoints but selects HFP when a microphone or communications stream opens. Do not promise codec/quality control or change drivers/profiles; report endpoint state and let the OS own profile selection. |
| Windows automatically chooses a new default | The same default-selection documentation says only `ACTIVE` endpoints are considered and state changes rerun heuristics; newly appearing endpoints can receive weight. Events are refresh hints, not proof of the current default. Do not force a profile to fight Windows on every callback. |
| Paired but not available for audio | Pairing is not an active WASAPI render endpoint. Quick cycling considers only active endpoints from a fresh snapshot and returns a clear no-active-output error when none exists. |
| Device disappears during a switch | Revalidate in the backend, return typed not-found/unavailable errors, and read back the actual default after a requested switch. Never report success from a cached pointer or requested ID alone. |
| Session disappears during preset apply | Continue other independent entries and return a per-session failure report. Do not create a replacement session, roll back unrelated apps, or claim atomic application. |
| Duplicate or irrelevant notifications | Native callbacks can repeat and some do not identify flow. Coalesce in a future UI and filter through a fresh output snapshot; the core's cycle planner uses active render endpoints only. |
| Sleep/resume and hotkey loss | Keep hooks out of the core. A future UI must test re-registration, conflicts, foreground state, and accessibility after sleep/resume. |

## Top two implementation choices

### 1. Favourites-based quick output cycling with capability fallback

**Why first:** SoundSwitch's ordered cycling and Volume²'s favourites solve a frequent workflow, while Volume² explicitly retains favourites for unplugged devices. This can be implemented and tested on Linux without claiming Windows behavior.

- Store an ordered, deduplicated favourite ID list without deleting unavailable entries.
- On each explicit next/previous request, take a fresh snapshot and select the next active favourite, wrapping in either direction.
- Return `NoActiveOutput` when no favourite is active; do not substitute an unfavourited device silently.
- Check `can_set_default_output` before mutation. Supported-only mode returns `Unsupported`; the caller may explicitly open Sound Settings.
- After an allowed switch, requery and verify the actual default. No global hotkey is registered by the core.

### 2. Explicit per-app volume/mute presets with partial-failure reports

**Why second:** presets are useful across all four products, but automatic profile triggers and global default changes carry the largest API and safety risks. A small supported-only preset is independently useful and testable.

- Capture current session volume/mute for one selected output through `AudioBackend`.
- Apply only on explicit request, attempting volume and mute independently for every entry and continuing after stale sessions/devices.
- Return per-entry results and an aggregate success flag; never claim atomic application or readback that was not performed.
- Do not include global default/per-app routing in the supported preset and do not add automatic triggers. Callers can capture a new preset to verify or restore state.

## Implemented in this PR

- `OutputFavorites`, `SwitchDirection`, and `AudioBackend::cycle_default_output` implement ordered deduplication, active-only next/previous selection, wraparound, `NoActiveOutput`, capability checks, and default readback.
- `AudioCapabilities` and `SoundSettingsPage` expose conservative capabilities and explicit Settings handoff. `WindowsAudioBackend::new()` is supported-only; `new_with_undocumented_default_control()` is the separate legacy opt-in. The Windows handoff uses the documented Sound and Volume mixer URIs but has not been launched.
- `ApplicationPreset` and `PresetApplyReport` implement explicit capture/apply with independent per-session volume/mute results and continuation after errors. No default/routing field or automatic trigger was added.
- `MeetingModePreset` and `MeetingModeSession` add a supported-only follow-up: one explicit enter action captures every active output and mutes or caps every captured non-call session, retains their original preset, and reports independent enter/restore results. The call app, previously inactive outputs, and newly created sessions are not written; restoration can be retried and is not atomic.
- `audio-probe` exposes capability, preset, supported-only, Settings, meeting-mode, and separately named legacy commands. [OWNER_TEST_WINDOWS.md](OWNER_TEST_WINDOWS.md) now distinguishes the supported-only path from optional legacy evaluation.

## Verification boundary

Twenty-four fake-backend tests pass on Linux: 10 original tests, six research-feature tests, and eight meeting-mode tests. `cargo fmt --check`, Linux all-target Clippy with warnings denied, `cargo check --all-targets --target x86_64-pc-windows-msvc`, and Windows-target all-target Clippy with warnings denied also pass. No product was installed or run, no Bluetooth hardware was tested, no Settings URI or meeting-mode probe was launched, and no undocumented interface was executed. Physical Windows validation remains in [OWNER_TEST_WINDOWS.md](OWNER_TEST_WINDOWS.md) and must cover the supported-only meeting-mode workflow, supported-only handoff, and any explicitly enabled legacy-opt-in path.
