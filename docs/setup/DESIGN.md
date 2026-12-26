# Setup core design (P5)

Status: library and design. Linux tests pass; the Windows backend is compile-checked only. Nothing here has run on a real Windows PC yet (see [OWNER-TEST.md](OWNER-TEST.md)).

## Scope

- Install only the LyfeOS apps the user picks, plus their dependencies.
- Remove any app on its own, refusing while another installed app still needs it.
- Optional shell integration (context-menu verbs, "Open with" entries, start with Windows), each item off by default and switched on and off on its own.
- Show the full plan before writing anything; verify the result by re-reading the disk and registry.
- Survive power loss: the machine ends up fully rolled back or finishable from the journal.

## Non-goals

- Replacing or changing the Windows shell. Explorer.exe stays the shell; Setup never touches Start, the taskbar, `Winlogon\Shell`, default-app choices (`UserChoice`) or anything outside HKCU.
- Machine-wide installs, services, scheduled tasks, drivers, elevation. No component needs admin rights in v1; a future one that does must get a separate, explicit approval step. (Turning off Windows tracking after the first install is such a step: Settings does it, and Windows asks.)
- Doing updates itself. The Updater (`apps/updater`) does every update; Setup provisions the first release and shows the single "update everything" screen that calls the Updater (see below).
- The installer UI and the `setup.exe` front-end. This is the library they call.
- Changing Explorer, Search or Storage themselves. They are just components here.
- Repair (reinstall in place) and settings import. Later.

## Component catalogue

`catalogue.json` ships inside the signed `setup` release, so the release signature covers it. `load_catalogue` refuses it if its size or SHA-256 differs from the signed manifest.

```json
{"format":"lyfeos-catalogue-v1","components":[
 {"id":"setup","name":"Setup","exe":"bin/setup.exe"},
 {"id":"storage","name":"Storage","exe":"bin/storage.exe"},
 {"id":"search","name":"Search","depends":["storage"],"exe":"bin/search.exe"},
 {"id":"explorer","name":"Explorer","depends":["storage"],"exe":"bin/explorer.exe","features":[
   {"id":"context-menu","label":"Open in Explorer","kind":{"context_menu":{"targets":["Directory","Directory\\Background"]}}},
   {"id":"open-with","label":"Open with Explorer","kind":{"open_with":{"extensions":[".zip"]}}},
   {"id":"startup","label":"Start with Windows","kind":"startup"}]}]}
```

- `id`: `[a-z0-9-]`, 1 to 32 characters. It is also the Updater application name and the install folder.
- `name`: display and Start menu shortcut name. No path characters.
- `depends`: other ids. Closure and cycle detection happen at load and at plan time. `setup` is implicit for everyone and may not be listed.
- `exe`: a path inside the component's signed release. Plan time checks that it is really there.
- Version and size are not in the catalogue: they come from each component's signed release manifest.
- Feature registry values are generated from fixed templates in `src/plan.rs`. The catalogue cannot name arbitrary keys or command lines, only the kind and its targets (`*`, `Directory`, `Directory\Background`, or `.ext`).

## Offline bundle and signatures

Input is a local folder (the installer media; no mandatory cloud):

```text
<bundle>/<id>/release.json        signed app-release-v1 envelope (apps/updater format)
<bundle>/<id>/payload/<path>      the files it lists
```

`UpdaterReleases` calls `updater_core::verify_release` with the pinned key (Ed25519, canonical JSON, path rules, HTTPS URLs). Setup never checks signatures itself. Every payload file is re-hashed against the signed SHA-256 as it is copied. A bundle file changed between planning and applying fails the install, which is then rolled back.

## Install layout

Per user, no admin rights:

```text
%LOCALAPPDATA%\Programs\LyfeOS\
  .setup\journals\<unit>.jsonl         one journal per component or feature
  .setup\parents                       `Programs` folders Setup created, removed with the last unit
  <id>\                                apps/updater Layout root
    current.json                       {"format":"app-current-v1","release":"<release id>"}
    launch.exe                         stable launcher (copied from the signed setup release)
    launch.json                        {"exe":"bin/<app>.exe"}
    logo.ico                           the app logo, for its Start menu shortcut
    releases\<release id>\release.json
    releases\<release id>\payload\...
    staging\, .current-*.tmp           the Updater's temp files
    data\, anything else               user data and files people put here; kept unless asked
%APPDATA%\Microsoft\Windows\Start Menu\Programs\LyfeOS\<Name>.lnk
HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\LyfeOS    (Apps & Features)
```

