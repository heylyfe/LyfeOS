# Browser setup

A small window that makes [Brave](https://brave.com) fit LyfeOS, without a fork and without touching Brave's own files. It does three things:

1. **Install Brave** runs `winget install --id Brave.Brave --exact --source winget` in WinGet's own window. Without WinGet it opens Brave's download page. Brave updates itself afterwards.
2. **Clean up Brave** switches off Rewards, the crypto wallet, the VPN, Leo, News, Talk and usage reports. It also switches Memory Saver on, and keeps Brave from running after its last window closes. Each has its own switch: flip as many as you like, then **Save changes**. **Put all back** undoes everything. The small Brave in the window shows what is left.
3. **Finish in Brave** opens Brave and shows the steps that have to be done there: strict blocking, a new tab page without ads, bookmarks and passwords. The window never reads another browser's data or passwords itself.

It never changes the default browser. Nothing runs in the background.

## How it changes Brave

With [official policies](https://support.brave.app/hc/en-us/articles/360039248271), as values under `HKEY_LOCAL_MACHINE\SOFTWARE\Policies\BraveSoftware\Brave`. The list is `EXTRAS` in `src/lib.rs`.

- Writing there needs an administrator, so Windows asks once per save. The window itself runs as a normal user and starts its own program again for that one save. That copy accepts only the names in `EXTRAS`.
- Putting back deletes those values, so Brave's own defaults return. Other policies in the same key stay. A value that another tool wrote for the same extra is removed too.
- While any policy is set, Brave's menu says "Managed by your organization". That is expected.
- Removing this app does not put anything back. Press **Put all back** first.
- Tor windows, Speedreader, Playlist and Shields are left alone, because they are useful.
- Strict (Aggressive) blocking and the ads on the new tab page have no documented policy, so they are steps in **Finish in Brave**, undone in the same place. `DefaultBraveAdblockSetting` exists, but only says allow or block, not how strict; it is not used.
- `HighEfficiencyModeEnabled` (Memory Saver) and `BackgroundModeEnabled` are Chromium policies. Brave's guide says it takes all of Chromium's. While they are set, Brave's own switches for them are locked. Background running is already off unless someone turned it on. The two switches show whether this window sets them, not what Brave does by itself.

## Upstream

Brave (package `Brave.Brave`, MPL-2.0, https://brave.com) is downloaded by WinGet on the person's PC. It is not bundled, changed or redistributed, so no notices are needed here. Reason: integrating gets Brave's security updates directly; a fork would have to follow Chromium by itself. This crate's only dependencies are `design-tokens` and `windows-sys` 0.61.2 (MIT OR Apache-2.0).

## Tested

Tests cover the list and the arguments the administrator copy accepts. The whole window was tried in Wine with stand-ins for WinGet and Brave: install, missing WinGet, clean up, several switches in one save, put back, the steps, the keyboard, all three themes and a small screen. **Not tried on Windows**: the real WinGet package, the permission question (also answering No), and whether Brave accepts every policy. Check that at `brave://policy`.
