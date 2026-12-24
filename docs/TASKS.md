# Everything left to do

The one list of work for the agents. Written 2026-12-24 against `vibe/main` at `d8058f1`, from the roadmap, the design documents, the open pull requests and the code. 106 tasks: 85 ready to start, 21 waiting for the owner, plus the tests that need the owner's PC.

**Owner: how to use it.** Copy one grey box into a new chat. That is all. Start with the five below.

## Start with these five

1. `FIX-01` Prove that Review cannot run a planted program. Nobody has proven that safety claim yet.
2. `TEST-02` Check the first-day guide's commands, so your first day has no broken line.
3. `TEST-03` Install, repair, update, go back, uninstall.
4. `FIX-05` Let updates close every app safely.
5. `TEST-01` Run every owner test that needs no special hardware. This makes your own test list much shorter.

These five can run at the same time, except that FIX-05 and TEST-03 both touch Setup: do TEST-03 first.

## Rules for every task

1. **Read first:** AGENTS.md, docs/wiki/index.md, the decisions in docs/wiki/decisions, and the app's README. The code wins over any document, also over this one.
2. **Check that the task is still open** in the code and in the open pull requests. If it is done, tick it here and stop.
3. **Draft pull requests into `vibe/main` only.** Never push or merge to `main`. No force push. Merge only after the owner says so. One task is one pull request; an L task may be several.
4. **Smallest change that fully solves it.** No extra features. Choose sensible defaults yourself and list them in the pull request.
5. **Windows stays safe:** never weaken Defender, Windows Update, Secure Boot, TPM, drivers, the Store, Xbox or anti-cheat. No kernel tricks, no code put into other programs, no RAM cleaners, no tweaks without a measured gain. The one exception is the opt-in taskbar clock (decision 0011).
6. **Everything can be undone.** Ask before anything that needs administrator rights, deletes, costs money or downloads a lot.
7. **Never in Git:** programs, keys, passwords, models, Windows files, private pictures, personal details. The repository is public.
8. **Target PC:** Ryzen 5 9600X, Radeon RX 9060 XT 16 GB, 16 GB memory. So AMD, no CUDA. No Python at run time, no forced cloud. The main model is LFM 3 1.7B, and Gemma 4 12B is the bigger one. Never touch the owner's Unsloth.
9. **Borrowed work:** record address, version, licence and reason in docs/THIRD_PARTY.md and the app's SBOM.md. GPL code only in a separate process. LyfeOS's own licence is parked, so spend no time on it.
10. **Look:** calm, Japanese-inspired, solid surfaces, own icons, the shared parts of crates/design-tokens. No glass, no blur. Use [Grainrad](https://grainrad.com/) for ASCII art. Our own question boxes, not Windows' grey ones. Every shortcut goes in crates/hotkeys.
11. **Tests:** run the app's tests and `scripts/local-checks.sh` for the crates you changed. Do not run `cargo fmt` on apps/jarvis. Never skip a test to get green.
12. **Be honest:** say what ran where. Linux, Wine and GitHub's Windows are not a real PC. No claims about speed, games, graphics or anti-cheat without a test on the owner's PC.
13. **No windows, clicks or typing on the owner's own desktop** without a yes.
14. **Prompts for the owner** always go in a copyable box, with the next step first.

**Testing on GitHub's Windows:** add a temporary workflow on your branch with `runs-on: windows-latest`. Key presses, clicks, window pictures and screenshots work there. It runs as administrator and has no graphics driver, microphone or speakers. `scripts/open-apps.ps1` and `.github/workflows/open-apps.yml` show how. Runs are free because the repository is public.

**Sizes:** S is one small pull request. M is one normal one. L is several, so write a short plan first.

**Two agents at once** is fine when the tasks touch different apps. Tasks that change `crates/design-tokens` or `apps/setup` go one after the other. Before you start, look for an open pull request with the task's ID in its title, and put the ID in yours.

## All tasks at a glance

**1. Fix now**

- `FIX-01` Prove that Review cannot run a planted program (S)
- `FIX-02` Replace the plain grey Windows question boxes (M)
- `FIX-03` Make the language and theme picked in Setup count (M)
- `FIX-04` Stop Clipboard refusing ordinary long links (S)
- `FIX-05` Let updates close every app safely (M)
- `FIX-06` Take slow work off Launcher's window thread (M)
- `FIX-07` Take picture and folder loading off Media's window thread (M)
- `FIX-08` Save every open app's work if Windows closes (M)
- `FIX-09` Keep the notes vault in recovery snapshots (S)
- `FIX-10` Offer to remove app data at uninstall (M)
- `FIX-11` Survive Setup being closed in the middle of a trial (S)
- `FIX-12` Give the browser setup tool its first click (S)
- `FIX-13` Stop a leftover control file confusing Echo (S)
- `FIX-14` Ask before Echo clicks something without a name (S)
- `FIX-15` Fix the JARVIS test that fails now and then (S)
- `FIX-16` Show dates in the person's own time in Notepad (S)
- `FIX-17` Make Control Centre scroll past six apps with sound (S)
- `FIX-18` Make the widget picker scroll (S)
- `FIX-19` Keep Session safe from a silent program (S)
- `FIX-20` Write Packages' hold list safely (S)
- `FIX-21` Fix shared drawing details (S)
- `FIX-22` Remove the copied Clipboard settings (S)
- `FIX-23` Test the gaming connection on IPv6 (M)
- `FIX-24` Make big text files fast in Notepad (L)

**2. Test on GitHub's Windows**

- `TEST-01` Run every owner test that needs no special hardware (L)
- `TEST-02` Check the first-day guide's commands (S)
- `TEST-03` Install, repair, update, go back, uninstall (M)
- `TEST-04` Restart crashed apps through Session (S)
- `TEST-05` See every notification and click it (S)
- `TEST-06` Run Preview as a normal person, not an administrator (M)
- `TEST-07` Look at every window at 100, 150 and 200 percent, and in high contrast (M)
- `TEST-08` Measure start time, memory and idle work of every app (S)
- `TEST-09` Install a few real apps through Packages (S)
- `TEST-10` Run JARVIS and Echo with a real model on the processor (L)
- `TEST-11` Start Dictation on Windows (M)
- `TEST-12` Run Terminal's first setup (S)
- `TEST-13` Build the USB stick image again with today's code (M)
- `TEST-14` Test the bug fixes of the second VM round again (S)

**3. Finish what is half built**

- `BUILD-01` Let a screen reader and Echo read our own windows (L)
- `BUILD-02` Make notifications useful everywhere (M)
- `BUILD-03` Connect the approved Automation ideas to Windows (L)
- `BUILD-04` Save sound presets (M)
- `BUILD-05` Finish Mail (L)
- `BUILD-06` Put Terminal in the installer (M)
- `BUILD-07` Put JARVIS, Echo and Dictation in the installer (L)
- `BUILD-08` One button that starts the whole voice part (M)
- `BUILD-09` Answer JARVIS's questions by voice (M)
- `BUILD-10` Change dictation language without a restart (S)
- `BUILD-11` Hear better in noise and French (L)
- `BUILD-12` Set the wake word properly (M)
- `BUILD-13` Give the JARVIS pill its missing states (S)
- `BUILD-14` Connect JARVIS to more of our apps (M)
- `BUILD-15` Let Echo understand 'this button' (M)
- `BUILD-16` Finish the Tern agent panel (M)
- `BUILD-17` Add more layouts to Terminal (S)
- `BUILD-18` Give Echo a stable engine check (S)
- `BUILD-19` Let Recovery bring back more (M)
- `BUILD-20` Keep more in Clipboard and Preview on a PC without a graphics driver (L)

**4. Roadmap work by phase**

- `P0-01` Decide and record the interface toolkit (S)
- `P0-02` Make one parts list and notice file for everything (M)
- `P0-03` Check keyboard use in every app (M)
- `P0-04` Make reduced motion and high contrast work everywhere (S)
- `P1-01` Prepare for Monitor (S)
- `P1-02` Make Settings show who changed what (M)
- `P2-01` Update one app at a time in Packages (S)
- `P2-02` Add Microsoft Store apps to Packages (M)
- `P2-03` Show what an install will do (M)
- `P2-04` Preview files straight from Explorer (M)
- `P2-05` Pack zips on all processor cores (M)
- `P2-06` Add better window moves to Workspaces (M)
- `P2-07` Improve Sketch, phase B (L)
- `P2-08` Improve Sketch, phases C and D (L)
- `P2-09` Finish the small gaps in Media and Widgets (M)
- `P3-01` Finish Review (S)
- `P3-02` Make macros harder to break (M)
- `P3-03` Show network history (M)
- `P3-04` Clean up what is left of Sandbox (S)
- `P4-01` Get updates from GitHub Releases (L)
- `P4-02` Connect the Resource Engine (L)
- `P4-03` Show memory before and after (S)
- `P4-04` Tidy the test and build system (M)
- `P5-01` Give Setup a real window (L)
- `P5-02` Fix taskbar pins and icons (S)
- `P5-03` Bring the documents up to date (M)
- `P5-04` Show help inside the apps (S)

**5. The road to the OS**

- `OS-03` Stage 3: sign-in and return (L)
- `OS-04` Stage 4: one layer for all assistants (L)
- `OS-05` Stage 5: hardware and files (L)
- `OS-06` Stage 6: our own desktop bar and home screen (L)

**6. Ideas that need the owner's yes**

- `ASK-01` Run the big feature research prompt (L)
- `ASK-02` Short words that grow (M)
- `ASK-03` Send a file to your phone (M)
- `ASK-04` What a subtitle word means (M)
- `ASK-05` An optional dock (M)
- `ASK-06` French in every app (L)
- `ASK-07` The rest of the first list of app ideas (M)
- `ASK-08` Small ideas from other open source apps (M)
- `ASK-09` More from the voice assistant ideas (M)
- `ASK-10` Scoop as a third source in Packages (M)
- `ASK-11` A second hidden desktop for agents (L)
- `ASK-12` Projects that open more (S)
- `ASK-13` Get more games from Game Library (M)
- `ASK-14` Echo sees the screen with a local model (L)
- `ASK-15` Clean up branches and old pull requests (M)
- `ASK-16` Battery, mice, keyboards and headsets (M)
- `ASK-17` More than one city in Weather (S)

## 1. Fix now

Known bugs and gaps in what is already built. Top first.

### FIX-01 · Prove that Review cannot run a planted program

- [ ] **Size S**

```text
Do task FIX-01 of LyfeOS: Prove that Review cannot run a planted program.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/review/tests/review.rs, docs/review/DESIGN.md

Review opens repositories that may be hostile. Four tests plant a program in one. They only count where plain Git really runs the planted program, and that is only checked when CI=1. That run has never happened, so the safety claim is unproven. Run `cargo test` in apps/review with CI=1 on GitHub's Windows and on Linux. If a test prints NOT PROVEN, make the trap one that plain Git does run. If Review runs a trap, fix Review.

Use /superpowers:systematic-debugging: reproduce it with a failing test first. If it is already fixed, say so and only tick it off.
Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: All four tests pass with CI=1 on Windows, none prints NOT PROVEN, and docs/review/DESIGN.md links the run.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick FIX-01 in docs/TASKS.md. Say what you did not test.
```

### FIX-02 · Replace the plain grey Windows question boxes

- [ ] **Size M**

```text
Do task FIX-02 of LyfeOS: Replace the plain grey Windows question boxes.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: crates/design-tokens/src/ui/win32.rs and win32_panel.rs, then each app

The owner dislikes the plain grey Windows message boxes. Settings already uses our own box, `win32::ask`. `MessageBoxW` is still used by the shared panel (`confirm`, `confirm_or_cancel`) and by Packages, Control Centre, Automation, Workspaces, Notepad, Review, Notes, Mail, Media, Sketch, Launcher, Helper, Calendar and Setup. Change the shared panel first, because many apps get the fix from there. Then do the apps. Keep the same default button, Escape and Enter. Keep MessageBoxW only for errors before a window can exist, with a comment that says why. Leave Explorer, Search and Storage alone.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.
Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: A search for MessageBoxW finds only the commented early-error cases and the three apps left alone. Each kind of box has a light and a dark picture in the pull request, and Escape never means yes.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick FIX-02 in docs/TASKS.md. Say what you did not test.
```

### FIX-03 · Make the language and theme picked in Setup count

- [ ] **Size M**

```text
Do task FIX-03 of LyfeOS: Make the language and theme picked in Setup count.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/setup/cli/src/welcome.rs, apps/settings

Setup asks for a language and a theme and saves them in its own preferences.json. Only Setup reads that file, so the theme answer changes nothing in the apps. Hand the theme over to Settings the way the startup picture already is (`ask_settings` in apps/setup/cli/src/main.rs). There is no French in the app windows yet, so make Setup say honestly what the language answer changes, until ASK-06 is decided. Never overwrite a theme that the person already chose in Settings.

Use /superpowers:systematic-debugging: reproduce it with a failing test first. If it is already fixed, say so and only tick it off.

Done when: Picking Dark in a first install opens every app in dark, a second install keeps a theme changed later in Settings, and both have a test.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick FIX-03 in docs/TASKS.md. Say what you did not test.
```

### FIX-04 · Stop Clipboard refusing ordinary long links

- [ ] **Size S**

```text
Do task FIX-04 of LyfeOS: Stop Clipboard refusing ordinary long links.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/clipboard/src/sensitivity.rs

`high_entropy_token` treats any piece of 32 to 4096 mixed letters and digits as a secret, so many normal web links are never saved. Judge the parts of an http or https link one by one. Still refuse links that carry a token, key, signature, code or password in the query, in the fragment or before an @. Do not weaken any other rule. If a link is unclear, refuse it.

Use /superpowers:systematic-debugging: reproduce it with a failing test first. If it is already fixed, say so and only tick it off.

Done when: Tests hold at least 15 ordinary long links that are saved and 15 links with secrets that are refused, and every old test still passes.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick FIX-04 in docs/TASKS.md. Say what you did not test.
```

### FIX-05 · Let updates close every app safely

- [ ] **Size M**

```text
Do task FIX-05 of LyfeOS: Let updates close every app safely.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/setup/src/running.rs

Ten apps in the `STAY` list are left open during an update, because closing them would lose something or not end them. So they keep running the old version until the person closes them. Go through archive, automation, clipboard, media, notes, screenshot and updates one by one. Teach the app to save its state and end when asked, or to answer 'busy' with a reason, and take it off the list. Notes must reopen its open notes. Media must come back at the same second. Never kill an app. Leave explorer, search and storage on the list.

Use /superpowers:systematic-debugging: reproduce it with a failing test first. If it is already fixed, say so and only tick it off.
Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: An update on GitHub's Windows closes, replaces and reopens each app taken off the list with nothing lost, and an app that is busy stays open with a clear reason.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick FIX-05 in docs/TASKS.md. Say what you did not test.
```

### FIX-06 · Take slow work off Launcher's window thread

- [ ] **Size M**

```text
Do task FIX-06 of LyfeOS: Take slow work off Launcher's window thread.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/launcher

Launcher runs its query work on the thread that draws the window, so a slow source freezes typing. Move it to a worker, drop answers to old text, and keep the order of results steady. Also: recent.rs writes the recent list with a plain `fs::write`, so a crash can empty it. Write to a temporary file and rename it, as Media does. A result from today's events should open that event, not only the app.

Use /superpowers:systematic-debugging: reproduce it with a failing test first. If it is already fixed, say so and only tick it off.

Done when: A test with a source that sleeps 2 seconds shows typing is never blocked, a cut-off write keeps the old recent list, and a today result opens its item.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick FIX-06 in docs/TASKS.md. Say what you did not test.
```

### FIX-07 · Take picture and folder loading off Media's window thread

- [ ] **Size M**

```text
Do task FIX-07 of LyfeOS: Take picture and folder loading off Media's window thread.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/media/src/platform/windows.rs

Media decodes pictures and scans folders on its window thread, so a big photo or a slow drive freezes it. Move both to a worker with cancel. Also handle a folder path longer than 260 characters, and keep two open Media windows from overwriting each other's saved positions.

Use /superpowers:systematic-debugging: reproduce it with a failing test first. If it is already fixed, say so and only tick it off.
Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: A 100-megapixel picture and a folder of 20,000 files open without a frozen window, a long path works, and two windows keep both positions.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick FIX-07 in docs/TASKS.md. Say what you did not test.
```

### FIX-08 · Save every open app's work if Windows closes

- [ ] **Size M**

```text
Do task FIX-08 of LyfeOS: Save every open app's work if Windows closes.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: all apps with something unsaved

Check what each app does at sign-out, shutdown and restart (WM_QUERYENDSESSION and WM_ENDSESSION). Notepad already keeps its tabs. Check Notes, Sketch, Mail (a half-written message), Calendar, Review comments, Automation while recording, and Media. Fix the ones that lose something. Do not block shutdown for longer than Windows allows.

Use /superpowers:systematic-debugging: reproduce it with a failing test first. If it is already fixed, say so and only tick it off.
Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: A table in the pull request lists each app with what is kept, proven by a test that sends the two messages, and nothing typed is lost.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick FIX-08 in docs/TASKS.md. Say what you did not test.
```

### FIX-09 · Keep the notes vault in recovery snapshots

- [ ] **Size S**

```text
Do task FIX-09 of LyfeOS: Keep the notes vault in recovery snapshots.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/recovery/src/snapshot.rs

A snapshot only includes notes in Documents\LyfeOS Notes. Someone who moved their vault loses that protection without being told. Read the vault folder from the setting Notepad uses. If it is too large or cannot be reached, say so in the snapshot's result.

Use /superpowers:systematic-debugging: reproduce it with a failing test first. If it is already fixed, say so and only tick it off.

Done when: A snapshot holds a vault in another folder, puts it back, and shows a plain message when it had to leave it out.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick FIX-09 in docs/TASKS.md. Say what you did not test.
```

### FIX-10 · Offer to remove app data at uninstall

- [ ] **Size M**

```text
Do task FIX-10 of LyfeOS: Offer to remove app data at uninstall.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/setup

Uninstall keeps app data, which is right, but some data in %APPDATA%\LyfeOS is never offered for removal, because the catalogue has no `data` entry for it. Add the folders per app, show their size, and leave the tick off. Fill in `EstimatedSize` as well, so Windows' own app list shows a size. Never touch documents, notes or pictures.

Use /superpowers:systematic-debugging: reproduce it with a failing test first. If it is already fixed, say so and only tick it off.

Done when: Uninstall with the tick removes only that app's listed folders, without it nothing goes, and Windows shows a size. A test plants a link inside the folder and nothing outside is deleted.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick FIX-10 in docs/TASKS.md. Say what you did not test.
```

### FIX-11 · Survive Setup being closed in the middle of a trial

- [ ] **Size S**

```text
Do task FIX-11 of LyfeOS: Survive Setup being closed in the middle of a trial.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/setup

Setup can try an app without installing it, and cleans up at the end. Closing the window in the middle is untested. Test the close button, a kill and a restart of the PC. The next start of Setup must find and offer to clean what was left, and keep files the person saved.

Use /superpowers:systematic-debugging: reproduce it with a failing test first. If it is already fixed, say so and only tick it off.
Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: All three cases end clean after the next start, with a test for each.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick FIX-11 in docs/TASKS.md. Say what you did not test.
```

### FIX-12 · Give the browser setup tool its first click

- [ ] **Size S**

```text
Do task FIX-12 of LyfeOS: Give the browser setup tool its first click.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/browser-setup/src/windows.rs, fn fit

`fit()` calls SetWindowPos without SWP_NOACTIVATE (line 297) while the window opens. The same mistake swallowed the first focus in other windows of ours, so that the first key press went nowhere. Show the bug first, then fix that call.

Use /superpowers:systematic-debugging: reproduce it with a failing test first. If it is already fixed, say so and only tick it off.
Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: On GitHub's Windows, Tab and Enter work as the first keys after the window opens.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick FIX-12 in docs/TASKS.md. Say what you did not test.
```

### FIX-13 · Stop a leftover control file confusing Echo

- [ ] **Size S**

```text
Do task FIX-13 of LyfeOS: Stop a leftover control file confusing Echo.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/desktop-agent/src/control.rs

After a crash, Echo's control file stays behind and a program can try to talk to an Echo that is gone. Check that the process in the file is alive and is really Echo before using it. Replace a dead file at the next start.

Use /superpowers:systematic-debugging: reproduce it with a failing test first. If it is already fixed, say so and only tick it off.

Done when: A test leaves a file from a dead process and one from another program. Both are ignored and replaced.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick FIX-13 in docs/TASKS.md. Say what you did not test.
```

### FIX-14 · Ask before Echo clicks something without a name

- [ ] **Size S**

```text
Do task FIX-14 of LyfeOS: Ask before Echo clicks something without a name.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/desktop-agent/src/risk.rs

Echo asks before risky buttons by reading their names. A click on a place on the screen that has no name gives the check little to go on. In Drive mode, ask before such a click unless the person pointed at it. Also catch lookalike letters in risky words, such as a Cyrillic a in 'pay'.

Use /superpowers:systematic-debugging: reproduce it with a failing test first. If it is already fixed, say so and only tick it off.

Done when: Tests cover a nameless click, a nameless click inside a risky window, and ten risky words with lookalike letters. All of them ask.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick FIX-14 in docs/TASKS.md. Say what you did not test.
```

### FIX-15 · Fix the JARVIS test that fails now and then

- [ ] **Size S**

```text
Do task FIX-15 of LyfeOS: Fix the JARVIS test that fails now and then.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/jarvis-host/tests/desktop_risky.rs

This test fails about 1 run in 20 with 'peer gone' while shutting down, after its safety checks passed. The in-memory session treats a client that leaves at shutdown as an error. Fix the cause. Do not add a retry, a sleep or a skip.

Use /superpowers:systematic-debugging: reproduce it with a failing test first. If it is already fixed, say so and only tick it off.

Done when: 200 runs in a row pass.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick FIX-15 in docs/TASKS.md. Say what you did not test.
```

### FIX-16 · Show dates in the person's own time in Notepad

- [ ] **Size S**

```text
Do task FIX-16 of LyfeOS: Show dates in the person's own time in Notepad.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/notepad/src/vault/daily.rs, editor.rs

Notepad has a UTC path for dates beside the local one, and conflict file names use UTC. Find every place on Windows where a date the person sees comes from UTC and use local time. Just after midnight in Paris, 'today' must be today.

Use /superpowers:systematic-debugging: reproduce it with a failing test first. If it is already fixed, say so and only tick it off.

Done when: Tests at 00:30 and 23:30 in a zone ahead of UTC and one behind it give the right daily note and file name.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick FIX-16 in docs/TASKS.md. Say what you did not test.
```

### FIX-17 · Make Control Centre scroll past six apps with sound

- [ ] **Size S**

```text
Do task FIX-17 of LyfeOS: Make Control Centre scroll past six apps with sound.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/control-centre/src/windows.rs:38

The mixer shows six apps at most. A seventh cannot be reached. Add scrolling with mouse wheel, arrow keys and a visible scroll mark.

Use /superpowers:systematic-debugging: reproduce it with a failing test first. If it is already fixed, say so and only tick it off.
Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

Done when: With ten fake sound apps, all ten can be reached by mouse and by keyboard.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick FIX-17 in docs/TASKS.md. Say what you did not test.
```

### FIX-18 · Make the widget picker scroll

- [ ] **Size S**

```text
Do task FIX-18 of LyfeOS: Make the widget picker scroll.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/widgets/src/windows.rs:68

The picker stops at 12 widgets because it does not scroll. People can write their own widgets, so they can go past that. Add scrolling.

Use /superpowers:systematic-debugging: reproduce it with a failing test first. If it is already fixed, say so and only tick it off.
Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

Done when: 30 widgets can be picked by mouse and by keyboard.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick FIX-18 in docs/TASKS.md. Say what you did not test.
```

### FIX-19 · Keep Session safe from a silent program

- [ ] **Size S**

```text
Do task FIX-19 of LyfeOS: Keep Session safe from a silent program.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/session/src/windows.rs:71

A program that connects to Session and says nothing keeps its place forever. Give a new connection a short time to say hello, then drop it. Also tell a normal end from Task Manager apart from a crash if Windows allows it, so an app the person ended on purpose does not come back.

Use /superpowers:systematic-debugging: reproduce it with a failing test first. If it is already fixed, say so and only tick it off.

Done when: A test with 100 silent connections still lets a real app join. Ending an app on purpose does not restart it, or the document says why that cannot be known.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick FIX-19 in docs/TASKS.md. Say what you did not test.
```

### FIX-20 · Write Packages' hold list safely

- [ ] **Size S**

```text
Do task FIX-20 of LyfeOS: Write Packages' hold list safely.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/packages/src/pins.rs, apps/packages/README.md

The README says that the hold list does not handle two writers or a cut-off write. The code now writes to a temporary file and renames it. Check what is still true, add a lock if two windows can still lose an entry, and correct the README. Also count wide East Asian letters as two columns in winget/parse.rs:104.

Use /superpowers:systematic-debugging: reproduce it with a failing test first. If it is already fixed, say so and only tick it off.

Done when: Two writers at once keep both entries, a Japanese app name parses right, and the README matches the code.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick FIX-20 in docs/TASKS.md. Say what you did not test.
```

### FIX-21 · Fix shared drawing details

- [ ] **Size S**

```text
Do task FIX-21 of LyfeOS: Fix shared drawing details.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: crates/design-tokens/src/ui/win32.rs

`draw_chip` always draws the focus ring, so a chip looks focused when it is not. There are no shared colours for danger, success and warning, so apps pick their own. Add these to the light, dark and high contrast themes with checked contrast, and use them where apps invented their own. Delete shared parts that nothing uses.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

Done when: Only the focused chip has a ring, the contrast tests cover the new colours, and before and after pictures are in the pull request.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick FIX-21 in docs/TASKS.md. Say what you did not test.
```

### FIX-22 · Remove the copied Clipboard settings

- [ ] **Size S**

```text
Do task FIX-22 of LyfeOS: Remove the copied Clipboard settings.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: crates/clipboard-config, apps/clipboard

`HistoryConfig` in the Clipboard app and the shared clipboard-config crate describe the same settings twice. Keep the shared one, without changing the saved file.

Done when: One definition is left and an old settings file still loads.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick FIX-22 in docs/TASKS.md. Say what you did not test.
```

### FIX-23 · Test the gaming connection on IPv6

- [ ] **Size M**

```text
Do task FIX-23 of LyfeOS: Test the gaming connection on IPv6.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/network/src/gaming

The gaming ping test is IPv4 only. On an IPv6-only line it says nothing useful. Add IPv6 with the same limits on how often it asks, show which one was measured, and handle addresses with a scope ID.

Use /superpowers:systematic-debugging: reproduce it with a failing test first. If it is already fixed, say so and only tick it off.

Done when: IPv4-only, IPv6-only and mixed connections each give a right answer in tests with fakes.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick FIX-23 in docs/TASKS.md. Say what you did not test.
```

### FIX-24 · Make big text files fast in Notepad

- [ ] **Size L**

```text
Do task FIX-24 of LyfeOS: Make big text files fast in Notepad.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/notepad/src/windows/typing.rs:30

Notepad uses Windows' own edit box. It slows down on files of several megabytes and shows only one text colour, while the project has its own highlighter. Measure first with 1, 5, 20 and 100 MB files. Then compare a rich edit control with an own text view, and write down the choice before building. Keep undo, input for Japanese, screen reader support, drag selection and tabs. If it gets big, split it into several pull requests.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.
Research first, with today's sources, and write down address, version and licence of anything you suggest.
Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: A 20 MB file opens in under a second and typing stays smooth on GitHub's Windows, code has colours, and Narrator still reads lines.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick FIX-24 in docs/TASKS.md. Say what you did not test.
```

## 2. Test on GitHub's Windows

No PC of the owner needed. GitHub lends a fresh Windows for each run. It is Windows Server, runs as administrator and has no graphics driver, microphone or speakers. A failed test becomes a fix in the same pull request if it is small, or a new line in part 1.

### TEST-01 · Run every owner test that needs no special hardware

- [ ] **Size L**

```text
Do task TEST-01 of LyfeOS: Run every owner test that needs no special hardware.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: docs/*/OWNER-TEST.md

Each app has a list of steps for the owner. Many need no real hardware. Go app by app, in this order: Launcher, Helper, Control Centre, Screenshot, Notepad, Notes, Calculator, Clock, Calendar, Mail, Media, Widgets, Game Library, Packages, Network, Workspaces, Review, Automation, Recovery, Updates, Archive, Weather, Sketch. Script the steps, keep a picture of each, and fix small bugs. One pull request for each group of about five apps. Leave Explorer, Search and Storage out.

Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: Each test list says per step: worked on GitHub's Windows (with date and link), failed, or needs the real PC. The owner only has the last group left.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick TEST-01 in docs/TASKS.md. Say what you did not test.
```

### TEST-02 · Check the first-day guide's commands

- [ ] **Size S**

```text
Do task TEST-02 of LyfeOS: Check the first-day guide's commands.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: docs/FIRST-DAY.md

No PowerShell line of the guide has run on Windows. Start from a clean machine and run every line that needs no hardware, in order, exactly as written, in Windows PowerShell 5.1.

Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: Every line works as written or is corrected, and the guide says which lines were checked.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick TEST-02 in docs/TASKS.md. Say what you did not test.
```

### TEST-03 · Install, repair, update, go back, uninstall

- [ ] **Size M**

```text
Do task TEST-03 of LyfeOS: Install, repair, update, go back, uninstall.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/setup, apps/updater

Do the whole life of a pack on one machine: install all, install a few, repair a broken file, update while apps are open, kill Setup in the middle of an update, go back a version, try an app without installing, uninstall one, uninstall all. Compare files and registry before and after.

Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: A script does all of it, nothing of LyfeOS is left after the last step except what the person asked to keep, and each surprise is fixed or listed.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick TEST-03 in docs/TASKS.md. Say what you did not test.
```

### TEST-04 · Restart crashed apps through Session

- [ ] **Size S**

```text
Do task TEST-04 of LyfeOS: Restart crashed apps through Session.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: docs/session/OWNER-TEST.md

Crash each app that Session watches and see that it comes back once, that it stops after repeated crashes, and that settings and performance modes reach all open apps.

Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: Results per app are in the Session test list, with fixes.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick TEST-04 in docs/TASKS.md. Say what you did not test.
```

### TEST-05 · See every notification and click it

- [ ] **Size S**

```text
Do task TEST-05 of LyfeOS: See every notification and click it.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/notifications, clock, calendar, helper

Fire each kind of notification with its app open and closed. Check the text, the name and logo beside it, and what a click does.

Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: A picture of each one, and each click opens the right app or is listed under BUILD-02.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick TEST-05 in docs/TASKS.md. Say what you did not test.
```

### TEST-06 · Run Preview as a normal person, not an administrator

- [ ] **Size M**

```text
Do task TEST-06 of LyfeOS: Run Preview as a normal person, not an administrator.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: docs/preview/WINDOWS_SANDBOX.md

Preview reads unknown files in a locked-down process. That was never proven on a normal account. Create a standard user on GitHub's Windows, run the workers as that user, and try to read a file, write one and open a connection from inside. Preview's window needs a graphics driver, so test the workers.

Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: All three attempts fail for each file type under the standard user, and the document links the run.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick TEST-06 in docs/TASKS.md. Say what you did not test.
```

### TEST-07 · Look at every window at 100, 150 and 200 percent, and in high contrast

- [ ] **Size M**

```text
Do task TEST-07 of LyfeOS: Look at every window at 100, 150 and 200 percent, and in high contrast.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: all apps

Use scripts/open-apps.ps1 as the base. Take pictures at three sizes, in light, dark and high contrast. Look at each one yourself for cut text, overlaps, text that cannot be read and missing focus marks. Fix what you find, in the shared parts where possible.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.
Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: A picture set for all apps, and no cut or unreadable text left. High contrast works in every app.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick TEST-07 in docs/TASKS.md. Say what you did not test.
```

### TEST-08 · Measure start time, memory and idle work of every app

- [ ] **Size S**

```text
Do task TEST-08 of LyfeOS: Measure start time, memory and idle work of every app.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: scripts/open-apps.ps1

The script already writes these numbers. Run it five times, take the middle value and the spread, and keep a table in docs/performance. Then fix the worst three. Say clearly that this is a server without a graphics card, not the owner's PC.

Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: A table with five runs per app, the worst three better than before, and a warning in the workflow when an app gets much slower.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick TEST-08 in docs/TASKS.md. Say what you did not test.
```

### TEST-09 · Install a few real apps through Packages

- [ ] **Size S**

```text
Do task TEST-09 of LyfeOS: Install a few real apps through Packages.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/packages, docs/packages/OWNER-TEST.md

Install, update and remove three small free apps through our window with real WinGet. Update all, move the list to a file and back. Then check that each of the GitHub projects in the store still has a Windows file to download.

Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: All steps work, and a store entry without a Windows file is removed or replaced.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick TEST-09 in docs/TASKS.md. Say what you did not test.
```

### TEST-10 · Run JARVIS and Echo with a real model on the processor

- [ ] **Size L**

```text
Do task TEST-10 of LyfeOS: Run JARVIS and Echo with a real model on the processor.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/jarvis-host, apps/desktop-agent

Download LFM 3 1.7B inside the workflow only and keep it out of Git. Start llama.cpp on the processor. Feed recorded or made speech instead of a microphone. Run typed and spoken tasks in English and French on real windows: open an app, type, click a named button, a walkthrough, the card before a message is sent, 'stop', 'undo that'. Do not judge speed.

Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: A table of at least 30 tasks with worked or failed and why. Safety steps never fail: nothing is sent, deleted or bought without a yes.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick TEST-10 in docs/TASKS.md. Say what you did not test.
```

### TEST-11 · Start Dictation on Windows

- [ ] **Size M**

```text
Do task TEST-11 of LyfeOS: Start Dictation on Windows.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/dictation/OWNER-TEST.md

Dictation has never run on Windows. Build it, load its model on the processor, feed a sound file, and check that the words land in Notepad, in a browser field and in a field that refuses typing.

Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: English and French text lands in the right field, a password field is refused, and the test list is updated.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick TEST-11 in docs/TASKS.md. Say what you did not test.
```

### TEST-12 · Run Terminal's first setup

- [ ] **Size S**

```text
Do task TEST-12 of LyfeOS: Run Terminal's first setup.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/terminal, docs/terminal/OWNER-TEST.md

Build the C++ app, run its first setup on a fresh Windows, open a project with split panes in Windows Terminal, and run the agent helper with a harmless command.

Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: Each step works or is fixed, with pictures.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick TEST-12 in docs/TASKS.md. Say what you did not test.
```

### TEST-13 · Build the USB stick image again with today's code

- [ ] **Size M**

```text
Do task TEST-13 of LyfeOS: Build the USB stick image again with today's code.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: docs/setup/USB.md, os/

The stick maker worked once in a virtual machine. Much changed since. If a legal Windows evaluation image can be used in the workflow under its terms, build the image, start it in a virtual machine and install. If not, test every part that does not need Windows media. Never put Windows files in Git or in artifacts.

Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: The new Windows starts, LyfeOS installs at first sign-in, and the rose shows. Or the document says exactly which parts were checked and which were not.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick TEST-13 in docs/TASKS.md. Say what you did not test.
```

### TEST-14 · Test the bug fixes of the second VM round again

- [ ] **Size S**

```text
Do task TEST-14 of LyfeOS: Test the bug fixes of the second VM round again.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: PR 183, PR 186

Print Screen, repair that reopens apps, Archive without a black window, and 'calc' in Launcher were fixed after the owner's last VM test. Check all four again on a build of today's vibe/main.

Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: All four work on GitHub's Windows, with a picture each.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick TEST-14 in docs/TASKS.md. Say what you did not test.
```

## 3. Finish what is half built

These have working code behind them, but a person cannot fully use them yet.

### BUILD-01 · Let a screen reader and Echo read our own windows

- [ ] **Size L**

```text
Do task BUILD-01 of LyfeOS: Let a screen reader and Echo read our own windows.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: crates/design-tokens/src/ui, first Packages and Game Library

Only Explorer has a real UI Automation provider. Other windows draw their own controls, so Narrator gets little and Echo cannot find buttons by name. The walls of Packages and Game Library are one single item. Build the provider once in the shared parts, with name, role, value, state, place and press. Then switch the apps over, one group per pull request: Packages and Game Library first, then Settings and Control Centre, then the rest. JARVIS's pill also needs to say its state aloud.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.
Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: A script walks each window by UI Automation and finds every button by name and presses it. A checklist for Narrator on a real PC is ready.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick BUILD-01 in docs/TASKS.md. Say what you did not test.
```

### BUILD-02 · Make notifications useful everywhere

- [ ] **Size M**

```text
Do task BUILD-02 of LyfeOS: Make notifications useful everywhere.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/notifications, docs/notifications/DESIGN.md

The shared core exists, and Clock, Calendar, Screenshot, Launcher, Settings and JARVIS use it. Click handling (`parse_activation`) is only used in tests. Connect the clicks, so each notification opens the right thing. Then connect Mail (new message, off by default), Updates, Recovery, Automation and Network. Quiet in a game and in Minimal mode. Do not build a second notification centre: Windows keeps that job.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.
Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: A click opens the right item with the app open or closed, five more apps send through the shared core, and nothing shows during a game.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick BUILD-02 in docs/TASKS.md. Say what you did not test.
```

### BUILD-03 · Connect the approved Automation ideas to Windows

- [ ] **Size L**

```text
Do task BUILD-03 of LyfeOS: Connect the approved Automation ideas to Windows.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: docs/automation/IDEAS.md, apps/automation

The owner approved six ideas. All have tested cores with fake adapters only. Connect them in this order, one pull request each: 1) scheduled backups, off by default, with a menu for folders, place, time and how many to keep. 2) Open a project: folder, terminal, window layout and sound output in one go. 3) Warning for low disk space or high temperature. 4) End-of-day summary. 5) Gaming switch: use the gaming state of Session, do not build a second one. 6) JARVIS can propose a recipe and read it aloud, never approve it. Follow the safety rules in the document.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.
Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: Each idea works from the Automation window on GitHub's Windows with a dry run first. A backup with a wrong checksum stops before it deletes anything old.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick BUILD-03 in docs/TASKS.md. Say what you did not test.
```

### BUILD-04 · Save sound presets

- [ ] **Size M**

```text
Do task BUILD-04 of LyfeOS: Save sound presets.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/audio, apps/control-centre

The Audio core has presets per app, a meeting mode and favourite outputs, but no window uses them. Add them to Control Centre: save the volumes now, bring them back, pick a favourite output, and a meeting switch. Show only what changed. Draw it first.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.
Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: A preset survives a restart, an app that is not running is skipped with a note, and an unplugged output does not break it.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick BUILD-04 in docs/TASKS.md. Say what you did not test.
```

### BUILD-05 · Finish Mail

- [ ] **Size L**

```text
Do task BUILD-05 of LyfeOS: Finish Mail.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/mail

Mail reads and sends, but its README lists what is missing. Build in this order, one or two per pull request: saved drafts, forward, Bcc, your name beside your address, delete (to the bin, with undo), other folders, pictures (blocked until you allow them, because they can track you), notifications (with BUILD-02). Company Microsoft 365 needs its own check first. Never log message text or passwords.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

Done when: Each item works against a local test server, a broken connection never loses a draft, and the README list gets shorter.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick BUILD-05 in docs/TASKS.md. Say what you did not test.
```

### BUILD-06 · Put Terminal in the installer

- [ ] **Size M**

```text
Do task BUILD-06 of LyfeOS: Put Terminal in the installer.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/terminal, scripts/build-pack.ps1, apps/setup

Terminal is built and tested as code, but the pack does not hold it. Add the C++ build to the pack script, a component in Setup and its logo. Do TEST-12 first.

Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: A fresh install with Terminal ticked opens it from Launcher, and uninstall removes it and its Windows Terminal scheme.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick BUILD-06 in docs/TASKS.md. Say what you did not test.
```

### BUILD-07 · Put JARVIS, Echo and Dictation in the installer

- [ ] **Size L**

```text
Do task BUILD-07 of LyfeOS: Put JARVIS, Echo and Dictation in the installer.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/jarvis-host, desktop-agent, dictation, vault-mcp, apps/setup

These four need many commands to start today. Add them to the pack as choices, off by default. Models are not in Git or in the pack: show each file with its size, licence and source, and download only after a yes, with a checksum and resume. Keep every GPL voice part in its own process and its own component. Never touch an installed Unsloth. Do TEST-10 and TEST-11 first.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.
Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: On a fresh Windows, a person ticks JARVIS, agrees to the downloads, and it answers a typed question. No command line is needed.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick BUILD-07 in docs/TASKS.md. Say what you did not test.
```

### BUILD-08 · One button that starts the whole voice part

- [ ] **Size M**

```text
Do task BUILD-08 of LyfeOS: One button that starts the whole voice part.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/jarvis-host, apps/desktop-agent

VOICE-CONTROL.md lists this as not built. Today the engine, the model, Echo, the host and the voice start one by one. Make one start and one stop, show which part is still loading, and say plainly which part failed and what to do. No start at sign-in unless the person ticks it.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

Done when: One press brings all parts up in the right order. Killing any part shows its name and a button to start it again.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick BUILD-08 in docs/TASKS.md. Say what you did not test.
```

### BUILD-09 · Answer JARVIS's questions by voice

- [ ] **Size M**

```text
Do task BUILD-09 of LyfeOS: Answer JARVIS's questions by voice.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/jarvis-host, apps/desktop-agent

Without the key, only 'stop' is heard. When JARVIS or Echo asks something, listen for a short answer for a few seconds and show that it listens. Yes to sending, deleting, paying and signing in stays with the mouse, as now.

Done when: Harmless questions can be answered by voice in English and French, silence means no, and tests prove that a spoken yes never sends or deletes.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick BUILD-09 in docs/TASKS.md. Say what you did not test.
```

### BUILD-10 · Change dictation language without a restart

- [ ] **Size S**

```text
Do task BUILD-10 of LyfeOS: Change dictation language without a restart.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/dictation/src/config.rs

The language is fixed at the start. Add a shortcut (in crates/hotkeys, so that it shows on the Shortcuts page) and a tray choice for English and French. Keep one model in memory.

Done when: Switching takes under a second in a test, and the next sentence uses the new language.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick BUILD-10 in docs/TASKS.md. Say what you did not test.
```

### BUILD-11 · Hear better in noise and French

- [ ] **Size L**

```text
Do task BUILD-11 of LyfeOS: Hear better in noise and French.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: docs/JARVIS-VOICE-FRENCH-ACCURACY.md, docs/JARVIS-VOICE-REPORT.md

In the project's own test, whole files gave 9.5% wrong words and the same speech through the full path gave 31%. So the path loses more than the model. Find where: the loudness check drops quiet speech, and pieces are cut. Fix that first and measure again. Then compare stronger speech models that run on a processor or an AMD card without Python. The owner does not want Voxtral, and chose to keep today's speech setting. Only suggest a switch with numbers.

Research first, with today's sources, and write down address, version and licence of anything you suggest.

Done when: The path's error is within 3 points of whole files on the same recordings, in English and French, and the comparison is written down.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick BUILD-11 in docs/TASKS.md. Say what you did not test.
```

### BUILD-12 · Set the wake word properly

- [ ] **Size M**

```text
Do task BUILD-12 of LyfeOS: Set the wake word properly.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: docs/JARVIS-VOICE-WINDOWS.md

The level at which 'JARVIS' counts as heard was never set with real recordings. Build a small tool: the person says the word ten times and talks normally for two minutes, all kept on the PC. It then picks the level and shows how often it would have been wrong.

Done when: The tool works with recorded files, stores no sound without a yes, and explains its result in one sentence.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick BUILD-12 in docs/TASKS.md. Say what you did not test.
```

### BUILD-13 · Give the JARVIS pill its missing states

- [ ] **Size S**

```text
Do task BUILD-13 of LyfeOS: Give the JARVIS pill its missing states.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/jarvis-pill, docs/jarvis/WAKE-PILL.md

The pill does not show when Full Access is on, and does not tell a screen reader what changed. Add both. Full Access must always be visible while it is on.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

Done when: Each state has a picture and a spoken name, and no state hides Full Access.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick BUILD-13 in docs/TASKS.md. Say what you did not test.
```

### BUILD-14 · Connect JARVIS to more of our apps

- [ ] **Size M**

```text
Do task BUILD-14 of LyfeOS: Connect JARVIS to more of our apps.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/jarvis-host

JARVIS's ports for Search, Explorer and Monitor say unavailable. The owner works on Search and Explorer and has Monitor, so do not change those apps. Prepare the JARVIS side only: read-only, with the interfaces that are written down (LYFE-STORAGE-FEED 1, Search's documented door), behind a check that the app is there. Then add the ones that are free now: Mail (count and senders, no text unless asked), Packages (find an app), Workspaces (bring back a layout), Recovery (last snapshot).

Done when: Each new command works in English and French, is on the instant command list, and says clearly when an app is missing.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick BUILD-14 in docs/TASKS.md. Say what you did not test.
```

### BUILD-15 · Let Echo understand 'this button'

- [ ] **Size M**

```text
Do task BUILD-15 of LyfeOS: Let Echo understand 'this button'.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/desktop-agent, docs/desktop-agent/VOICE-CONTROL.md

'What does this button do?' does not work, because the pointer's place is only sent now and then. Read the place at the moment the talk key goes down. Name the control under it. Use it for explain, circle and click.

Done when: 'What does this do', 'click this' and the French forms work on named controls, and a control without a name gets an honest answer.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick BUILD-15 in docs/TASKS.md. Say what you did not test.
```

### BUILD-16 · Finish the Tern agent panel

- [ ] **Size M**

```text
Do task BUILD-16 of LyfeOS: Finish the Tern agent panel.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/tern-agents, docs/workspaces

The owner approved the ideas from the Tern research. Built: panel, pets, resume. Left: more animations for the pets (references: heylyfe/moreclawdt3 and heylyfe/mistral-t3, check their licences first), restore the text of a Windows Terminal session, send a selected text to an agent, let an idle agent sleep, and a list of open pull requests. Read docs/workspaces and the panel's README first.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

Done when: Each part has a test with a fake agent and a picture, and works with reduced motion.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick BUILD-16 in docs/TASKS.md. Say what you did not test.
```

### BUILD-17 · Add more layouts to Terminal

- [ ] **Size S**

```text
Do task BUILD-17 of LyfeOS: Add more layouts to Terminal.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/terminal/src/launch.cpp:476

Split layouts only work in Windows Terminal. WezTerm and Alacritty are offered, but open one pane. Add split panes for WezTerm through its own command line. Alacritty has none, so say that instead of failing quietly.

Done when: A layout with three panes opens in WezTerm, and Alacritty shows a clear note.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick BUILD-17 in docs/TASKS.md. Say what you did not test.
```

### BUILD-18 · Give Echo a stable engine check

- [ ] **Size S**

```text
Do task BUILD-18 of LyfeOS: Give Echo a stable engine check.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/desktop-agent/src/engine.rs

Two engines can want port 8080, and the version of Strata is a guess. Ask each engine who it is before using it, let the person set the port, and show 'unknown version' instead of a guess.

Done when: With llama.cpp on 8080 and Strata wanted, the menu says what is wrong and how to fix it.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick BUILD-18 in docs/TASKS.md. Say what you did not test.
```

### BUILD-19 · Let Recovery bring back more

- [ ] **Size M**

```text
Do task BUILD-19 of LyfeOS: Let Recovery bring back more.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/recovery, docs/recovery/DESIGN.md

Read the design, then list what a person expects back after a bad day and what is missing. Likely: widgets, shortcuts, window layouts, sound presets, mail accounts without passwords. Add the safe ones to the snapshot. Say on screen what is never saved.

Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: A snapshot from one Windows brings those settings back on a second one, and a broken snapshot changes nothing.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick BUILD-19 in docs/TASKS.md. Say what you did not test.
```

### BUILD-20 · Keep more in Clipboard and Preview on a PC without a graphics driver

- [ ] **Size L**

```text
Do task BUILD-20 of LyfeOS: Keep more in Clipboard and Preview on a PC without a graphics driver.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/clipboard, apps/preview

Both windows need OpenGL 2. On a fresh Windows before the graphics driver, or in most virtual machines, they only show a message. All other apps draw with plain Windows. Decide with P0-01: move both windows to the shared Win32 parts, or add software drawing. Do Clipboard first, because it is the everyday one. Keep the safety of Preview's workers.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.
Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: Both open on GitHub's Windows, look like the other apps and start at least as fast as before.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick BUILD-20 in docs/TASKS.md. Say what you did not test.
```

## 4. Roadmap work by phase

From ROADMAP.md, checked against the code on vibe/main. Only what is still missing.

### P0-01 · Decide and record the interface toolkit

- [ ] **Size S**

```text
Do task P0-01 of LyfeOS: Decide and record the interface toolkit.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: docs/design/UI-FRAMEWORK-EVALUATION.md, docs/wiki/decisions

The documents still say that no toolkit is chosen. In fact almost every app uses the shared Win32 parts in crates/design-tokens, Clipboard and Preview use egui, and Terminal is C++. Measure those three on GitHub's Windows for start, memory and idle work. Write one decision record that says what new apps must use and what happens to the exceptions. Do not rewrite apps in this task.

Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: A numbered decision with numbers, linked from the wiki index and ROADMAP.md, and the open question is gone.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P0-01 in docs/TASKS.md. Say what you did not test.
```

### P0-02 · Make one parts list and notice file for everything

- [ ] **Size M**

```text
Do task P0-02 of LyfeOS: Make one parts list and notice file for everything.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: docs/THIRD_PARTY.md, apps/*/SBOM.md

Some apps have a parts list, many do not, and nothing checks them. Make a script that builds one list for the whole pack from the lock files, with version, address and licence, plus the notices that must be shipped. Add the C++ and Luau parts by hand. Put the result in the pack and behind an 'Open source' line in Settings. Fail the check when a part is new or its licence is not on the allowed list. Choosing LyfeOS's own licence is parked: do not touch it.

Done when: The pack holds the list and the notices, and a new unlisted part makes the check fail.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P0-02 in docs/TASKS.md. Say what you did not test.
```

### P0-03 · Check keyboard use in every app

- [ ] **Size M**

```text
Do task P0-03 of LyfeOS: Check keyboard use in every app.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: all apps, docs/design/ui-guidelines.md

Go through each window without a mouse: Tab order, arrows in lists, Enter, Escape, visible focus, and back to where you were after a box closes. Fix it in the shared parts where possible.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.
Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: A script does the main job of each app by keyboard only, and the guidelines list the shared keys.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P0-03 in docs/TASKS.md. Say what you did not test.
```

### P0-04 · Make reduced motion and high contrast work everywhere

- [ ] **Size S**

```text
Do task P0-04 of LyfeOS: Make reduced motion and high contrast work everywhere.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: crates/design-tokens

Find every animation (startup art, pets, widgets, fades) and check that it stops with Windows' animation setting. Check that a change of high contrast reaches open windows at once.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

Done when: A test per app for both, and no moving thing left with animations off.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P0-04 in docs/TASKS.md. Say what you did not test.
```

### P1-01 · Prepare for Monitor

- [ ] **Size S**

```text
Do task P1-01 of LyfeOS: Prepare for Monitor.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: docs, apps/session, apps/widgets, apps/jarvis-host

Monitor (Argus) lives on the owner's PC and is AGPL. Do not rebuild it or copy its code. Write down the small read-only door that other apps need: latest CPU, graphics, memory, temperature and disk values, with their age, at 1, 2, 3 or 5 seconds. Build a fake that speaks it, and let a widget and JARVIS read it. The real app is PC-15.

Done when: The interface is a short document with a version number, the fake passes its tests, and a missing Monitor never slows an app.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P1-01 in docs/TASKS.md. Say what you did not test.
```

### P1-02 · Make Settings show who changed what

- [ ] **Size M**

```text
Do task P1-02 of LyfeOS: Make Settings show who changed what.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/settings

ROADMAP asks Settings to show the real result of a change, also when something else changed it. Check all Windows settings pages: read the value again after writing, notice changes from outside while the page is open, show 'managed by your organisation' when a policy blocks it, and list the last changes with undo.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

Done when: Each setting has a test for write, read back, outside change and undo. A blocked one says so.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P1-02 in docs/TASKS.md. Say what you did not test.
```

### P2-01 · Update one app at a time in Packages

- [ ] **Size S**

```text
Do task P2-01 of LyfeOS: Update one app at a time in Packages.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/packages/app

My PC has Update all, install and uninstall, but no button to update a single app. Add it, with the old and new version, and 'skip this version'. Use WinGet's own window as the others do.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.
Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: One app updates alone, a skipped version is not offered again, and Update all respects it.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P2-01 in docs/TASKS.md. Say what you did not test.
```

### P2-02 · Add Microsoft Store apps to Packages

- [ ] **Size M**

```text
Do task P2-02 of LyfeOS: Add Microsoft Store apps to Packages.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: docs/packages/SPEC.md

WinGet can list and install many Store apps through its msstore source. Check today's limits and terms first. Show clearly that an app comes from the Store, and open its Store page when WinGet cannot install it. Paid apps only open the Store.

Research first, with today's sources, and write down address, version and licence of anything you suggest.
Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: Free Store apps can be found and installed, and each entry shows its source.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P2-02 in docs/TASKS.md. Say what you did not test.
```

### P2-03 · Show what an install will do

- [ ] **Size M**

```text
Do task P2-03 of LyfeOS: Show what an install will do.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/packages, docs/packages/SPEC.md

The spec asks for publisher, source, version, needed parts and rights before an install. Show what WinGet knows: publisher, licence, download address, checksum present or not, needs administrator, needed parts. Say 'not known' where it is not known. Explain a failed install in a plain sentence with one next step.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

Done when: The page of an app shows these lines, and the ten most common WinGet errors have a plain text.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P2-03 in docs/TASKS.md. Say what you did not test.
```

### P2-04 · Preview files straight from Explorer

- [ ] **Size M**

```text
Do task P2-04 of LyfeOS: Preview files straight from Explorer.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: docs/preview/EXPLORER_IPC.md, apps/preview

Explorer belongs to the owner, so build only Preview's side of the written interface: a per-user pipe that takes a path and a window, opens fast, closes on Space or Escape, and never blocks the caller. Ship a tiny test program that plays Explorer. Also read UTF-16 and older Windows text files, which Preview refuses today.

Done when: The test program opens and closes 100 previews without a leak, a hostile client gets nothing, and three old text encodings show right.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P2-04 in docs/TASKS.md. Say what you did not test.
```

### P2-05 · Pack zips on all processor cores

- [ ] **Size M**

```text
Do task P2-05 of LyfeOS: Pack zips on all processor cores.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/archive

Large zips use one core. Compress files in parallel, keep the order and the result readable by Windows and 7-Zip, and leave two cores free. Skip it in a game. Also handle sparse files and PAX names in tar, which are skipped today with a note.

Done when: A folder of 2 GB packs at least three times faster on four cores, output opens elsewhere, and cancel leaves no half file.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P2-05 in docs/TASKS.md. Say what you did not test.
```

### P2-06 · Add better window moves to Workspaces

- [ ] **Size M**

```text
Do task P2-06 of LyfeOS: Add better window moves to Workspaces.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: docs/workspaces/RESEARCH.md

Build the three next candidates in that document: a shortcut that moves the window to the next zone, a choice to place new windows in their zone (off by default, off in games, no injection), and layouts per virtual desktop with documented calls only. Also handle mirrored screens (apps/workspaces/src/windows.rs:277). Shortcuts go in crates/hotkeys.

Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: Each works on GitHub's Windows with real windows, costs nothing when off, and a window is never lost off screen.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P2-06 in docs/TASKS.md. Say what you did not test.
```

### P2-07 · Improve Sketch, phase B

- [ ] **Size L**

```text
Do task P2-07 of LyfeOS: Improve Sketch, phase B.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/sketch/ROADMAP-SKETCH.md

Phase A is built. Phase B in that file: a reference picture panel, perspective rulers, a brush editor, texture and smudge, layer masks, filters, text, Wintab pens, PSD import and 16-bit colour. One item per pull request, in that order. Read files from strangers safely. Real pen feel needs the owner's PC.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

Done when: Each item has tests, can be undone, and is saved in the project file. Old files still open.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P2-07 in docs/TASKS.md. Say what you did not test.
```

### P2-08 · Improve Sketch, phases C and D

- [ ] **Size L**

```text
Do task P2-08 of LyfeOS: Improve Sketch, phases C and D.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/sketch/ROADMAP-SKETCH.md

Only after phase B. C: animation timeline, pixel art tools, colour harmony picker, gradient map, shapes that straighten themselves, time-lapse. D: drawing on the graphics card, voice commands, links with Clipboard and Preview, and Open with Sketch. Measure before you start the graphics card part.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.
Research first, with today's sources, and write down address, version and licence of anything you suggest.

Done when: As for phase B, and the graphics card part is only kept if it is clearly faster and falls back without a driver.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P2-08 in docs/TASKS.md. Say what you did not test.
```

### P2-09 · Finish the small gaps in Media and Widgets

- [ ] **Size M**

```text
Do task P2-09 of LyfeOS: Finish the small gaps in Media and Widgets.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/media, apps/widgets

Two small things: Media opens AVIF pictures with a safe decoder, and Widgets gets a 'now playing' one that reads Windows' own media controls with play, pause and next.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

Done when: Each works with a test and a picture, and the widget costs nothing while no sound plays.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P2-09 in docs/TASKS.md. Say what you did not test.
```

### P3-01 · Finish Review

- [ ] **Size S**

```text
Do task P3-01 of LyfeOS: Finish Review.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/review

Two gaps: a comment over several lines gets the wrong colours after its first line (windows.rs:1121), and you can only comment on one line. Add a range by Shift and arrows or by dragging, and give it to the agent with the text around it.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

Done when: Comments over many lines are coloured right in five languages, and a range note reaches the agent whole.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P3-01 in docs/TASKS.md. Say what you did not test.
```

### P3-02 · Make macros harder to break

- [ ] **Size M**

```text
Do task P3-02 of LyfeOS: Make macros harder to break.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/automation

A recorded click misses when the window was moved or resized. Save the name of the control with the click, look for it first, and stop with a clear message when it is gone. Never record in password fields, and show that recording paused there.

Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: A macro still works after the window is moved, resized and at another scale. A password never lands in a macro file.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P3-02 in docs/TASKS.md. Say what you did not test.
```

### P3-03 · Show network history

- [ ] **Size M**

```text
Do task P3-03 of LyfeOS: Show network history.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: docs/network/HISTORY.md

PR 76 had an opt-in health history and was replaced by another one. Check what of it is still missing in the Network window: a small history of drops and slow moments, kept on the PC, off by default. Do not merge PR 76.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

Done when: The person can see when the line was bad last week, delete it with one button, and it costs nothing when off.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P3-03 in docs/TASKS.md. Say what you did not test.
```

### P3-04 · Clean up what is left of Sandbox

- [ ] **Size S**

```text
Do task P3-04 of LyfeOS: Clean up what is left of Sandbox.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/sandbox, docs/sandbox, ROADMAP.md

The owner dropped the Sandbox window and running unknown programs. The Tern agent panel took its place. The documents still describe Sandbox as if it will be built. List what the panel uses from apps/sandbox. Mark the rest as dropped, and propose what to delete. Delete no code without the owner's yes.

Done when: No document says that Sandbox is coming, and the pull request has a short list of code that could go.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P3-04 in docs/TASKS.md. Say what you did not test.
```

### P4-01 · Get updates from GitHub Releases

- [ ] **Size L**

```text
Do task P4-01 of LyfeOS: Get updates from GitHub Releases.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/updater, apps/setup/src/releases.rs

The updater checks signatures, swaps safely and goes back, but its only source is a local pack folder. Add a source that reads this repository's published releases: check only when asked or once a day if ticked, download with resume, check signature and version, never accept an older one. A 'test versions' switch, off by default. Never during a game. Send nothing about the person.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

Done when: With a fake server: a normal update, a cut connection, a wrong signature, an older version and a full disk all end safely. Nothing is published in this task.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P4-01 in docs/TASKS.md. Say what you did not test.
```

### P4-02 · Connect the Resource Engine

- [ ] **Size L**

```text
Do task P4-02 of LyfeOS: Connect the Resource Engine.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/resource-engine, docs/resource-engine/DESIGN.md

It decides well in tests, but most Windows sensors are missing and only JARVIS uses it. Add sensors for memory pressure, processor and graphics load with documented calls. Then let Launcher's indexing, Widgets, Mail checks and Backgrounds ask it before background work. It must never touch other programs, free memory by force or promise more FPS.

Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: Under fake pressure our own background work pauses and comes back. The sensors together use under 0.1% processor time on GitHub's Windows.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P4-02 in docs/TASKS.md. Say what you did not test.
```

### P4-03 · Show memory before and after

- [ ] **Size S**

```text
Do task P4-03 of LyfeOS: Show memory before and after.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/settings or apps/control-centre

The owner's wish for a lighter Windows has no view that shows the result. Add a small one: processes, memory in use and startup apps, now and at a saved moment. Show the numbers as they are, with 'no real difference' when it is small.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

Done when: Two saved moments can be compared, and the text never claims more than the numbers.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P4-03 in docs/TASKS.md. Say what you did not test.
```

### P4-04 · Tidy the test and build system

- [ ] **Size M**

```text
Do task P4-04 of LyfeOS: Tidy the test and build system.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: .github/workflows, deny.toml, docs/TEST-REPORT.md

The repository is public, so Actions runs are free and work again. Old notes still say that they are paused. Correct them. Then: check that each crate is in the list of rust.yml, pin all actions, make the slowest job faster, and see if the exception for RUSTSEC-2026-0620 in deny.toml can go.

Done when: All crates are checked on Windows in each pull request that touches them, a full run on vibe/main is green, and TEST-REPORT.md is true.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P4-04 in docs/TASKS.md. Say what you did not test.
```

### P5-01 · Give Setup a real window

- [ ] **Size L**

```text
Do task P5-01 of LyfeOS: Give Setup a real window.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/setup, docs/setup/DESIGN.md

Setup runs in a console. The design keeps a window for later. Build it with the shared parts: startup art, a few questions, a list of apps with pictures and sizes, what will change, progress, done. Keep the console for scripts and as the fallback. All of it goes through the same plan, journal and undo as now. Draw it first and show the owner.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.
Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: Install, change, repair, try and uninstall all work in the window, by keyboard too, and the old commands still work.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P5-01 in docs/TASKS.md. Say what you did not test.
```

### P5-02 · Fix taskbar pins and icons

- [ ] **Size S**

```text
Do task P5-02 of LyfeOS: Fix taskbar pins and icons.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/setup, crates/design-tokens/src/ui/logo.rs:33

A pinned app points at the file of one version, so the pin breaks after an update. Set the window's app ID and relaunch command to the stable launch.exe. Also add logos above 128 pixels for large screens.

Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

Done when: A pin still works after two updates, shows the right logo, and windows group under it.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P5-02 in docs/TASKS.md. Say what you did not test.
```

### P5-03 · Bring the documents up to date

- [ ] **Size M**

```text
Do task P5-03 of LyfeOS: Bring the documents up to date.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: ROADMAP.md, docs, docs/wiki

Known wrong lines: ROADMAP's status table says that Mail lacks Hotmail and replying, its app table has a broken row for the Agent panel, and its Sandbox part describes something that was dropped. Many rows say 'never run on Windows', but most apps ran on a Windows Server VM and on GitHub's Windows on 2026-12-24. Decision 0008 says that Mail cannot send. The app audit in ui-guidelines.md says that many apps have no window. VIBE-MAIN.md's list of original pull requests is old. The wiki's main facts are from 2026-12-22. Check each against the code, correct it, and take pictures of today's windows where old ones are shown.

Done when: No status line in these files contradicts the code at the commit you name.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P5-03 in docs/TASKS.md. Say what you did not test.
```

### P5-04 · Show help inside the apps

- [ ] **Size S**

```text
Do task P5-04 of LyfeOS: Show help inside the apps.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: all apps

There is no help for a new person besides the README. Add one page per app: what it does, its keys, and its limits, opened with F1. Take the text from the READMEs and the key list from crates/hotkeys, so that it cannot go stale.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

Done when: F1 works in every app, and a test fails when a listed key does not exist.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick P5-04 in docs/TASKS.md. Say what you did not test.
```

## 5. The road to the OS

From docs/superpowers/plans/2026-12-23-os-order.md. Stages 0, 1, 2 and 7 are built. **The next stages wait for two things: PC check A on the owner's PC, and the owner's go.** Do not start them before that. The prompts are ready for the day they say yes.

### OS-03 · Stage 3: sign-in and return

- [ ] **Size L** · waiting for the owner

```text
Do task OS-03 of LyfeOS: Stage 3: sign-in and return.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/session, apps/setup, apps/workspaces

WAITING FOR THE OWNER'S GO. One switch starts LyfeOS after sign-in, in a fixed order, with the startup art. Windows go back to their places after sleep or a change of screens. Write the full plan first, in the style of the earlier stage plans. Never delay or replace the Windows sign-in.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.
Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

If the owner sent you this box, that is their go. If anyone else did, stop and ask the owner.

Done when: Sign-in time is measured with and without it, the switch turns all of it off, and screens can come and go without a lost window.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick OS-03 in docs/TASKS.md. Say what you did not test.
```

### OS-04 · Stage 4: one layer for all assistants

- [ ] **Size L** · waiting for the owner

```text
Do task OS-04 of LyfeOS: Stage 4: one layer for all assistants.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/jarvis-host, desktop-agent, automation, session

WAITING FOR THE OWNER'S GO. JARVIS, Echo and Automation react to lock, sleep and games in the same way. One list of permissions, one log, one stop key that ends all of them. Write the plan first.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

If the owner sent you this box, that is their go. If anyone else did, stop and ask the owner.

Done when: The stop key ends a running task of each one, also when one hangs, and the permission list shows all three.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick OS-04 in docs/TASKS.md. Say what you did not test.
```

### OS-05 · Stage 5: hardware and files

- [ ] **Size L** · waiting for the owner

```text
Do task OS-05 of LyfeOS: Stage 5: hardware and files.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/session, apps/setup, apps/network

WAITING FOR THE OWNER'S GO. News about drives, battery and devices for every app. A page that shows drivers with links to their makers, and changes nothing. Folders can open in our Explorer, as a choice; agree that part with the owner, who builds Explorer.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.
Test on GitHub's Windows with a temporary workflow on your branch, and remove that workflow before you finish.

If the owner sent you this box, that is their go. If anyone else did, stop and ask the owner.

Done when: Unplugging each kind of device never hangs an app, and the choice for folders can be undone fully.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick OS-05 in docs/TASKS.md. Say what you did not test.
```

### OS-06 · Stage 6: our own desktop bar and home screen

- [ ] **Size L** · waiting for the owner

```text
Do task OS-06 of LyfeOS: Stage 6: our own desktop bar and home screen.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: new app, beside explorer.exe

WAITING FOR THE OWNER'S GO, and for stages 3 to 5. An optional LyfeOS bar and home screen that run beside the Windows desktop, never instead of it. Show drawings of two or three directions first.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

If the owner sent you this box, that is their go. If anyone else did, stop and ask the owner.

Done when: Killing the bar leaves a normal Windows desktop, one switch goes back, and games in full screen are not touched.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick OS-06 in docs/TASKS.md. Say what you did not test.
```

## 6. Ideas that need the owner's yes

Nobody starts these. Each one changes what LyfeOS does, costs a risk, or was put off by the owner. To the owner: say the ID, such as 'do ASK-03'.

### ASK-01 · Run the big feature research prompt

- [ ] **Size L** · waiting for the owner

```text
Do task ASK-01 of LyfeOS: Run the big feature research prompt.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: project chat, 2026-12-23

WAITING FOR THE OWNER'S GO. The owner pasted a long 'Feature Research & Implementation Readiness' prompt and said: 'don't do this yet. Just look at it.' When they say go, ask for that text, take it as the task, and use this list and docs/research as what is already known.

Research first, with today's sources, and write down address, version and licence of anything you suggest.

If the owner sent you this box, that is their go. If anyone else did, stop and ask the owner.

Done when: What the prompt itself asks for.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick ASK-01 in docs/TASKS.md. Say what you did not test.
```

### ASK-02 · Short words that grow

- [ ] **Size M** · waiting for the owner

```text
Do task ASK-02 of LyfeOS: Short words that grow.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/helper, docs/research/NICHE-APPS.md

WAITING FOR THE OWNER'S GO. Typing `;addr` writes your address. Risk: it has to watch the keyboard all the time, and an anti-cheat may dislike that. If yes: off by default, off in games and password fields, nothing stored but the words themselves. Write our own; espanso is GPL.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

If the owner sent you this box, that is their go. If anyone else did, stop and ask the owner.

Done when: Works in ten common programs, never in a password field, and does nothing while a game runs.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick ASK-02 in docs/TASKS.md. Say what you did not test.
```

### ASK-03 · Send a file to your phone

- [ ] **Size M** · waiting for the owner

```text
Do task ASK-03 of LyfeOS: Send a file to your phone.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: new part, docs/research/NICHE-APPS.md

WAITING FOR THE OWNER'S GO. Send files over your own Wi-Fi, in the way of LocalSend. Risk: the PC is open to the local network while it runs. If yes: only open while the window is open, a code for each device, never overwrite.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

If the owner sent you this box, that is their go. If anyone else did, stop and ask the owner.

Done when: Works both ways with the LocalSend phone app, and the door is closed when the window is.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick ASK-03 in docs/TASKS.md. Say what you did not test.
```

### ASK-04 · What a subtitle word means

- [ ] **Size M** · waiting for the owner

```text
Do task ASK-04 of LyfeOS: What a subtitle word means.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/media

WAITING FOR THE OWNER'S GO. Click a word in a subtitle, see its meaning, and add it to a flashcard. Catch: it needs an offline dictionary with a licence that fits. Find that first and report.

Research first, with today's sources, and write down address, version and licence of anything you suggest.

If the owner sent you this box, that is their go. If anyone else did, stop and ask the owner.

Done when: A word shows its meaning without internet, and the dictionary's source and terms are recorded.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick ASK-04 in docs/TASKS.md. Say what you did not test.
```

### ASK-05 · An optional dock

- [ ] **Size M** · waiting for the owner

```text
Do task ASK-05 of LyfeOS: An optional dock.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/launcher or a new part

WAITING FOR THE OWNER'S GO. ROADMAP names an optional dock: a bar with favourite apps along an edge. It was offered on 2026-12-24 and not answered. It may fit better in stage 6 of the OS plan. Draw it first.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

If the owner sent you this box, that is their go. If anyone else did, stop and ask the owner.

Done when: Hides in full screen, uses no processor time when idle, and Windows' taskbar stays as it is.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick ASK-05 in docs/TASKS.md. Say what you did not test.
```

### ASK-06 · French in every app

- [ ] **Size L** · waiting for the owner

```text
Do task ASK-06 of LyfeOS: French in every app.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: crates/design-tokens, all apps

WAITING FOR THE OWNER'S GO. JARVIS and Echo know French, the windows do not. It costs a text file per app, and each new text must be written twice from then on. If yes, start with Setup, Settings and Launcher.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

If the owner sent you this box, that is their go. If anyone else did, stop and ask the owner.

Done when: A switch changes language without a restart, no text is cut, and a test fails when a text has no French.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick ASK-06 in docs/TASKS.md. Say what you did not test.
```

### ASK-07 · The rest of the first list of app ideas

- [ ] **Size M** · waiting for the owner

```text
Do task ASK-07 of LyfeOS: The rest of the first list of app ideas.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: docs/daily, project chat

WAITING FOR THE OWNER'S GO. Of the 40 app ideas, 18 were chosen and built (1 to 6, 10, 13 to 19, 22, 23, 24 and 37). The others were never approved. When the owner picks numbers, check first which ones were built since then in another form.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

If the owner sent you this box, that is their go. If anyone else did, stop and ask the owner.

Done when: Only the picked ones are built, each in its own pull request.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick ASK-07 in docs/TASKS.md. Say what you did not test.
```

### ASK-08 · Small ideas from other open source apps

- [ ] **Size M** · waiting for the owner

```text
Do task ASK-08 of LyfeOS: Small ideas from other open source apps.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: docs/research/NICHE-APPS.md

WAITING FOR THE OWNER'S PICK. Launcher: a pie menu around the mouse, letters on every button. Control Centre: a short eye break. Media: cut a video without saving it again, small pictures while you drag, quiet sounds, music that pauses by itself. Notepad: a map of the text, focus on one line. Terminal: commands you can fill in. Automation: rules that sort files, with a dry run. Screenshot: circle something to search it, asking each time because it sends the picture out. Copy ideas, not GPL code.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

If the owner sent you this box, that is their go. If anyone else did, stop and ask the owner.

Done when: The picked ones work and the document marks them as built.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick ASK-08 in docs/TASKS.md. Say what you did not test.
```

### ASK-09 · More from the voice assistant ideas

- [ ] **Size M** · waiting for the owner

```text
Do task ASK-09 of LyfeOS: More from the voice assistant ideas.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/jarvis-host, apps/desktop-agent

WAITING FOR THE OWNER'S PICK. Offered on 2026-12-24 and not chosen: read a page aloud, summarise a video, a health check that marks each voice part PASS or FIX, and drawing a diagram on screen. The health check would help BUILD-08 most.

If the owner sent you this box, that is their go. If anyone else did, stop and ask the owner.

Done when: The picked ones work in English and French with the local model.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick ASK-09 in docs/TASKS.md. Say what you did not test.
```

### ASK-10 · Scoop as a third source in Packages

- [ ] **Size M** · waiting for the owner

```text
Do task ASK-10 of LyfeOS: Scoop as a third source in Packages.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: docs/packages/SPEC.md

WAITING FOR THE OWNER'S GO. Scoop has more tools for coding. It runs scripts from its lists, so the spec wants a safety check first. Do only that check and report, before any code.

Research first, with today's sources, and write down address, version and licence of anything you suggest.

If the owner sent you this box, that is their go. If anyone else did, stop and ask the owner.

Done when: A one-page answer: safe enough or not, and what we would show the person.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick ASK-10 in docs/TASKS.md. Say what you did not test.
```

### ASK-11 · A second hidden desktop for agents

- [ ] **Size L** · waiting for the owner

```text
Do task ASK-11 of LyfeOS: A second hidden desktop for agents.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/desktop-agent, apps/workspaces

WAITING FOR THE OWNER'S GO. Let an agent work on a desktop you do not see, so that it does not take your mouse. A hidden desktop is not a wall: the agent still has your rights, and some programs refuse to run there. Start with a small trial and a list of what works.

Research first, with today's sources, and write down address, version and licence of anything you suggest.

If the owner sent you this box, that is their go. If anyone else did, stop and ask the owner.

Done when: The trial shows five common apps with worked or failed, and no input reaches the visible desktop.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick ASK-11 in docs/TASKS.md. Say what you did not test.
```

### ASK-12 · Projects that open more

- [ ] **Size S** · waiting for the owner

```text
Do task ASK-12 of LyfeOS: Projects that open more.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/workspaces, apps/automation

WAITING FOR THE OWNER'S GO. After BUILD-03: keep a project's settings in a file in its folder, open a project at a set time, a sound volume per project, and a focus timer.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

If the owner sent you this box, that is their go. If anyone else did, stop and ask the owner.

Done when: The picked ones work, and a project file from a stranger can never start a program without asking.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick ASK-12 in docs/TASKS.md. Say what you did not test.
```

### ASK-13 · Get more games from Game Library

- [ ] **Size M** · waiting for the owner

```text
Do task ASK-13 of LyfeOS: Get more games from Game Library.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/game-library

WAITING FOR THE OWNER'S GO. Game Library shows installed games only. A page with free games and store links was left out on purpose. Also open: play time from launchers other than Steam, and a better guess of a game's program (find.rs:343).

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.
Research first, with today's sources, and write down address, version and licence of anything you suggest.

If the owner sent you this box, that is their go. If anyone else did, stop and ask the owner.

Done when: Only official store links, no prices without a date, and no account is needed.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick ASK-13 in docs/TASKS.md. Say what you did not test.
```

### ASK-14 · Echo sees the screen with a local model

- [ ] **Size L** · waiting for the owner

```text
Do task ASK-14 of LyfeOS: Echo sees the screen with a local model.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/desktop-agent

WAITING FOR THE OWNER'S GO. Echo reads names, so it is blind in programs without them. A small local picture model could help. It costs graphics memory next to the main model. LFM as a judge of the screen was tried and dropped, so do not try that again. Research first: models that run on AMD without Python, their size and their licence.

Research first, with today's sources, and write down address, version and licence of anything you suggest.

If the owner sent you this box, that is their go. If anyone else did, stop and ask the owner.

Done when: A short comparison with a pick, or a clear no.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick ASK-14 in docs/TASKS.md. Say what you did not test.
```

### ASK-15 · Clean up branches and old pull requests

- [ ] **Size M** · waiting for the owner

```text
Do task ASK-15 of LyfeOS: Clean up branches and old pull requests.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: GitHub

WAITING FOR THE OWNER'S YES before anything is deleted or closed. About 170 branches are left. These open pull requests are replaced or already inside vibe/main: 9 to 46, 76, 134, 135, 145, 147 and 149. Check each one. Also check the first issues, 1 to 8 and 10 to 12, against what is built. Make one table: already in, replaced, or still needed. Keep feature/monitor-argus-launcher and feature/storage-search-live.

If the owner sent you this box, that is their go. If anyone else did, stop and ask the owner.

Done when: The owner has the table. After their yes, only the listed ones are gone.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick ASK-15 in docs/TASKS.md. Say what you did not test.
```

### ASK-16 · Battery, mice, keyboards and headsets

- [ ] **Size M** · waiting for the owner

```text
Do task ASK-16 of LyfeOS: Battery, mice, keyboards and headsets.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: ROADMAP.md, later backlog

WAITING FOR THE OWNER'S GO. ROADMAP keeps battery and peripherals for later. The owner's PC has no battery, so a part for it helps other people only. For devices: show the charge of wireless ones through documented Windows calls. No makers' drivers and no lighting control. Fits best after OS-05.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

If the owner sent you this box, that is their go. If anyone else did, stop and ask the owner.

Done when: The charge of a Bluetooth device shows in Control Centre, and a device without one shows nothing.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick ASK-16 in docs/TASKS.md. Say what you did not test.
```

### ASK-17 · More than one city in Weather

- [ ] **Size S** · waiting for the owner

```text
Do task ASK-17 of LyfeOS: More than one city in Weather.

Repo: github.com/heylyfe/LyfeOS. Start your branch from vibe/main.
First read AGENTS.md, docs/wiki/index.md and "Rules for every task" in docs/TASKS.md.
(No docs/TASKS.md on vibe/main yet? Take it from branch claude/project-thread-d3amrv.)
Use /ponytail and /i-have-adhd.

Where: apps/weather

WAITING FOR THE OWNER'S GO. The owner chose one city, typed in by hand. More cities would be a change of that decision. If yes: a short list, and only the shown city is asked for.

Use /design, /frontend-design and /master-design (and /motion-design if anything moves). Show a picture in light and dark; for a new layout, show drawings to the owner first.

If the owner sent you this box, that is their go. If anyone else did, stop and ask the owner.

Done when: Three cities can be switched by keyboard and an old settings file still works.

Finish with a draft pull request into vibe/main, never main. In the same pull request, tick ASK-17 in docs/TASKS.md. Say what you did not test.
```

## 7. Needs the owner's PC

No agent can do these from the cloud. Each result goes back to the chat, and what breaks becomes a new task in part 1. Begin with the [first-day guide](FIRST-DAY.md).

| ID | Test | Steps | Good when |
|---|---|---|---|
| PC-01 | Install and open everything | First-day guide, A and B | All apps open and the pack's Updates page works |
| PC-02 | Windows wallpaper from Settings | Settings, Wallpaper and look | The picture shows on the desktop. It looked broken in a remote session, which may just hide wallpapers. The owner said not to fix it yet, so look first |
| PC-03 | Clipboard and Preview with the Radeon driver | docs/OWNER-PC-CLIPBOARD-ARCHIVE.md, docs/preview/OWNER-TEST.md | Both open, and Preview's locked-down workers run on a normal account |
| PC-04 | Print Screen and all shortcuts, the Windows key too | docs/setup/OWNER-TEST.md, Part L | Search opens 10 of 10 times, and Windows' own Start opens in a game |
| PC-05 | Games and anti-cheat | docs/game-library/OWNER-TEST.md, docs/session/OWNER-TEST.md | Covers load, the game starts, pop-ups stay away, and one anti-cheat game runs with LyfeOS open |
| PC-06 | Performance modes and Tweaks, measured | docs/setup/OWNER-TEST.md, Part K | Before and after numbers with at least three runs each. Worse results are written down too |
| PC-07 | Tracking off, extras and Edge removed | docs/setup/OWNER-TEST.md, Part H | Store, Xbox and Windows Update still work, and the switches undo it |
| PC-08 | JARVIS with microphone, speakers and Radeon | docs/jarvis/HOST.md, docs/JARVIS-VOICE-WINDOWS.md | It hears, answers and leaves graphics memory when a game starts |
| PC-09 | Echo: guide, drive, walkthroughs, message card | docs/desktop-agent/VOICE-CONTROL.md, steps 1 to 14 | Taking the mouse stops it, 'stop' works, and nothing is sent without a click |
| PC-10 | Speed of the models | docs/jarvis/HOST.md, step 9 | Numbers for LFM 3 with and without DFlash2, and for Gemma 4 12B in Magnitude and llama.cpp. Keep the fastest |
| PC-11 | Dictation with a real voice | apps/dictation/OWNER-TEST.md | Words land in the right window, in English and French |
| PC-12 | Two screens, brightness, sleep and different sizes | docs/control-centre/OWNER-TEST.md, docs/workspaces/OWNER-TEST.md | Windows come back to their places, and brightness changes where the screen allows it |
| PC-13 | Pen in Sketch, sound in Media, WiFi and Bluetooth | docs/media/OWNER-TEST.md, apps/sketch/README.md | Pressure works, video and sound stay together, and unplugging headphones is harmless |
| PC-14 | Real accounts: Mail, Claude, Codex | docs/mail/OWNER-TEST.md, docs/workspaces/OWNER-TEST.md | A mail arrives and one is sent. An agent chat works in Workspaces and in Tern |
| PC-15 | Monitor (Argus) | The app is on the owner's PC and on feature/monitor-argus-launcher | Its code is saved on a branch, then P1-01 can be joined to it. Still wanted: tray temperatures on hover, 1, 2, 3 or 5 seconds, a read-only door for other apps |
| PC-16 | Linux and Docker ticks | docs/packages/OWNER-TEST.md | Both work after a restart. Have time to fix a failed start: one AMD laptop needed a BIOS change |
| PC-17 | The taskbar clock with Windhawk | docs/calendar/OWNER-TEST.md | The click opens our calendar, and turning it off brings Windows' own back. Not with an anti-cheat game open |
| PC-18 | Smart App Control | Windows Security, App and browser control | Write down if it is on and what it blocks. Unsigned apps can be blocked. Signing waits for the licence choice |
| PC-19 | Narrator | After BUILD-01 | Each main window can be used with the screen off |
| PC-20 | The USB stick | docs/setup/OWNER-TEST.md, Part I | It installs on a spare drive. **It erases that drive**, so never use the main one |
| PC-21 | One week of normal use against plain Windows | ROADMAP.md, benchmark rules | FPS, 1% lows, memory and power on the same games. This is PC check B, after OS stage 6 |

**For the agent that helps on that day:**

```text
I am at my Windows PC and want to do test PC-__ from docs/TASKS.md in LyfeOS (branch vibe/main).
Read the test's document. Give me one step at a time: what to click or paste, and what I should see.
Wait for my answer before the next step. Ask before anything that needs administrator rights,
deletes something or downloads more than 500 MB.
If something breaks, write down the exact text, find the cause, and open a draft pull request into vibe/main.
At the end, update the test's document with the date and what worked.
```

## 8. Only the owner can do these

1. Say "merge" for the first-day guide ([PR 190](https://github.com/heylyfe/LyfeOS/pull/190)) and for this list.
2. Do the first-day guide on the PC. That is PC check A, and it opens part 5.
3. Make a free Microsoft ID so that Hotmail works in Mail: [the 5 steps](mail/HOTMAIL-SETUP.md). An agent then puts it in `APP` in apps/mail/src/outlook.rs.
4. Press Fork for Tern, so that the agent panel has a home: see [its README](../apps/tern-agents/README.md).
5. Say "merge into main" when the first tests are good. `main` has only old documents today.
6. Publish the first release after that. A new build must come first, because the draft release is older than today's code. An agent then changes the "no download yet" box in the README.
7. Say yes to the clean-up list of ASK-15.

## 9. Do not build these

The owner dropped them, or the project rules forbid them. Do not suggest them again without a new reason.

- Camera, voice recorder, screen recorder, remote desktop.
- Our own browser. Brave with our setup tool is the choice.
- The Sandbox window and running unknown programs. The Tern agent panel replaced it.
- Widgets on the lock screen, a night light button, brightness by voice.
- Moving the Windows taskbar, or replacing explorer.exe.
- Undoing the whole PC, because Windows has its own restore.
- RAM cleaners, "FPS boosters", heavy debloating, tweaks marked harmful or no gain in [TWEAKS.md](settings/TWEAKS.md).
- Voxtral, a robot main voice (eSpeak), LFM as the judge of pictures of the screen.
- A mode where Echo only pretends to do a task.
- Anything about LyfeOS's own licence or paid signing, until the owner opens that again.

**Explorer, Search and Storage:** the owner builds these. No tasks for them are listed here on purpose, and agents do not change them. If your task meets a problem there, write it in your pull request.

## Keep this list true

- Finished: tick the box in the same pull request and add its number behind the title.
- New bug: add it to part 1 with the next free number, in the same form, with a "Done when".
- Dropped by the owner: move it to part 9 with one line.
- Never give a number to another task later.
