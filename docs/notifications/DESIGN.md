# Notifications: shared design

Status: core crate `apps/notifications` (`notifications-core`), compile-checked
for `x86_64-pc-windows-msvc`, tested on Linux with a fake backend. **Not run on
Windows yet.** Roadmap lists notifications in the later backlog; this crate
exists now because several vibe/main crates already need to tell the user
things.

## 1. What problem it solves

Automation alerts, Network ping state, Updater, Recovery, Resource Engine,
Sandbox and Audio each want to tell the user something. Without a shared core
each would call Windows toasts its own way, spam during games, and maybe put
"Approve" buttons in toasts. One small library fixes that:

```
app crate ──Notification──▶ Notifier ──▶ policy ──▶ DeliveryBackend ──▶ Windows toast
                              │            ▲                           (or FakeBackend)
                              │            ├─ settings (Settings schema)
                              │            ├─ ActivitySource  (Resource Engine PolicyState)
                              │            └─ SystemPresenceSource (SHQueryUserNotificationState)
                              └──▶ History (capped, JSONL)
```

It is a library, not a service: each app links it. A shared notification
broker process can come later if two apps need one history; the JSONL format
already allows that.

## 2. Windows research (supported APIs only)

| Topic | Finding | Source |
|---|---|---|
| Toasts from a desktop (Win32) app | `Windows.UI.Notifications.ToastNotificationManager.CreateToastNotifierWithId(aumid)` works from desktop apps. Desktop apps cannot schedule toasts and can only use local images. | [ToastNotificationManager](https://learn.microsoft.com/uwp/api/windows.ui.notifications.toastnotificationmanager), [desktop quickstart](https://learn.microsoft.com/previous-versions/windows/desktop/legacy/hh802768(v=vs.85)) |
| Identity for unpackaged apps | A toast needs an AppUserModelID (AUMID). For an unpackaged app it is either a Start menu shortcut carrying `System.AppUserModel.ID`, or per-user registry `HKCU\Software\Classes\AppUserModelId\<AUMID>` with `DisplayName` and `IconUri` (what the Windows App SDK does for unpackaged apps). Both are per user and removable. | Windows App SDK app notifications docs |
| Notification center | Toasts stay in the notification center until dismissed or expired. `ToastNotification.Tag` + `Group` identify one toast; `ToastNotificationManager.History.RemoveGroupedTagWithId` withdraws it. `ExpirationTime` removes it automatically. `SuppressPopup = true` puts it straight into the center with no banner or sound. | [ToastNotification](https://learn.microsoft.com/uwp/api/windows.ui.notifications.toastnotification) |
| Do Not Disturb / Focus (Windows 11; "Focus assist" on 10) | Windows applies it to our toasts by itself (they go to the center silently). **There is no documented API to read it.** Undocumented WNF/registry reads exist; we do not use them. | — |
| Busy / full screen / presentation / locked | `SHQueryUserNotificationState` returns `QUNS_BUSY`, `QUNS_RUNNING_D3D_FULL_SCREEN`, `QUNS_PRESENTATION_MODE`, `QUNS_NOT_PRESENT`, `QUNS_QUIET_TIME` (first hour after first sign-in or an OS upgrade, not DND), `QUNS_ACCEPTS_NOTIFICATIONS`. Documented since Vista/7. | [QUERY_USER_NOTIFICATION_STATE](https://learn.microsoft.com/windows/win32/api/shellapi/ne-shellapi-query_user_notification_state) |
| Urgent scenario | `scenario="urgent"` can break through DND if the user allows it per app. **We never set it**: the user's Windows DND stays in charge. | [App notification content schema](https://learn.microsoft.com/windows/apps/develop/notifications/app-notifications/app-notifications-schema) |
| Clicks | Unpackaged apps get clicks either through a COM activator (needs a registered CLSID) or protocol activation (`activationType="protocol"` + a registered URI scheme). We use protocol activation with `lyfeos-notify:`. | Same schema page |

## 3. Model

`Notification { source, severity, title, body, actions, expires_at, dedup_key }`

- **source**: settings-key-safe name (`automation`, `network`, `updater`,
  `recovery`, `resource_engine`, `sandbox`, `audio`, or any other app).
- **severity**: `info`, `warning`, `critical`.
- **title** ≤ 128 chars (required), **body** ≤ 1024 chars.
- **actions** (≤ 3): `Open { label, route }` or `Dismiss`. That is all.
- **expires_at**: Unix seconds; stale notifications are not shown and Windows
  removes shown ones at that time.
- **dedup_key**: defaults to the title.

## 4. Never approve from a notification

Approval always goes through the owning app's UI, where the user sees what
they approve. The crate enforces this:

1. There is no approve/allow action type.
2. Labels and routes containing approve, allow, accept, confirm, grant or
   authorize are rejected (`NotificationError::ApprovalAction`). Side effect:
   a label like "Show allow-list" is refused too; use "Show list".
3. A click produces only `Activation::Open { id, source, route }`.
   `parse_activation` refuses anything else (unknown verbs, extra parameters,
   `..`, query characters). Any program can launch a `lyfeos-notify:` URI, so
   the receiving app must treat it as "open this screen", nothing more.

## 5. Policy (in order)

1. Invalid → error to the caller, nothing logged.
2. Expired → dropped.
3. Notifications off → dropped. Source off → dropped. Below the source's
   minimum severity → dropped.
4. Same source + dedup key inside the window (10 min) → folded into the
   earlier history entry (`count` + 1), no new toast.
5. More than 5 per source per rolling minute → dropped (Critical is never
   rate limited).
6. Silent (no popup, still in the notification center):
   - Windows says locked/away, or Resource Engine says `Standby` → silent,
     even Critical.
   - Windows first-hour quiet time → silent, even Critical.
   - Full screen / presentation (`SHQueryUserNotificationState`) or Resource
     Engine `Gaming` → silent, unless Critical and "critical breaks through".
   - Quiet hours → silent, unless Critical and "critical breaks through".
7. Otherwise → popup.

Dropped notifications are still written to history with the reason, so
nothing an app said is lost.

## 6. Settings (shared Settings schema)

`NotificationSettingsProvider` registers these on `settings::Registry`;
`config_from_values` reads them back.

| Key | Default | Range |
|---|---|---|
| `notifications.enabled` | true | |
| `notifications.quiet_hours.enabled` | true | |
| `notifications.quiet_hours.start_minute` | 1380 (23:00) | 0–1439 |
| `notifications.quiet_hours.end_minute` | 420 (07:00) | 0–1439 |
| `notifications.gaming.silence` | true | |
| `notifications.critical_breaks_through` | true | |
| `notifications.rate_limit_per_minute` | 5 | 1–60 |
| `notifications.dedup_window_seconds` | 600 | 0–86400 |
| `notifications.history.max_entries` | 500 | 10–10000 |
| `notifications.history.max_age_days` | 7 | 1–365 |
| `notifications.source.<src>.enabled` | true | per known source |
| `notifications.source.<src>.min_severity` | `warning` for network and resource_engine, else `info` | info/warning/critical |

Unknown sources use enabled + info.

## 7. History

In-memory ring capped by count and age (whichever bites first). Saved as
JSONL (one entry per line, oldest first); a corrupt line is skipped and
counted, never fatal. Suggested location:
`%LOCALAPPDATA%\LyfeOS\notifications\history.jsonl` (per user, not roaming).
History holds titles and bodies, so apps must never put secrets, tokens or
full file contents in a notification.

## 8. How an app uses it

```rust
use notifications_core::*;
let mut notifier = Notifier::new(
    settings::config_from_values(&values)?,
    windows::ToastBackend::new(windows::DEFAULT_AUMID)?,
    Box::new(my_resource_engine_reader),          // impl ActivitySource
    Box::new(windows::WindowsPresence),
);
let n = Notification::new(Source::new(Source::SANDBOX)?, Severity::Critical, "Session stopped")
    .body("Emergency stop hotkey pressed.")
    .action(Action::Open { label: "Show log".into(), route: "audit".into() });
notifier.notify(n, now)?;
```

Suggested mapping for existing crates (not wired yet, each is a small
follow-up in that crate):

| Crate | Example | Severity |
|---|---|---|
| Automation | run failed / needs review (Open → run page) | warning |
| Network | ping state Bad for > 1 min; back to Good | warning / info |
| Updater | update ready; update failed and rolled back | info / warning |
| Recovery | repair finished; repair failed | info / critical |
| Resource Engine | memory pressure forced a model unload | warning |
| Sandbox | emergency stop; policy violation blocked | critical / warning |
| Audio | default device lost | warning |

## 9. Defaults chosen (owner can change)

- Library, not a service (no new persistent process).
- Quiet hours on, 23:00–07:00; critical breaks through quiet hours and games.
- Gaming = Resource Engine `Gaming` **or** Windows full screen/presentation.
- Rate limit 5/min/source; de-dup 10 min; history 500 entries / 7 days.
- AUMID `LyfeOS.Notifications`; click scheme `lyfeos-notify:`. Registering
  both is Setup's job (P5), per user under HKCU, removable. This crate writes
  nothing to the registry.
- No `scenario="urgent"` and no sounds beyond Windows defaults. `NotifyOptions`
  can mute sound without suppressing the popup and can attach one validated
  local thumbnail. Thumbnail paths must be absolute local files without `..`,
  UNC/device paths, or Windows alternate data streams; callers retain the file
  while Windows renders the toast. Remote images are not supported.

## 10. Not done / limits

- Not run on Windows. Toast display, `SuppressPopup`, expiry, local thumbnail
  rendering, and withdraw are compile-checked only.
- AUMID and URI scheme registration are not implemented (Setup).
- The click handler (an app receiving `lyfeos-notify:` and calling
  `parse_activation`) is not built.
- Windows DND state cannot be read (no supported API); we rely on Windows.
- No in-app notification center UI yet; `History` is its data source.
- Each app has its own history until a shared broker exists.

## 11. Owner tests (when back at the PC, all read-only, no admin)

1. Register the AUMID per user (Setup step, or a one-off `.reg` we provide).
2. Run a tiny example that sends Info, Warning, Critical: banners appear.
3. Turn on Windows Do Not Disturb, send again: no banners, all in the center.
4. Start a full-screen game, send Info: no banner; Critical: banner.
5. Send with `expires_at` 1 min ahead: gone from the center after a minute.
6. Withdraw by id: removed from the center.
