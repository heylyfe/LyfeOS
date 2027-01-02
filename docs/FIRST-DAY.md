# Back at the Windows PC

**Next: do step 1.** It is one paste, and Claude on your PC does most of it. Stop after any step you like, and start again at the same number.

Updated 2 January 2027. You were last at the PC on 26 December.

| Part | Steps | Your time | When |
|---|---|---|---|
| A. Update | 1 and 2 | 15 minutes, plus a build you don't watch | First |
| B. Does it work? | 3 to 6 | 1 hour | Same day |
| C. JARVIS, Echo, dictation | 7 to 10 | An evening | Day 2 |
| D. Changes to Windows | 11 | 1 hour | Day 3 |
| E. Tidy up and release | 12 to 18 | 1 hour | When A and B are good |
| F. LyfeOS on Linux | 19 | 2 hours | Any time, with a spare SSD |

**Already done on 26 December:** the 173 old branches are gone, and LyfeOS is built and installed from `D:\LyfeOS\vibe-main`.

**New since then, and never tried on your PC:**

- 16 fixes for what you found that day: Search, Explorer, Storage, Clipboard, Notepad, Media, Control Centre, Calendar, wallpapers, the bar and JARVIS.
- JARVIS downloads its own model, and hears with a better one. Echo has a stop key, stays out of password managers, and checks before it says "done".
- A whole LyfeOS for Linux. It has only run on virtual PCs.

**Something fails?** Send the last 20 lines and the step number in the chat, and go on with the next step unless it says stop.

## A. Update

**1. Let Claude update the PC.** Open Claude Code on the PC and paste this:

```text
Update LyfeOS on this Windows PC. The repo is D:\LyfeOS\vibe-main, branch vibe/main.
I was last here on 26 December. One step at a time, short answers.

1. Run git status there. If there are changes or commits that are not on GitHub, show me and
   wait. Never throw them away. Then: git fetch origin --prune, git switch vibe/main, git pull --ff-only.
2. Build: powershell -ExecutionPolicy Bypass -File scripts\build-pack.ps1 -Version 0.1.4
   If that folder or a newer installed version exists, use the next free number.
3. Ask me to close all LyfeOS apps, JARVIS and Echo, and to double-click setup.exe in the new pack.
   NOT the Updates app: on 26 December four programs got new names, and an old Updates app
   leaves Explorer, Notepad, Widgets and Calculator unable to start.
4. Run the new setup.exe with "check", and tell me if anything is odd.
5. Check that Session, Helper and Launcher start with Windows. If not, ask me, then for each one:
   setup.exe features <name> --on startup --yes
6. Look in Windows Security's protection history for LyfeOS programs that were removed
   ("Bearfoos"). Only tell me. Don't change Defender and don't add exclusions.
7. Ask if I can keep my hands off the PC for 10 minutes, then run:
   powershell -ExecutionPolicy Bypass -File scripts\open-apps.ps1 -Out D:\LyfeOS\opened
   Use a new folder name if that one exists.
8. Run the newest preview-worker.exe under %LOCALAPPDATA%\Programs\LyfeOS\preview\releases
   with --parent-self-test, not as administrator. It must say "passed" and give exit code 0.
9. Tell me: Windows Home or Pro, the graphics cards Windows lists, and free space on C and D.

Rules: ask before anything that needs admin, deletes something or downloads more than 500 MB.
Never push or merge to main. Never touch my Unsloth setup. Keep Defender, Updates, Secure Boot,
drivers and anti-cheat as they are. Fix a bug on a new branch from vibe/main, as a draft PR.
Never say something works unless you saw it work on this PC.
End with one table I can paste in my project chat: step, result.
```

You should see a table with no failed step. Paste it in the project chat.

**2. Save your release key.** Copy the folder `D:\LyfeOS\keys` to a USB stick, if you didn't on 26 December. Never share it. Without it, your installed apps can't take later updates.

## B. Does it work?

**3. Look at what you reported.** These were fixed after you found them, but you haven't seen the fixes yet.

| App | Do this | You should see |
|---|---|---|
| Media | Play one song, then two videos in a row | All three play |
| Search | Alt+Space, type `a`, use the wheel and the arrow keys | The list scrolls to the end |
| Explorer | Open it, right-click a file | It opens without an error, with the new menu |
| Notepad | Open two files, close it without saving, open it | Both tabs are back |
| Control Centre | Press buttons and drag the volume | No flicker, and the slider follows |
| Calendar | Add `dentist tommorow 3pm` | It lands on tomorrow |
| Settings, Wallpaper and look | Use a picture, then **Put mine back** | Your old picture, and no "Class not registered" |
| Storage, Clipboard (Ctrl+Alt+V), the bar | Open each one | The new look, with nothing cut off |

