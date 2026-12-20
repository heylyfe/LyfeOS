# Windows owner test checklist

Status: **not run by the agent**. The library and `audio-probe` example are compile-checked for `x86_64-pc-windows-msvc`; physical Windows behavior is unverified. Record actual output rather than treating a successful build, API call, or Settings launch as a pass.

## Safety and stop conditions

- Use a standard, non-elevated terminal. Do not install drivers, change endpoint visibility, disable devices in Settings, or alter enhancements.
- These steps require two output devices, including one owner-approved USB audio device that can be disconnected without interrupting essential work. Keep the other output connected.
- Use desktop apps playing through shared-mode WASAPI sessions. Basic mixer steps need one app; meeting-mode steps need one chosen call app and at least two other apps across the active outputs; the positive cross-output test places one other app on each of two outputs. Stop if an app uses exclusive mode, a required session is missing, Windows requests elevation, or any device/app is required for an active meeting.
- `devices`, `apps`, `capabilities`, `capabilities-undocumented`, and `watch` are read-only. `open-settings` and `open-volume-mixer` only request explicit Settings navigation; they do not select a device.
- `set-volume`, `set-mute`, `preset-apply`, `meeting-mute`, and `meeting-lower` invoke supported per-session volume/mute setters. `preset-apply` is intended to be idempotent but is still a mutation command. Meeting commands mute or lower every captured non-call app, hold for the requested duration, and then attempt restoration; they never mutate the call app or change the default device. Interrupting, killing, or losing power during the hold can prevent automatic restoration, so keep the recorded baseline available for manual restoration. `set-default` and `cycle` are supported-only calls and should reject before mutation. `set-default-undocumented` and `cycle-undocumented` can change Windows state and require separate explicit owner approval in step 4B; meeting-mode steps never use them.
- `WindowsAudioBackend::new()` is supported-only. The legacy path targets only `eConsole`, uses a version-dependent undocumented interface, and may persist changes. Multimedia/communications roles may remain unchanged. Restoration in the final section is mandatory.

## 1. Check out and build

Open a standard PowerShell terminal in the repository root. These commands detach at the fetched PR head and do not modify `main`:

```powershell
git fetch origin vibe/audio-core-a34902
git switch --detach FETCH_HEAD
cd apps/audio
rustup target list --installed
cargo build --locked --target x86_64-pc-windows-msvc --example audio-probe
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- help
winver
rustc -vV
git rev-parse HEAD
```

Expected:

- `x86_64-pc-windows-msvc` is listed and the build exits `0`. If the target or MSVC linker is missing, stop and record the exact error; do not install anything during this test.
- Help exits `0` and lists the device, capability, preset, meeting-mode, default/cycle, Settings, and watch commands, including `meeting-mute`, `meeting-lower`, and the separately named `*-undocumented` commands.
- Record the `winver`, `rustc -vV`, and `git rev-parse HEAD` outputs.

Run every remaining command from `apps/audio`. Replace quoted placeholders such as `"<device-id>"` with the actual value, retaining quotes. Process IDs and volumes are not quoted.

## 2. Record the read-only baseline

```powershell
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- devices
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- apps "<device-id>"
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- capabilities
```

Expected:

- All commands exit `0` without changing Windows settings.
- `default\t<device-id>` matches the current console output shown in Windows Settings. `<none>` is valid only when Windows has no default output.
- Each `device` line shows an endpoint ID, current state, and name consistent with Settings.
- Each `app` line has this field order: `app`, device ID, session instance ID, process ID, volume, muted, display name.
- Capabilities report `can_set_default_output\tfalse` and `can_open_sound_settings\ttrue` for the default constructor. A different result is a failure to record.
- Record the original default ID, a second active output ID, the USB output ID, and every app's original session ID, process ID, volume, and mute value. Sessions without `ISimpleAudioVolume` can be omitted; if the selected app is absent, stop and record that limitation.

## 3. Verify per-application volume, mute, and preset application

Start audio in the selected app, then run:

