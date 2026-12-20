# Windows owner test checklist

Status: **not run by the agent**. The library and `audio-probe` example are compile-checked for `x86_64-pc-windows-msvc`; physical Windows behavior is unverified. Record actual output rather than treating a successful build or API call as a pass.

## Safety and stop conditions

- Use a standard, non-elevated terminal. Do not install drivers, change endpoint visibility, disable devices in Settings, or alter enhancements.
- These steps require two output devices, including one owner-approved USB audio device that can be disconnected without interrupting essential work. Keep the other output connected.
- Use one desktop app playing through a shared-mode WASAPI session. Stop if the app uses exclusive mode, the session is missing, Windows requests elevation, or the device is required for an active meeting.
- `devices`, `apps`, and `watch` are read-only. Only `set-volume`, `set-mute`, and `set-default` request changes. Windows may persist volume/default changes; restoration in the final section is mandatory.
- Default switching in this prototype targets only the `eConsole` role. Multimedia and communications roles may remain unchanged; record that limitation instead of assuming all playback moved.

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
- Help exits `0` and lists `devices`, `apps`, `set-volume`, `set-mute`, `set-default`, and `watch`.
- Record `winver`, `rustc -vV`, and the fetched commit with `git rev-parse HEAD`.

Run every remaining command from `apps/audio`. Replace quoted placeholders such as `"<device-id>"` with the actual value, retaining quotes. Process IDs and volumes are not quoted.

## 2. Record the read-only baseline

```powershell
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- devices
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- apps "<device-id>"
```

Expected:

- Both commands exit `0` without changing Windows settings.
- `default\t<device-id>` matches the current console output shown in Windows Settings. `<none>` is valid only when Windows has no default output.
- Each `device` line shows an endpoint ID, current state, and name consistent with Settings.
- Each `app` line has this field order: `app`, device ID, session instance ID, process ID, volume, muted, display name.
- Record the original default ID and, for every app to be changed, its original session ID, process ID, volume, and mute value. Sessions without `ISimpleAudioVolume` can be omitted; if the selected app is absent, stop and record that limitation.

## 3. Verify per-application volume and mute

Start audio in the selected app, then run:

```powershell
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- set-volume "<device-id>" "<session-instance-id>" <process-id> 0.35
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- set-mute "<device-id>" "<session-instance-id>" <process-id> on
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- set-mute "<device-id>" "<session-instance-id>" <process-id> off
```

Expected after each command:

- Exit code is `0`; the printed `app` line is a fresh readback, not a cached value.
- Volume readback is within `0.01` of `0.35`, and Windows Settings > System > Sound > Volume mixer shows approximately 35% for that app.
- Mute readback is `true` then `false`, matching the app's mixer mute control. Other apps' volume/mute values do not change.
- A readback mismatch exits `1` and must be recorded as a failure, even if the setter itself returned success.

## 4. Verify default output switching

Choose a different **Active** device ID from step 2:

```powershell
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- set-default "<other-active-device-id>"
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- devices
```

Expected:

- `set-default` exits `0` only when a fresh readback reports the requested default ID; otherwise it exits `1` and prints the actual default.
- Windows Settings reflects the console default change. Observe which app sounds move and record the result.
- Multimedia/communications roles can remain on the original device because they are outside this prototype's scope. Do not claim those roles were tested or changed.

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

## 6. Verify stale and unavailable IDs fail safely

Close the selected app so its session disappears, then reuse its old identity:

```powershell
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- set-volume "<device-id>" "<old-session-instance-id>" <old-process-id> 0.35
```

Expected: exit `1` with a session-not-found/readback error, no panic or process crash, and no change to other apps. If the session still exists, stop and record that the stale-session case was not exercised.

Disconnect the USB output again and confirm with `devices` that it is absent or unavailable, then run:

```powershell
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- apps "<disconnected-device-id>"
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- set-default "<disconnected-device-id>"
```

Expected: both exit `1` with device-not-found/unavailable or backend-disconnection errors, without a panic or settings change. Reconnect the USB device afterward.

## 7. Restore and compare

Restart every changed app and start audio again. Run `apps "<device-id>"` to obtain its **current** session instance ID and process ID; these can differ from the closed session. Use that current identity with the recorded original volume/mute values:

```powershell
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- apps "<device-id>"
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- set-volume "<device-id>" "<current-session-instance-id>" <current-process-id> <original-volume>
cargo run --locked --target x86_64-pc-windows-msvc --example audio-probe -- set-mute "<device-id>" "<current-session-instance-id>" <current-process-id> <original-muted-on-or-off>
```

Then:

1. In Windows Settings, restore the original default output for **all** roles, since the probe restores only `eConsole` if used.
2. Reconnect all originally connected devices and close any remaining `watch` command.
3. Re-run `devices` and `apps` for each changed endpoint. Expected: exit `0`, original default/volume/mute values restored, and device states matching the baseline.
4. Record any value Windows persisted or failed to restore. Do not delete the crate or logs as a substitute for restoring settings.

## Owner result record

| Case | Pass/Fail/Blocked | Actual output and notes |
|---|---|---|
| MSVC build and help | | |
| Read-only device/default baseline | | |
| Per-app volume readback and Windows mixer | | |
| Per-app mute readback and Windows mixer | | |
| Default `eConsole` switch and actual routing | | |
| Connect/disconnect/reconnect events | | |
| External default-change event | | |
| Subscription drop and clean exit | | |
| Stale session rejection | | |
| Unavailable device rejection | | |
| Restoration and baseline comparison | | |

Report the commit, Windows version, commands, exit codes, relevant output, and every mismatch. A compile-only result is not a runtime pass.