**4. Try the ones that need your own things.** Skip what you already did on 26 December.

| App | Do this | You should see |
|---|---|---|
| Game Library | Open it | Every installed game once, with its cover |
| Mail | Add one Gmail address with the steps on screen | Your newest mail, in tabs |
| Clock | Set a timer for 1 minute and close Clock | A notification after a minute |
| Print Screen | Press it, drag, then paste somewhere | Your cut-out |
| Monitor (your own app) | Start it as you always do | It still works |

**5. Play for 10 minutes.** First a game without anti-cheat, then one with it, with LyfeOS running. You should see both start as usual, and no LyfeOS pop-up over them. If one complains, close the game, exit Helper, Launcher and Session, and tell me which game.

**6. Send this, filled in:**

```text
Parts A and B done. Failed steps: <number, what happened>
Games tried: <name, fine or not>
Ugly or annoying: <anything>
```

## C. JARVIS, Echo, dictation

**7. Download the new models.** In LyfeOS Settings, **JARVIS**:

1. "What JARVIS thinks with": download the engine and LFM 3 1.7B (1.1 GB together).
2. "What JARVIS hears with": download Cohere Transcribe 2 Nano (528 MB).

You should see "On this PC" on each row.

**8. Let Claude build and test the voice part.** Paste this into Claude Code on the PC:

```text
Update JARVIS and Echo on this PC from D:\LyfeOS\vibe-main (vibe/main).
First look at what is already set up from 26 December and keep it. Change only what is out of date.

1. Rebuild the newest version of: jarvis-host with native-audio, the TinyASR, eSpeak and
   transcribe-worker programs, and desktop-agent. Use docs/jarvis/HOST.md and
   docs/desktop-agent/OWNER-TEST.md.
2. Echo's Windows client must be from commit 7b57c7d4aa9463981968cca895da0ef5b35f9e6d (1.0.5).
   Build it again if it is older.
3. Start JARVIS with --transcribe-worker and without any --llama-... option, so that it uses
   the model I downloaded in Settings. Check that it runs on the RX 9060 XT.
4. Give me the spoken tests one at a time, and wait for my answer after each:
   docs/jarvis/HOST.md, sections 9 and 10, then "Try it on the PC" and "Stop key, card and loops"
   in docs/desktop-agent/VOICE-CONTROL.md. Echo in Guide mode first, Drive only after my yes.

Test on an empty Notepad window, never in a game. Ask before you use the microphone, before Echo
gets the mouse and before a download. Never touch my Unsloth setup. Fixes go in a draft PR into
vibe/main. End with a table for my project chat: test, what we saw.
```

**9. The four Echo checks that matter most**, if you don't want to do them all:

| Do this | You should see |
|---|---|
| Hold Ctrl+Alt+J and ask "what time is it" | JARVIS answers each time you press the key |
| Press Ctrl+Alt+Shift+E while Echo types | It stops at once, and waits for **Resume** on the pill |
| Ask Echo to click something in your password manager | It says that it keeps out |
| Leave JARVIS alone for 2 minutes, then ask something | The same voice, not the robot one |

Later, if you want it: Gemma 4 12B as the bigger model (8.4 GB).

**10. Dictation.** Follow [its test](../apps/dictation/OWNER-TEST.md) from the top; it has every command. You should see your words typed when you let go of Ctrl+Alt+D.

## D. Changes to Windows

**11. One at a time**, and skip what you already did. Make a restore point first: press Start, type `Create a restore point`, press **Create**. The letters are parts of the [Setup test](setup/OWNER-TEST.md).

| In LyfeOS Settings | Do this | You should see |
|---|---|---|
| **Tweaks** (part K) | "Did a change help my game?" Measure twice without a change, then change one thing | First "no real difference", then a real answer |
| **Apps** (part H) | Remove Copilot and the other extras. **What you saved in those apps on this PC is gone for good**, so copy it out of Clipchamp and To Do first | They are gone, and the Store can bring them back |
| **Shortcuts** (part L) | The Windows key, choose **Search**, press it ten times | Our Search each time, and Windows' own Start in a game |

Then Control Centre: press **Minimal**, then **Normal**. You should see the widgets go and come back.