```powershell
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- set-volume "<device-id>" "<session-instance-id>" <process-id> 0.35
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- set-mute "<device-id>" "<session-instance-id>" <process-id> on
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- set-mute "<device-id>" "<session-instance-id>" <process-id> off
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- preset-apply "<device-id>"
```

Expected after each command:

- Exit code is `0`; printed `app` lines are fresh readbacks, not cached values.
- Volume readback is within `0.01` of `0.35`, and Windows Settings > System > Sound > Volume mixer shows approximately 35% for that app.
- Mute readback is `true` then `false`, matching the app's mixer mute control. Other apps' volume/mute values do not change.
- `preset-apply` prints one `preset` result per current session with `Ok(())` for volume and mute, then `preset\tverified\t<count>`. A second capture matches the first within `0.01` for volume and exactly for mute; the command should not intentionally change values even though it invokes setters.
- Any setter/readback mismatch exits `1` and must be recorded as a failure. The library's preset report contains setter results, not proof of readback; the probe performs the separate readback.

## 3B. Verify supported-only meeting mode, restoration, and failures

Use three active shared-mode sessions on two outputs: a chosen call app and other app A on the primary output, and other app B on the second output. Record every original volume/mute value with `apps` on **each** output. For the positive tests, use Windows Settings > System > Sound > Volume mixer to set the call app to 70% and unmuted, app A to 80% and unmuted, and app B to 10% and unmuted. Confirm the values with fresh `apps` readbacks. Do not use an actual essential meeting for these mutation tests.

The meeting commands use `WindowsAudioBackend::new()` and only per-session volume/mute APIs. They do not use either undocumented command. The command's `<device-id>` identifies the call app's output; capture and readback cover every active output, not just that device. Before starting, run `capabilities` and `devices`; expected capability is `can_set_default_output\tfalse`. Record both output IDs and the default ID for comparison after the positive tests.

### Mute every non-call app and restore

In terminal A, replace the call placeholders with its current identity from `apps`:

```powershell
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- meeting-mute "<call-device-id>" "<call-session-instance-id>" <call-process-id> 30
```

When `meeting\thold\t30` appears, run these in terminal B and observe Volume mixer without changing any control:

```powershell
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- apps "<call-device-id>"
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- apps "<other-device-id>"
```

Expected:

- Terminal A prints one `meeting-enter` line per captured non-call session and no enter line for the call app. Successful setter results are `Ok(())` for both volume and mute.
- During the hold, the call app remains at its original volume/mute (70% and unmuted in this setup). Other apps A and B are muted while their volumes remain 80% and 10%. Terminal B and Volume mixer agree with terminal A's fresh `app` lines within `0.01` volume tolerance.
- After 30 seconds, terminal A prints one `meeting-restore` line per captured non-call session, again with no call-app line. Other apps return to 80%/unmuted and 10%/unmuted; the call app remains unchanged.
- Final readback matches the recorded baseline, `meeting\tverified\t<non-call-count>` appears (`2` when A and B are the only non-call sessions), and the command exits `0`. `meeting\thold\tskipped` or any setter/readback error is a failure to record; after a captured enter reports a setter/readback failure, the probe skips the hold and attempts immediate restoration; capture/validation errors return before any mutation.

### Lower without raising quieter apps, then restore

Reconfirm the 70%/80%/10% baseline, then mute app B in Volume mixer and confirm with `apps` that it remains at 10%. Record this lower-test baseline, then run in terminal A:

```powershell
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- meeting-lower "<call-device-id>" "<call-session-instance-id>" <call-process-id> 0.30 30
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- devices
```

During the hold, run both terminal B `apps` commands. Expected: the call app remains 70%/unmuted; app A is capped at 30%/unmuted; app B remains 10%/muted rather than being raised to 30% or unmuted. After the hold, A returns to 80%/unmuted and B to 10%/muted, final readback matches the lower-test baseline, `meeting\tverified\t<non-call-count>` appears, and the meeting command exits `0`. The following `devices` command shows the same default ID as the baseline; meeting mode must not change it.

### Partial restore failure with a stale session

Keep the call app and both other apps running. Start `meeting-mute` with a 30-second hold as above. After `meeting\thold\t30` appears, close other app B only; leave the call app and app A running.