The `<id>` folder is exactly the Updater's documented on-disk layout (docs/updates/DESIGN.md), so the Updater can update it later. After writing, Setup calls `Updater::inspect` on it, which re-verifies the signature, the complete file set, sizes and hashes; any mismatch fails the install. The Updater has no public "provision first release" call, so Setup writes the documented layout and lets `inspect` prove it. If the Updater later adds one, swap it into `src/releases.rs`.

## Stable launcher

Shortcuts, shell verbs and the Apps & Features entry all point at `<id>\launch.exe`, never into a release folder, so they keep working after the Updater activates a newer release or prunes old ones. `launch.exe` (crate `apps/setup/launcher`, std + serde_json, Windows GUI subsystem so no console flashes) reads `launch.json` and the Updater's `current.json`, refuses traversal, bad release ids, oversized files and non-regular targets, then starts `releases\<id>\payload\<exe>` with the same arguments and that folder as working directory, and exits. It writes nothing, needs no admin rights and changes no Windows setting. If it cannot start the app it shows one error box pointing to Setup.

No program is installed under the name of a Windows program, because tools made for the Windows one then load into ours (a Windhawk mod for `explorer.exe` did). Where the id is such a name, the program is `<id>-app.exe`: `calculator-app.exe`, `explorer-app.exe`, `notepad-app.exe`, `widgets-app.exe`. `setup.exe` is the exception, as every installer is called that. `apps/setup/windows-exe-names.txt` lists the names; `tests/windows_names.rs` and `scripts/build-pack.ps1` check against it. An update only switches the release, so Setup then rewrites `launch.json` for a renamed program (`Setup::relink`), also after going back and at each start of `setup.exe` and the Updates window.