Only if you want it: [our calendar behind the taskbar clock](calendar/OWNER-TEST.md#the-taskbar-clock-about-15-minutes-no-game-open). It loads code into the taskbar, and an anti-cheat could object.

## E. Tidy up and release

Wait with these until A and B are good. Keep this order.

**12. The code clean-up: try it, then say yes or no.** 23 commits tidy the code and change almost nothing you see. They wait in a file and are not on GitHub. Download `lyfeos-cleanup.bundle` from the project's files into Downloads, then paste this into Claude Code on the PC:

```text
Let me try the LyfeOS code clean-up. Don't push or merge anything.
In D:\LyfeOS\vibe-main:
1. git fetch origin, then git fetch "$env:USERPROFILE\Downloads\lyfeos-cleanup.bundle" claude/project-thread-ebds41:cleanup
2. git worktree add D:\LyfeOS\cleanup cleanup
   Add that folder to git's safe.directory first if Git asks for it.
3. In D:\LyfeOS\cleanup, merge origin/vibe/main into it, so it has the newest fixes.
   If there is a conflict, stop and show me.
4. There, run scripts\build-pack.ps1 with the next free version number, and ask me to run its setup.exe.
5. Ask me to open these one by one, if possible also at 150% size or on a second screen: Packages,
   Game Library, Settings, Weather, Browser setup, Control Centre, Launcher, Media, Mail, Workspaces.
Tell me what looks different from before.
```

If all is good, say this in the project chat: `Put the code clean-up in vibe/main`. If not, say which app is wrong.

**13. Delete the finished branches again.** About 35 new ones came since. Open PowerShell, not as administrator, and paste:

```powershell
cd D:\LyfeOS\vibe-main
git fetch origin --prune
$all = @(git for-each-ref --format="%(refname:lstrip=3)" refs/remotes/origin | Where-Object { $_ -notin "HEAD", "main", "vibe/main" })
$old = @("design/search-refresh-shots=ee55daf57c2c")
$ok = @($all | Where-Object { git merge-base --is-ancestor "origin/$_" origin/vibe/main; ($LASTEXITCODE -eq 0) -or ($old -contains "$_=$((git rev-parse "origin/$_").Substring(0, 12))") })
"Deleting $($ok.Count) of $($all.Count)"
if ($ok) { git push origin --delete $ok }
```

You should see `[deleted]` for each one. A branch with work that is not in `vibe/main` stays. The one named in the paste only holds pictures for a finished pull request.

**14. Put everything into `main`.** `main` still has the old documents, so GitHub's front page shows the old README. Paste this in the project chat:

```text
Prepare main: make a new branch from main with ONE new commit that holds exactly the files of
vibe/main, and check that both are identical. Write a fresh commit message, no list of old commits.
Point the README, the first-day guide and the other install steps at main.
Open a draft pull request and wait. Don't merge until I say "merge into main".
After that, restart vibe/main from the new main, but show me the plan first.
```

You should see one draft pull request with one commit. Read it, then say "merge into main".

**15. Make the release files again.** The zip in the draft release is from 24 December. The number is lower than yours on purpose, so your own PC never swaps to this copy. It leaves out the three wallpapers with an unknown licence, and the kitten.

```powershell
cd D:\LyfeOS\vibe-main
git fetch origin
git switch -C main origin/main
New-Item -ItemType Directory -Force D:\LyfeOS\pictures-public | Out-Null
Copy-Item "D:\LyfeOS\pictures\*, *.jpg" D:\LyfeOS\pictures-public
(Get-ChildItem D:\LyfeOS\pictures-public).Count
powershell -ExecutionPolicy Bypass -File scripts\build-pack.ps1 -Version 0.1.0 -Pictures D:\LyfeOS\pictures-public
powershell -ExecutionPolicy Bypass -File scripts\build-release.ps1 -Version 0.1.0
```

You should see `7`, and at the end a folder `D:\LyfeOS\build\release-0.1.0` with two zips and `SHA256SUMS.txt`.

**16. Fill the draft release.** On the [Releases page](https://github.com/heylyfe/LyfeOS/releases) open the draft **LyfeOS 0.1.0 test build** and press the pencil. Remove the old zip, drop in the three new files, set **Target** to `main` and the tag to `v0.1.0`, and correct the text about commit `4544a9d`. Tick **Set as a pre-release** and press **Save draft**. **Publish release** makes it public, so press that only when you are sure. Then tell me, and I update the README.

**17. Turn Hotmail on.** This works in any browser, also away from the PC. Follow [the 5 steps](mail/HOTMAIL-SETUP.md) and paste the **Application (client) ID** in the chat. It is not a secret. Microsoft may ask for a bank card at the sign-up.

**18. Fork Tern.** Press **Create fork** on [this page](https://github.com/stencil-hq/tern/fork), leave Actions off, and add the fork in the project's settings. A fork is public. Then try [our agent panel](../apps/tern-agents/README.md#try-it-on-windows) with a real Claude Code or Codex.

## F. LyfeOS on Linux

**19. Try it on a spare SSD.** It has only run on virtual PCs, never on a real one. The installer can also go beside Windows, but not for the first try on the PC with your files. The LyfeOS apps are not in it yet. JARVIS and Echo are.

1. Copy the files you can't lose to another drive.
2. Open the newest green run on `vibe/main` of [Linux image](https://github.com/heylyfe/LyfeOS/actions/workflows/linux-image.yml?query=branch%3Avibe%2Fmain+is%3Asuccess) and download **LyfeOS-iso** at the bottom (6 GB). The one from 1 January is deleted on 31 January; ask me for a new one after that.
3. Follow [Try it](linux/README.md#try-it) from its step 2. It needs an empty 16 GB USB stick. **The drive you pick gets erased**, so check its name and size twice, or unplug the Windows drive first.

Look at these first, then send what you saw:

```text
Linux on the spare SSD. KDE or XFCE: <which>
Starts, signs in, shows the desktop: <yes or what happened>
Screen, sound, Wi-Fi, Bluetooth, sleep: <fine or not>
One Steam game: <name, fine or not>
JARVIS (Ctrl+Alt+J): <fine or not>
Ugly or annoying: <anything>
```

More to try when that works: [Windows programs, Android apps, Move in from Windows, restore points and AI agents](linux/README.md).

Not now: **the Windows version of LyfeOS on a USB stick.** It erases a drive too, and takes about 2 hours: [Setup test](setup/OWNER-TEST.md), part I.

## Good to know

- **When a fix is ready:** `git pull`, build with a higher number as in step 1, then open Updates and press **Update all**. After step 1 the Updates app is safe to use again.
- **Want it all gone?** Windows Settings, Apps, Installed apps, LyfeOS, Uninstall. Your files stay. Windows settings that you changed stay changed, so press their Undo in our Settings first.
- **A new PC, from nothing:** [Get LyfeOS](../README.md#get-lyfeos) in the README.
- **Not checked:** the pastes on this page were not run on your PC. GitHub's Windows builds, installs and opens the apps, but it has no graphics driver, sound or microphone.

## All the longer tests

You don't need these on the first days. Pick one when you want to test an app properly. Where a test says to check out its own old branch, stay on `vibe/main` instead.

- **Every day:** [Launcher](launcher/OWNER-TEST.md), [Helper](helper/OWNER-TEST.md), [Control Centre](control-centre/OWNER-TEST.md), [Screenshot](screenshot/OWNER-TEST.md), [Notepad](notepad/OWNER-TEST.md), [Notes](notes/OWNER-TEST.md), [Calculator](calculator/OWNER-TEST.md), [Clock](clock/OWNER-TEST.md), [Calendar](calendar/OWNER-TEST.md), [these four together](daily/OWNER-TEST.md), [Clipboard and Archive](OWNER-PC-CLIPBOARD-ARCHIVE.md), [Clipboard and Notepad](OWNER-PC-CLIPBOARD-NOTEPAD.md)
- **Internet and fun:** [Mail](mail/OWNER-TEST.md), [Media](media/OWNER-TEST.md), [Widgets and the bar](widgets/OWNER-TEST.md), [Game Library](game-library/OWNER-TEST.md), [Packages](packages/OWNER-TEST.md), [Network](network/OWNER-TEST.md)
- **Work and agents:** [Workspaces](workspaces/OWNER-TEST.md), [Review](review/OWNER-TEST.md) (its step 1 is a safety proof still missing), [Automation](automation/OWNER-TEST.md), [Terminal](terminal/OWNER-TEST.md), [notes vault for Claude and Mistral](vault-mcp/OWNER-TEST.md)
- **JARVIS and Echo:** [Echo](desktop-agent/OWNER-TEST.md), [vault answers](jarvis/VAULT-OWNER-TEST.md), [vault memory](jarvis/VAULT-MEMORY-OWNER-TEST.md)
- **Under the hood:** [Setup](setup/OWNER-TEST.md), [Session](session/OWNER-TEST.md), [Preview](preview/OWNER-TEST.md), [its sandbox](preview/WINDOWS_SANDBOX.md), [Audio core](audio/OWNER_TEST_WINDOWS.md), [Updater](updates/MARIE-CHECKLIST.md), [Sandbox](sandbox/OWNER-TESTS.md) (its window was dropped)