Expected: enter initially reports both non-call sessions. Restore reports a session-not-found/backend-disappearance error for B and independent results for A; A and the call app remain running, A is restored to its original values, and the call app is not changed. The command exits `1` with the collected failures rather than panicking or claiming full success. This is the expected negative-test result. Restart B afterward, obtain its new session identity with `apps`, and restore its recorded baseline manually; a new session is not automatically added to the old preset. Independent enter-setter fault injection is covered by Linux fakes, not claimed as a Windows-tested case.

### Unavailable output during meeting mode

Keep the call app and app A on the primary output and app B on the owner-approved USB output, using simulated apps only. Start `meeting-mute` with the call app's identity and a 30-second hold. After `meeting\thold\t30` appears, disconnect only the USB device hosting app B. Do not use any device or app for an essential call.

Expected: enter initially reports both non-call sessions. Restore reports independent `Ok(())` results for app A on the still-active primary output and device-unavailable/device-not-found/backend-disconnection errors for app B, plus any related readback errors. App A returns to its original values and the call app remains unchanged. The command exits `1` and does not panic or claim full restoration success. Windows may automatically select another default during hotplug; record that OS behavior separately rather than treating it as a meeting-mode default switch. Reconnect the USB device, restart app B, obtain its current identity, and manually restore every recorded value. Automatic restoration retry after the device becomes active again is covered by Linux fakes; the timed Windows probe does not claim a reconnect retry. If `meeting\thold\t30` never appears, record the enter error and mark the during-hold case blocked.

## 4. Verify supported-only rejection and manual Settings handoff

Use the original default and second active device IDs from step 2:

```powershell
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- set-default "<other-active-device-id>"
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- cycle next "<current-default-id>" "<other-active-device-id>"
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- devices
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- open-settings
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- open-volume-mixer
```

Expected:

- `set-default` and `cycle` exit `1` with `Unsupported` before changing the default. The following `devices` readback still shows the original default. Supported-only mode stops before favourite selection, so active-favourite skipping is covered by Linux fake tests unless step 4B is approved.
- `open-settings` exits `0` only if Windows accepts the URI and opens Settings > System > Sound. It does not select an output. `open-volume-mixer` similarly opens Volume mixer. URI availability varies by Windows version/SKU; record any error instead of claiming the handoff works.
- As a separate manual action, select the second output in Settings and, if desired, choose an app's output in Volume mixer. Re-run `devices` and `apps`. Expected: the fresh readback matches the manual choices. This validates the fallback workflow, not automatic switching.

## 4B. Optional undocumented evaluation — only with explicit owner approval

Skip this section unless the owner accepts the version-dependent interface, possible persisted changes, and restoration risk. It is not evidence for a supported-only implementation.

```powershell
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- capabilities-undocumented
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- set-default-undocumented "<other-active-device-id>"
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- cycle-undocumented next "<current-default-id>" "<other-active-device-id>" "<usb-device-id>"
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- cycle-undocumented previous "<current-default-id>" "<other-active-device-id>" "<usb-device-id>"
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- devices
```

Expected:

- Capabilities report `can_set_default_output\ttrue` and `can_open_sound_settings\ttrue` for this explicitly selected constructor.
- `set-default-undocumented` exits `0` only when fresh readback reports the requested ID; otherwise it exits `1` and prints the actual default.
- Next/previous cycling exits `0` only after readback confirms the selected favourite, wraps at the ends, and leaves the actual default matching the printed ID.
- Disconnect the USB device, then run `cycle-undocumented next "<current-default-id>" "<usb-device-id>" "<other-active-device-id>"`. Expected: the unavailable USB favourite is skipped and the other active favourite is selected after readback. If no favourite is active, the expected error is `NoActiveOutput`. Reconnect the USB device afterward.
- Only `eConsole` is targeted. Record actual routing for multimedia/communications separately. Stop on a crash, wrong vtable behavior, or readback mismatch and proceed to restoration.

## 5. Verify hotplug and default-change notifications

In terminal A:

```powershell
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- watch 180
```

Expected initially: `watching\t180` and no exit while listening.

In terminal B, perform these actions one at a time, waiting a few seconds between them:

1. Connect the owner-approved USB output, then run the `devices` command from step 2.
2. Change the default output in Windows Settings, then run `devices` again.
3. Disconnect that USB output, then run `devices` again.
4. Reconnect it, then run `devices` once more.

Expected:

- Terminal A prints relevant `DeviceConnected`, `DefaultOutputChanged`, and `DeviceDisconnected` events with endpoint IDs.
- Fresh `devices` output agrees with each physical/state change: connected/active, changed default, disconnected/unplugged/not-present or absent, then connected/active again.
- Duplicate events and events for non-render endpoints are possible hints; filter them using fresh `devices` output rather than treating every event as authoritative.
- After 180 seconds, terminal A prints `subscription-dropped` and exits `0` without a crash. No events, a crash, or disagreement with fresh state is a failure to record.

For Bluetooth specifically, record whether Windows 11 presents one unified endpoint or separate/profile-changing endpoints, and whether opening a microphone changes the output. Do not change drivers or profiles and do not claim codec/quality behavior from this checklist.

## 6. Verify stale and unavailable IDs fail safely

Close the selected app so its session disappears, then reuse its old identity:

```powershell
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- set-volume "<device-id>" "<old-session-instance-id>" <old-process-id> 0.35
```

Expected: exit `1` with a session-not-found/readback error, no panic or process crash, and no change to other apps. If the session still exists, stop and record that the stale-session case was not exercised.

Disconnect the USB output again and confirm with `devices` that it is absent or unavailable, then run:

```powershell
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- apps "<disconnected-device-id>"
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- set-default-undocumented "<disconnected-device-id>"
```

Expected: `apps` exits `1` with device-not-found/unavailable or backend-disconnection errors. The second command is only for owners who approved step 4B; it should likewise exit `1` without a panic or settings change. Without that approval, mark the legacy unavailable-device case blocked rather than running it. Reconnect the USB device afterward.

## 7. Restore and compare

Restart every changed app and start audio again. Run `apps "<device-id>"` to obtain its **current** session instance ID and process ID; these can differ from the closed session. Use that current identity with the recorded original volume/mute values:

```powershell
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- apps "<device-id>"
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- set-volume "<device-id>" "<current-session-instance-id>" <current-process-id> <original-volume>
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- set-mute "<device-id>" "<current-session-instance-id>" <current-process-id> <original-muted-on-or-off>
```

Then:

1. In Windows Settings, restore the original default output for **all** roles, since any legacy probe path restores only `eConsole` if used.
2. Reconnect all originally connected devices and close any remaining `watch` command.
3. Re-run `devices` and `apps` for each changed endpoint. Expected: exit `0`, original default/volume/mute values restored, and device states matching the baseline.
4. Record any value Windows persisted or failed to restore. Do not delete the crate or logs as a substitute for restoring settings.

## Owner result record

| Case | Pass/Fail/Blocked | Actual output and notes |
|---|---|---|
| MSVC build and help | | |
| Read-only device/default/capability baseline | | |
| Per-app volume/mute readback and Windows mixer | | |
| Idempotent preset apply and independent readback | | |
| Meeting mute, call-app exclusion, and restoration | | |
| Meeting lower cap, no raising/unmuting, and restoration | | |
| Meeting partial restore failure with stale session | | |
| Meeting unavailable-output handling and manual recovery | | |
| Supported-only default/cycle rejection | | |
| Settings and Volume mixer manual handoff | | |
| Optional legacy default/cycle and favourite fallback | | |
| Connect/disconnect/reconnect events | | |
| Bluetooth endpoint/profile observation | | |
| External default-change event | | |
| Subscription drop and clean exit | | |
| Stale session rejection | | |
| Unavailable device rejection | | |
| Restoration and baseline comparison | | |

Report the commit, Windows version, commands, exit codes, relevant output, and every mismatch. A compile-only result, a Settings page opening, or a setter returning success is not a runtime pass.