Why it cannot break anything:
- The Updater never touches files in the app root other than `current.json` and its own temp pointers, and retention only deletes `releases\<id>` folders (checked in apps/updater and PR #50). The tests run the real `Updater::inspect` with the launcher files present.
- Setup has never run on any machine yet, so there are no older installs to migrate.
- It is ordinary journalled install content: uninstall and rollback remove it like any other file.
- The launcher binary is part of the signed `setup` release and hash-checked when copied; planning refuses a release without it.

It does not re-verify payload hashes on every start (that would read the whole app each launch); trust rests on the per-user folder ACLs, as in the Updater design.

## Plan, confirm, apply

1. `plan_install` / `plan_features` / `plan_uninstall` return a `Plan`: units in order, each with every action (folder, file with size and SHA-256, registry value, shortcut) and the total bytes. Nothing is written. Free space is checked here and again at apply.
2. The UI shows the plan and the user confirms.
3. `apply(&plan, confirmation)` requires `confirmation == plan.hash()` (SHA-256 of the plan's canonical JSON). Any other plan, including one re-made after something changed, needs its own confirmation. Apply also re-checks that every step is inside the per-user area and HKCU allow-list, and that the machine still matches (no journal appeared or changed since planning).

## Journal, uninstall and rollback

One append-only JSON-lines journal per unit. Records: `begin` (version, plan hash, main exe), one `intent` per change (written and flushed before the change; registry intents carry the previous value and the keys the write creates), `commit` (only after verification), `removing`.

- Things that already existed with the right content are skipped and never journalled, so undo cannot remove what Setup did not create.
- Undo replays intents in reverse: delete created files and shortcuts, restore previous registry values or delete new ones, delete created keys if empty, remove created folders if empty (also a `%LOCALAPPDATA%\Programs` folder Setup had to create). In a component's root it deletes only what Setup and the Updater own: `releases` (also newer releases the Updater added), `staging`, `current.json`, its temp pointers, `launch.exe`, `launch.json`, `logo.ico`. `data` and any file people put there stay, and so does the folder if anything is left, unless the user ticked "remove the folder and everything in it" (`Plan::remove_data`). `Setup::kept_files(&plan)` lists what stays, so the UI can show it before asking.
- Install never adopts Setup's or the Updater's own names left in an app folder (`releases`, `current.json`...): planning refuses and points to the checker. Files people put there do not block an install.
- After undo, every intent is re-checked. The journal is deleted only when all of it verified; otherwise it stays and the removal can be repeated.
- A failed install rolls back that unit and every unit the same plan installed before it.

## Interrupted install

A crash or power loss leaves a journal without `commit`, or with `removing`. Every later plan refuses with `NeedsRecovery` until `recover` runs (the installer runs it at start). `recover` rolls back every unit of an interrupted install plan, including its already-committed units, and finishes interrupted removals. A torn last journal line (power lost mid-append) is ignored, since its change never started. Damage anywhere else is reported as `JournalCorrupt` and nothing is guessed. Tests cut power after each of the first 12 file writes and check the machine comes back clean.

## Smooth install and uninstall

What we took from the per-user installers people like (no code copied):

| From | Idea | In Setup |
|---|---|---|
| Squirrel / Velopack | one click, no admin prompt, `%LOCALAPPDATA%`, a stub exe that starts the current version, app opens after install | `asInvoker` setup.exe, stable `launch.exe`, "Open X now?" |
| Scoop | per-user, a `persist` folder that survives uninstall, `--purge` to delete it | `data` and people's files kept; `--remove-folder` deletes them |
| winget | `repair`, progress bars, `--silent` | `setup repair`, progress bar, `--yes` |

- Review first: `Plan::describe()` gives one plain line per step ("Install Explorer 1.0.0 (4.2 MB, 12 files, Start menu shortcut)"), then the disk space, then one question.
- Progress: `apply_with` calls back after every step with the phase (installing, removing, undoing), the app and done/total.
- Cancel: returning `false` from that callback while installing rolls back everything the plan wrote (`Report.cancelled`). Removals always finish.
- Interrupted (crash, power cut, window closed): the next start runs `recover`, which removes the half-written install and returns `Report.interrupted`; setup.exe then offers "Finish installing now?".
- Repair: `verify()` re-checks installed apps (the Updater checks the release files, so its updates are not damage); `plan_repair` removes and reinstalls only the damaged ones from the media, keeping data and features.
- Uninstall needs no media: `load_installed_catalogue` reads the catalogue from the installed Setup.
- Errors say what happened and what to do ("not enough disk space: needs 5.0 MB, only 1.0 MB free").
- No leftovers: the test `leftovers_check_install_and_uninstall_leave_nothing` snapshots every file, folder and registry value, then installs everything with every feature, adds an Updater update and temp files, uninstalls, and requires the exact same snapshot. It does the same after a failed install and after cancelling at three different points.

Sources: [Velopack installer](https://docs.velopack.io/packaging/installer), [Scoop persistent data](https://github.com/ScoopInstaller/Scoop/wiki/Persistent-data), [winget repair](https://learn.microsoft.com/windows/package-manager/winget/repair), [winget uninstall](https://learn.microsoft.com/windows/package-manager/winget/uninstall).

## Checker

`Setup::check(catalogue)` reports and changes nothing. It finds:

- unfinished installs or removals;
- damaged installed apps (missing or changed files, shortcuts, registry values): fix with repair;
- leftovers: Setup's or the Updater's files in folders of apps that are no longer installed, shortcuts and registry values (verbs, ProgIDs, `OpenWithProgids` entries, `Run` values, the Apps & Features entry) of apps or features that are not installed;
- unfinished Updater downloads (`staging`, temp pointers) in installed apps: reported only, the Updater clears them;
- files people put in LyfeOS folders: reported as kept, never touched.

`Setup::clean(seen, catalogue)` is the separate, confirmed step: it fixes only fixable findings the user was shown that a fresh check still finds (so nothing that appeared after they looked), deletes registry keys only when empty and named `LyfeOS...`, and re-checks afterwards.

## setup.exe

`apps/setup/cli`, a console front end over this library (a windowed UI comes later).

- Double-click from the pack: a numbered app picker (Enter = all), the review, one question, a progress bar, "Open X now?". `setup install explorer --yes` for scripts.
- `uninstall [apps] [--remove-folder]`, `features <app> --on/--off`, `repair`, `check [--clean]`, `list`. Apps & Features "Uninstall" runs `setup uninstall` through the launcher.
- No admin prompt: `build.rs` embeds `setup.exe.manifest` (`asInvoker`, UTF-8, long paths) on MSVC builds, because Windows otherwise asks for admin for exes named like installers.
- One at a time: a lock file in `%TEMP%` opened exclusively with delete-on-close, so it never stays behind.
- Ctrl+C during an install cancels and rolls back; closing the window ends Setup and the next start tidies up.
- Removing or repairing Setup itself: the installed setup.exe copies itself to `%TEMP%`, continues from there, and that copy deletes itself when done.
- The release-signing public key is compiled in from `LYFEOS_RELEASE_KEY` (see PACK.md); without it setup.exe refuses to run.

The one-installer pack is designed in [PACK.md](PACK.md).

## Shell integration

All under `HKCU\Software\Classes` or the HKCU `Run` key. Off by default; one unit per feature, so each turns on and off on its own and restores any value it replaced.

- Context menu: classic static verb `Software\Classes\<target>\shell\LyfeOS.<app>.<feature>` with a `command` subkey. On Windows 11 it appears under "Show more options"; the top-level menu needs an `IExplorerCommand` COM handler plus package identity, which is out of scope for v1.
- Open with: a `LyfeOS.<app>` ProgID plus `Software\Classes\.<ext>\OpenWithProgids`. It never sets the default app; Windows protects that choice and the user makes it in Settings.
- Start with Windows: one HKCU `Run` value, only if ticked.
- After any change under `Software\Classes`, `SHChangeNotify(SHCNE_ASSOCCHANGED)` tells Explorer to refresh.

## Privileges and safety

- No elevation anywhere. The registry API in `Host` cannot name any hive except HKCU, and apply refuses keys outside `Software\Classes\...`, the `Run` key and the LyfeOS Uninstall key.
- File actions must sit under the two LyfeOS folders above, with no `..`.
- Defender, SmartScreen, Windows Update, Secure Boot, TPM, Store, Xbox and anti-cheat are not touched. Unsigned payloads are refused by the Updater's signature check; Authenticode signing of the binaries is a release step, not this library.

## Packaging formats

| Option | Fit | Verdict |
|---|---|---|
| MSIX | Clean per-user install and removal, Store-ready, auto-update. But the app runs with package identity and a virtualised registry and AppData; classic context-menu registry entries are not supported; shell extensions need `IExplorerCommand` declared in the manifest; every package must be signed. | Later, as an extra channel for the Store, once the apps are stable. |
| MSI via WiX | Mature, enterprise-friendly, transactional rollback. Per-user MSI is awkward (ALLUSERS/MSIINSTALLPERUSER quirks), per-component optional installs need a bootstrapper (Burn), and the WiX Toolset is MS-RL, with v6 and later adding the paid Open Source Maintenance Fee for commercial users. | Not now. Reconsider only for managed or enterprise deployment. |
| Own per-user installer (this crate) | Exactly the modular, per-user, HKCU-only, journalled model the roadmap asks for; reuses the Updater's signing and layout; no third-party toolchain or licence fee. Costs: we own rollback correctness and Windows edge cases, and SmartScreen reputation needs an Authenticode-signed `setup.exe`. | Recommended for v1. |

Sources: Microsoft Learn, [Integrate a packaged desktop app with File Explorer](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/integrate-packaged-app-with-file-explorer) and [Support legacy context menus for packaged apps](https://learn.microsoft.com/windows/msix/packaging-tool/support-legacy-context-menus); FireGiant, [About the WiX Toolset](https://docs.firegiant.com/wix/) and [Open Source Maintenance Fee](https://docs.firegiant.com/wix/osmf/). No WiX or MSIX code is used.

## Upstreams

No upstream installer code is copied or forked. Dependencies with versions and licences: [apps/setup/DEPENDENCIES.md](../../apps/setup/DEPENDENCIES.md); summary in [docs/THIRD_PARTY.md](../THIRD_PARTY.md). All are MIT, Apache-2.0 or BSD-3-Clause; no GPL.

## Test plan

Linux (`cargo test`: 31 Setup tests against `FakeHost` and the real Updater verifier, plus 3 launcher tests that run the real `launch` binary):

- dependency closure, order, cycles, unknown ids, hostile catalogue paths and targets;
- plan writes nothing; wrong or other plan's hash refused; install verified; shell integration off by default;
- the installed layout passes the real `Updater::inspect` on disk, and the real launcher resolves it; a setup release without the launcher is refused;
- launcher: follows an Updater switch to a newer release, refuses traversal, bad ids, missing or oversized files, passes arguments with spaces and quotes unchanged;
- features on and off one by one, previous registry values restored;
- dependency in use refused; uninstall keeps `data`, removes newer Updater releases; full uninstall leaves nothing else;
- disk full mid-install, not enough space, registry write refused, Updater check failing: all fully rolled back;
- file locked during uninstall: reported, journal kept, `recover` finishes after unlock;
- power loss after each of the first 12 writes, then `recover`: clean, and install works again;
- torn journal line ignored; corruption refused;
- swapped payload, edited catalogue, foreign signature: refused;
- steps outside the user area refused;
- round 4: plain review lines and progress, rollback progress, finish after an interruption, repair restores damage and keeps data, uninstall without media, a missing media file caught before writing, files people add kept unless "remove the folder", cancel at three points, the leftovers snapshot test, checker report plus confirmed cleanup that skips anything new;
- setup.exe: argument parsing, the picker, and "no answer is never a yes" (3 tests); the bloom runs dot, bud, open rose, blow-away, title on the top row; the canvas follows the console size; plain output is ASCII with no escapes; a frame stays cheap; reduced motion draws one still frame and a key skips to the title; the questions default and speak French, preferences are written once (7 tests);
- update screen: a newer pack is listed, a release signed with another key is refused; a real Updater update from a pack folder, a tampered file refused with the old version still active, the launcher starting the new release (2 tests); pack builder: signs a payload the real Updater verifier accepts (1 test).
- bug-hunt regressions: Setup's own leftover names in an app folder are never adopted; plans are re-checked at apply against what is installed; components dropped from a newer catalogue can still be removed; power loss after each of the first 12 deletes of an uninstall, then `recover`; a torn journal line followed by a failed removal stays readable; Windows device names refused as shortcut names; the launcher refuses `.bat`/`.cmd` targets.

Windows: compile and clippy for `x86_64-pc-windows-msvc` only. Runtime checks are in OWNER-TEST.md.

## Welcome screen (first run)

The first time setup.exe opens from a pack on a PC with nothing installed, it shows the "Bloom" preset from docs/DESIGN.md (`apps/setup/cli/src/bloom.rs`, original code): a 3D rose with stem and two leaves, drawn in ASCII with 24-bit colour (each cell has a solid shade behind a lighter glyph, and petal edges are outlined with `( ) / \ _ -`), at 24 fps for about 12 seconds. A point of light grows into a bud on a stem, the leaves unfold, the bud opens and turns, the petals blow away to the right while a golden seed drifts after them, then the title appears: "LyfeOS" in large original block letters (gold, with a deep rose shadow) arriving one letter at a time, a band of light running across them, "Welcome to" above and "Bienvenue" below. It rests, then slides up to the top rows, and the language question follows right under it as one page. The rose fills the console window: larger windows get a finer rose (72x28 to 240x64 cells). Each frame is computed from the clock in a few milliseconds (release build), one write per frame, cursor hidden while drawing. Any key jumps straight to the title. With reduced motion (Windows "Animation effects" off, or `--plain`) only the open rose is drawn, once, then the finished big title; with no colour support or `NO_COLOR` it is plain text, and the title is the words only (no big letters), which also suits screen readers. Nothing waits on it and it never asks for a password.

Then four questions, Enter = the first choice each time, so it never blocks:

1. Language / Langue: English, Français. The next questions follow it.
2. Theme: match Windows, light, dark, high contrast (the Settings `appearance.theme` values).
3. Code colours: match the theme (the design-token syntax colours), high contrast, plain text.
4. Companion: a pixel pet for JARVIS's pill, or nobody (`apps/setup/cli/src/companion.rs`). Each pet is drawn in the console and the chosen one hops; plain consoles and screen readers get the names. This answer also goes to Settings as `jarvis.pill.companion`, unless Settings already has one.

After the install succeeds the answers go to `%LOCALAPPDATA%\Programs\LyfeOS\setup\data\preferences.json` (`lyfeos-preferences-v1`, also records reduced motion), written once and never overwritten. It is Setup's `data` folder, so uninstall keeps it unless "remove the folder" is ticked. Cancelled install: nothing is saved and the welcome shows again next time. Not done yet: Settings does not read this file (only the companion reaches it), and setup.exe's own messages stay in English.

## Try before installing

`setup try [apps] [--minutes N]`, or typing `try` at the picker, runs apps for 15 minutes without installing them (`apps/setup/src/trial.rs`). The idea comes from [WinRust](https://github.com/HuhDept/WinRust); no code was copied.

1. The chosen apps are copied to `%TEMP%\LyfeOS-try` by the normal install code, so the signature and every file are checked as usual. The registry values and shortcuts are taken out of the plan first.
2. Each app starts with `USERPROFILE`, `LOCALAPPDATA` and `APPDATA` inside that folder, so its settings and its notes land there.
3. Two minutes before the end a small box says so. The trial also ends when every app is closed, or with Ctrl+C in Setup's window.
4. The apps are asked to close, and ended after 20 seconds if they do not. Only programs that run from the trial folder are touched.
5. Files the user made in the trial's home folder move to `Documents\LyfeOS trial`. Files saved elsewhere stay where they are. Then the folder is deleted, and Setup offers to install what was tried. If the files cannot be moved, nothing is deleted.

A trial that was cut off (power, a crash) is ended the same way the next time setup.exe starts, whatever it was started for.

Only Calculator, Calendar, Clock, Media, Notepad, Notes, Sketch and Weather can be tried (`TRIAL_APPS`), and only while they are not installed. Apps that change Windows would leave traces. Clipboard and Screenshot watch what you do. Launcher starts other programs, and those would get the trial's folders instead of the real ones.

Limits: a browser that Weather opens gets the trial's folders too if it was not running yet. Notifications may not show in a trial, because their registration is a registry value. The lock is held for the whole trial, so Setup and Updates wait. Not run on Windows, only in Wine; closing Setup's window during a trial is not tried at all.

## Update everything

`setup update [apps]`, and also automatically when a newer pack is double-clicked on a PC that already has LyfeOS apps: one screen lists every installed app as `Explorer 1.0.0 -> 1.1.0`, `nothing newer here` or `damaged: run setup repair`, then one question. Each app is then updated by the real Updater (`Updater::update`) from the pack folder: a small local `ReleaseSource` hands it `release.json` and each file by the URL its signed manifest lists, so the Updater's own signature, hash, atomic-switch, rollback and retention (keeps 2 versions) apply unchanged. A failed update leaves the app on its old version. The online source (channels, delta downloads from PR #50) needs the release server first; it is not wired here.

## Apps that are open during an update

The Updates window and `setup update` do the same:

1. No update and no going back while a game runs or Game mode is on. Session says so (`session_core::game_runs()`); without Session nobody knows, so nothing waits. It is asked again before each app, and the rest wait if a game starts.
2. The Updater switches to the new version first, next to the old one. A crash at any step leaves an app that opens: `apps/updater/tests/killed.rs` ends the updating program at each step and checks that. A power cut, where the disk can lose what was written, is not tested.
3. Then, after one question, an open app is asked to close, as its own close button does, and is opened again through `launch.exe` (`apps/setup/src/running.rs`). It is never ended by force. An app with unsaved work keeps it or asks; without an answer in 30 seconds it stays open on the old version, and the summary names it.

An app counts as open when a program from `<id>\releases\` has a window with a close button, or a hidden main window whose class starts with `LyfeOS.` (tray apps).

Some apps stay open on the old version, and the summary names them: Archive, Automation, Clipboard, Explorer, Media, Notes, Screenshot, Search, Storage and Updates (`STAY` in `running.rs` says why for each). Closing them from outside would lose something without a question, or only hide them. A new app that stops work when it closes belongs on that list until it asks first.

Limits: an app opens again as from the Start menu, so what it showed comes back only if the app remembers that itself, as Notepad does. If you answer an app's question after those 30 seconds, it closes and you open it yourself. Not tried on Windows, only in Wine.

## Known limits and next steps

- A running app pinned from the taskbar pins the release exe, not the launcher; it needs an AppUserModelID with a relaunch command pointing at `launch.exe` (app-side work).
- Shell-verb and shortcut icons show the launcher's icon until the launcher gets per-app icons.
- The manifest embedding, Ctrl+C, the `%TEMP%` copy and its self-delete are compiled for Windows but not run yet (OWNER-TEST.md).
- setup.exe is a console app for now; a windowed picker with the design system comes later.
- Apps keep their settings in `<id>\data`; apps that also write to `%APPDATA%\LyfeOS\<App>` (Search does) are not cleaned by uninstall yet. Next: a catalogue `data` list limited to `%APPDATA%\LyfeOS` and `%LOCALAPPDATA%\LyfeOS`, removed only with "remove the folder".
- Data a component keeps outside its own `data` folder is not removed by "also remove my data". Data kept when an app was removed on its own is not cleaned by a later full uninstall.
- `EstimatedSize` is not set in Apps & Features.
- `SystemHost` reads only REG_SZ and REG_DWORD values (REG_EXPAND_SZ is read unexpanded and refused); any other type already at a name Setup writes fails safely.
- No lock against two Setup processes applying at once; the front-end must allow one instance only.
