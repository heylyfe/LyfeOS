# First days back at the Windows PC

Next: do step 0. Stop after any step you like, and start again at the same number.

| Part | Steps | Your time | When |
|---|---|---|---|
| First: the branches | 0 | 5 minutes | Day 1 |
| A. Install | 1 to 9 | 30 minutes, plus a long build you don't watch | Day 1 |
| B. Does it work? | 10 to 15 | 1 hour | Day 1 |
| C. Changes to Windows | 16 to 20 | 1 hour | Day 2 |
| D. JARVIS, Echo, dictation | 21 to 23 | An evening | Day 3 |
| E. Tidy up and release | 24 to 29 | 30 minutes | When A and B are good |

- **Checked:** GitHub's Windows built, installed and opened the apps on 2026-12-24, before the last voice changes (pull request 189). Only Clipboard and Preview could not open there, because it has no graphics driver.
- **Not checked:** a real home PC, your Radeon, your microphone, any game or anti-cheat.
- **Your own work is safe:** everything here goes in new folders. Nothing goes into `main`, gets published or gets deleted without your yes. Step 0 deletes only the 129 branches you said yes to.
- **Something fails?** Copy the last 20 lines into the chat with the step number, and skip to the next step unless it says stop.

## First: the branches

**0. Delete the finished branches.** All the work worth keeping is in `vibe/main`. Claude can't delete them from the cloud, because GitHub refuses that. Open PowerShell from Start, the normal way, not as administrator, and paste:

```powershell
git --version
```

If that is red, paste `winget install --id Git.Git -e`, then close PowerShell and open it again. Now paste this whole box. It also gets LyfeOS, which is step 5:

```powershell
if (-not (Test-Path D:\LyfeOS\vibe-main)) { git clone -b vibe/main https://github.com/heylyfe/LyfeOS D:\LyfeOS\vibe-main }
cd D:\LyfeOS\vibe-main
git fetch origin
$b = -split "04q10x 0866d9 0p4c3i 15594r 1b0zvk-ci-cost 23ixol 2hnfe9 2ya4zf 2ya4zf-hosts 2ya4zf-picks 2zed20 2zpmij 38pqi5 3gj638 3pc8wf 6jjfr4 6m7vwg 6xk71a 74o0ez 7kpgo1 7wem4o 88tu3c 94o4yu a9nnc2 bgyeby bk3f6z bkmuao ci6yak clpfzp d3amrv d416qv dp8d75 dxbtf9 e19p8x ffv9kf fpiwkn gm79h2 i45xl2 i4q6vq-archive-deps i4q6vq-dep-pins i4q6vq-desktop-agent-confirm i4q6vq-echo-checks i4q6vq-jarvis-host-fix i4q6vq-local-checks i4q6vq-preview-deps i4q6vq-sketch-zip i4q6vq-voice-json j82c5k jhjozo jz0cjt k6xm1b kapa13 kcpmi8 ll6ift ln9gz0 lsfrlx m12h3i macit1 ml3kng ncenr7 noaheq nrfh7a qdfnkx r2ta8f r7d3lx rravwa s3fkex t2cwhn vd7ahv w5wn0p wqhhpl xlqr8m yywo3b 9aiq40" | ForEach-Object { "claude/project-thread-$_" }
$b += -split "claude/agent-browser-tern claude/project-thread-bgyeby-agent feat/ui-kit-motion vibe/clipboard-notepad-vault-64f74d vibe/daily-app-split-b4f012 vibe/daily-calendar-b4f012 vibe/daily-followups-b4f012 vibe/daily-tools-b4f012 vibe/desktop-agent-phase3-eaeeaa vibe/desktop-agent-phase4-5-eaeeaa vibe/desktop-agent-phase6-eaeeaa vibe/dictation-anywhere-f53fdd vibe/echo-acting-indicator-ab58a0 vibe/gaming-ping-9016cf vibe/jarvis-daily-safety-7c32a2 vibe/jarvis-echo-7c32a2 vibe/jarvis-full-access-7c32a2 vibe/jarvis-host-followups-ab58a0 vibe/jarvis-host-sketch-media-notes-ab58a0 vibe/jarvis-language-memory-7c32a2 vibe/jarvis-memory-7c32a2 vibe/jarvis-pill-ab58a0 vibe/jarvis-vault-7c32a2 vibe/launcher-7d8702 vibe/launcher-actions-7d8702 vibe/media-99a57b vibe/media-followups-99a57b vibe/media-queue-99a57b vibe/mistral/echo-streaming-planner-7c32a2 vibe/network-history-9016cf vibe/network-window-eaeeaa vibe/notepad-5b1843 vibe/notepad-followups-5b1843 vibe/notepad-settings-5b1843 vibe/pdf-find-copy-26d9bf vibe/polish-clipboard-archive-64f74d vibe/preview-markdown-open-b9d737 vibe/preview-ui-messages-b9d737 vibe/resource-engine-jarvis-62ac8b vibe/screenshot-annotate-vault-baad06 vibe/screenshot-baad06 vibe/screenshot-history-ocr-baad06 vibe/screenshot-tools-5a3e21 vibe/shared-look-99a57b vibe/sketch-q7m4x2 vibe/terminal-agent-runner-69c7a8 vibe/updater-delta-channels-56ff59 vibe/updater-runtime-56ff59 vibe/workspaces-window-0a5c9f"
$ok = @($b | Where-Object { git merge-base --is-ancestor "origin/$_" origin/vibe/main; $LASTEXITCODE -eq 0 })
$old = -split "claude/project-thread-i4q6vq=e64d0b99f30f claude/project-thread-mx8te3=1704e14c5e6e vibe/jarvis-host-ab58a0=7fda9186ee4d vibe/network-history-a34902=1e0817e50f7c vibe/sandbox-app-window-5eca28=2ed5fe3a97c6 vibe/tern-research-142d65=f5c0017a67b9"
$ok += $old | Where-Object { $n, $sha = $_ -split "="; (git rev-parse "origin/$n") -like "$sha*" } | ForEach-Object { ($_ -split "=")[0] }
$ok.Count
git push origin --delete $ok
```

If a browser window asks you to sign in to GitHub, do that. You should see `129`, then a line with `[deleted]` for each branch. A branch that got new work since 2026-12-24 is skipped by itself. Six of them hold dropped work, such as the old Sandbox window; the project's files have a backup in `branch-cleanup`. Red text or another number: send the last 20 lines in the chat, and go on with step 1.

## A. Install

**1. Look at the PC.** Open PowerShell from Start, the normal way, not as administrator. Paste this and send the result in the chat:

```powershell
(Get-CimInstance Win32_OperatingSystem).Caption
Get-CimInstance Win32_VideoController | Select-Object Name, DriverVersion
Get-PSDrive C, D | Select-Object Name, @{ n = "Free GB"; e = { [int]($_.Free / 1GB) } }
```

You should see Home or Pro, the RX 9060 XT, and at least 25 GB free on D. If "AMD Radeon(TM) Graphics" is listed too, the small graphics chip in the processor is on. That answers two open questions.

**2. Check Smart App Control.** Open Windows Security, **App & browser control**, **Smart App Control**. If it is **On**, stop here and say so in the chat: it can block our apps, because they have no paid signature. Off, or not there: go on.

**3. Make a way back.** Press Start, type `Create a restore point`, open it, press **Create** and call it `Before LyfeOS`. If Create is grey, choose drive C, **Configure**, **Turn on system protection** first. Then paste this, which saves a copy of your own Windows settings on the desktop:

```powershell
reg export HKCU "$env:USERPROFILE\Desktop\before-lyfeos.reg"
```

You should see "The operation completed successfully."

**4. Check the tools.**

```powershell
git --version
rustup update stable
cargo --version
& "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property displayName
```

You should see two versions and the name of a Visual Studio. If a line is red or the last one is empty, paste only what is missing, then close PowerShell and open it again:

```powershell
winget install --id Git.Git -e
winget install --id Rustlang.Rustup -e
winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```

**5. Get LyfeOS** in a new folder. Your own Explorer, Search and Storage folder is not touched. Skip this if step 0 worked.

```powershell
git clone -b vibe/main https://github.com/heylyfe/LyfeOS D:\LyfeOS\vibe-main
```

**6. Add the wallpapers and the kitten.** Download `LyfeOS-pictures.zip` and `startup-cat.txt` from the project's files into Downloads. Then:

```powershell
New-Item -ItemType Directory -Force D:\LyfeOS\pictures | Out-Null
Expand-Archive "$env:USERPROFILE\Downloads\LyfeOS-pictures.zip" D:\LyfeOS\pictures -Force
Copy-Item "$env:USERPROFILE\Downloads\startup-cat.txt" D:\LyfeOS\pictures
(Get-ChildItem D:\LyfeOS\pictures).Count
```

You should see `11`.

**7. Build it, and go do something else.** GitHub's computer needed 22 minutes. Yours was never timed.

```powershell
cd D:\LyfeOS\vibe-main
powershell -ExecutionPolicy Bypass -File scripts\build-pack.ps1 -Version 0.1.1
```

You should see "Done. Double-click D:\LyfeOS\build\LyfeOS-pack-0.1.1\setup.exe". If it stops, stop here too and send the last 20 lines.

Then copy the folder `D:\LyfeOS\keys` to a USB stick. Never share it. Without that key, your installed apps can't take later updates.

**8. Install.** Double-click `D:\LyfeOS\build\LyfeOS-pack-0.1.1\setup.exe`. If Windows warns you: **More info**, **Run anyway**. The rose plays, then it asks. **Enter alone means yes**, so type `n` where it says so here:

| Question | Answer |
|---|---|
| Language, theme, code colours, pet | What you like |
| Picture at your first sign-in | `3`, Cat |
| Which apps | Enter, for all |
| Go ahead | Enter |
| Turn off Windows tracking and adverts | Enter. Windows asks for permission once |
| Remove Copilot, Widgets and the others | `n` today. It is step 18 |
| Stop Store apps in the background | `n`. WhatsApp and others could miss messages |
| Give Print Screen to LyfeOS | Enter |
| Remove Edge | `n` |

You should see a **LyfeOS** folder in the Start menu.

**9. Let the three helpers start with Windows**, then sign out and in.

```powershell
$setup = "D:\LyfeOS\build\LyfeOS-pack-0.1.1\setup.exe"
"session", "helper", "launcher" | ForEach-Object { & $setup features $_ --on startup --yes }
```

You should see the kitten after signing in, then the desktop. The Helper icon is by the clock, maybe under the `^` arrow. A ginger cat instead of the kitten means that `startup-cat.txt` was missing in step 6.

## B. Does it work?

**10. Let the PC open every app by itself.** Save your work and keep your hands off for about 10 minutes. It opens each app, takes a picture and closes it.

```powershell
cd D:\LyfeOS\vibe-main
powershell -ExecutionPolicy Bypass -File scripts\open-apps.ps1 -Out D:\LyfeOS\opened
```

You should see a table with no `FAILED`. Send `D:\LyfeOS\opened\apps.md` in the chat.

**11. Check that Preview can open files safely.** Normal PowerShell again, not administrator:

```powershell
$w = Get-ChildItem "$env:LOCALAPPDATA\Programs\LyfeOS\preview\releases\*\payload\preview\preview-worker.exe" | Select-Object -Last 1
& $w.FullName --parent-self-test; $LASTEXITCODE
```

You should see "Preview sandbox parent self-test passed" and `0`. Anything else: don't open files from strangers in Preview, and send the text.

**12. Try the keys.**

| Press | You should see |
|---|---|
| Ctrl+Space, type `calc` | Launcher, with our Calculator first |
| Open Search once from Start, close it, then Alt+Space and type an app's name | Search finds it |
| Print Screen, drag, then paste somewhere | Your cut-out. If the Snipping Tool opens, sign out and in once |
| Copy a word, then Ctrl+Alt+V | Clipboard history opens. It saves your copies only if you tick **Save everything I copy** in Helper's menu |
| Ctrl+Alt+A | Control Centre |

**13. Try the apps you will use most.**

| App | Do this | You should see |
|---|---|---|
| Notepad | Type a line, close it without saving, open it | Your line is still there |
| Clock | Set a timer for 1 minute and close Clock | A notification after a minute |
| Calendar | Add `dentist tomorrow 3pm` | A dot on tomorrow |
| Explorer, then Storage | Open Documents, then scan one folder | Your files, then a map of what fills it |
| Media | Open a photo, a song and a video | All three work |

**14. Try the ones that need your own things.**

| App | Do this | You should see |
|---|---|---|
| Game Library | Open it | Every installed game once, with its cover |
| Mail | Add one Gmail address with the steps on screen | Your newest mail, in tabs |
| Weather | Type your city | The forecast |
| Widgets | Switch on Clock and Weather, press Win+D | Both stay on the desktop |
| Monitor (your own app) | Start it as you always do | It still works |

**15. Play for 10 minutes.** First a game without anti-cheat, then one with it, with LyfeOS running. You should see both start as usual, and no LyfeOS pop-up over them. If one complains, close the game, exit Helper, Launcher and Session, and tell me which game.

**Day 1 is done.** Send this, filled in:

```text
Day 1 done. Failed steps: <number, what happened>
Games tried: <name, fine or not>
Missing or doubled in Game Library: <games>
Ugly or annoying: <anything>
```

**When a fix is ready**, get it with a higher number each time, then open Updates and press **Update all**:

```powershell
cd D:\LyfeOS\vibe-main
git pull
powershell -ExecutionPolicy Bypass -File scripts\build-pack.ps1 -Version 0.1.2
```

**Want it all gone?** Windows Settings, Apps, Installed apps, LyfeOS, Uninstall. Your files stay. Windows settings that you changed stay changed, so press their Undo in our Settings first.

## C. Changes to Windows

One at a time. Our Settings can undo each one, except where it says so.

**16. Look and startup.** Settings, **Wallpaper and look**: put a picture on the desktop and the lock screen, press Win+L, then **Put mine back**. You should see your old pictures again. More: [Setup test](setup/OWNER-TEST.md), parts F and G.

**17. Tweaks, measured.** Settings, **Tweaks**, **Did a change help my game?** Measure once before and once after, without changing anything. You should see "no real difference". Then change one thing, such as **Power mode of Windows**, and measure again. More: part K of the same test.

**18. Remove Copilot and the other extras.** First copy what you want to keep out of Clipchamp and To Do. **What you saved in the removed apps on this PC is gone for good**, but the apps can come back from the Store. Then Settings, **Apps**. More: part H.

**19. Your own shortcuts.** Settings, **Shortcuts**, **The Windows key**, choose **Search**. Press the Windows key ten times. You should see our Search each time, and Windows' own Start in a game. More: part L.

**20. Performance modes.** Control Centre: press **Minimal**, then **Normal**. You should see the widgets go and come back. More: [Session test](session/OWNER-TEST.md), steps 17 to 22.

Only if you want it: **our calendar behind the taskbar clock.** It loads code into the taskbar, and an anti-cheat could object. Read both risks in Settings, then follow [its test](calendar/OWNER-TEST.md#the-taskbar-clock-about-15-minutes-no-game-open).

## D. JARVIS, Echo, dictation

These need model files and are not in the installer.

**21. See the JARVIS pill**, without a microphone or model:

```powershell
cd D:\LyfeOS\vibe-main
cargo run --locked --manifest-path apps\jarvis-host\Cargo.toml --bin jarvis-host -- mic-test
```

You should see the pill for about two seconds, then "mic-test complete".

**22. Let Claude set up the voice part.** It has many paths and downloads, so don't do it by hand. Keep the Claude desktop app open on the PC and paste this in the project chat:

```text
Set up JARVIS and Echo on my Windows PC with Remote Control, in D:\LyfeOS\vibe-main.
Follow docs/JARVIS-VOICE-WINDOWS.md, docs/jarvis/HOST.md, docs/desktop-agent/OWNER-TEST.md
and docs/desktop-agent/VOICE-CONTROL.md, in that order.
LFM 3 1.7B on the RX 9060 XT with llama.cpp Vulkan, Peter's voice, Echo in Guide mode first.
Before each download, tell me the size and wait for my yes. Never touch my Unsloth setup.
Then give me the spoken tests one at a time. Start with number 1.
```

When Guide works, turn on Drive and do steps 5 to 14 under "Try it on the PC" in [voice control](desktop-agent/VOICE-CONTROL.md#try-it-on-the-pc). They include the new walkthroughs and the card that shows a message before it is sent. After that, try Gemma 4 12B as the bigger model (8.4 GB).

**23. Dictation.** Follow [its test](../apps/dictation/OWNER-TEST.md) from the top; it has every command. You should see your words typed when you let go of Ctrl+Alt+D.

## E. Tidy up and release

Wait with 24 to 27 until A and B are good. Keep this order.

**24. Put everything into `main`.** `main` only has the old documents, so GitHub's front page shows the old README. This fixes that too, so you don't need to change the default branch. Paste:

```text
Prepare main: make a new branch from main with ONE new commit that holds exactly the files of
vibe/main, and check that both are identical. Write a fresh commit message, no list of old commits.
Point the README, the first-day guide and the other install steps at main.
Open a draft pull request and wait. Don't merge until I say "merge into main".
After that, restart vibe/main from the new main, but show me the plan first.
```

You should see one draft pull request with one commit. Read it, then say "merge into main".

**25. Make the release files again.** The zip in the draft release is old: it was built at `4544a9d`. The number is lower than yours on purpose, so your own PC never swaps to this copy. It leaves out the three wallpapers with an unknown licence, and the kitten.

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

**26. Fill the draft release.** On the [Releases page](https://github.com/heylyfe/LyfeOS/releases) open the draft **LyfeOS 0.1.0 test build** and press the pencil. Remove the old zip, drop in the three new files, set **Target** to `main` and the tag to `v0.1.0`, and correct the text about commit `4544a9d`. Tick **Set as a pre-release** and press **Save draft**. **Publish release** makes it public, so press that only when you are sure. Then tell me, and I update the README.

**27. Clean up the other branches.** Step 0 left about 43. Paste:

```text
List every branch and open pull request of LyfeOS in one table: already in main, replaced, or still needed.
Keep feature/monitor-argus-launcher and feature/storage-search-live unless I say otherwise.
Delete and close nothing. Give me the list, and wait for my yes.
```

**28. Turn Hotmail on.** This works in any browser, also before you are back. Follow [the 5 steps](mail/HOTMAIL-SETUP.md) and paste the **Application (client) ID** in the chat. It is not a secret. Microsoft may ask for a bank card at the sign-up.

**29. Fork Tern.** Press **Create fork** on [this page](https://github.com/stencil-hq/tern/fork), leave Actions off, and add the fork in the project's settings. A fork is public. Then try [our agent panel](../apps/tern-agents/README.md#try-it-on-windows) with a real Claude Code or Codex.

Not now: **LyfeOS on a USB stick.** It erases a drive, so it needs a spare SSD and about 2 hours. When you have one: [Setup test](setup/OWNER-TEST.md), part I.

## All the longer tests

You don't need these on the first days. Pick one when you want to test an app properly. Where a test says to check out its own old branch, stay on the folder of step 5 instead.

- **Every day:** [Launcher](launcher/OWNER-TEST.md), [Helper](helper/OWNER-TEST.md), [Control Centre](control-centre/OWNER-TEST.md), [Screenshot](screenshot/OWNER-TEST.md), [Notepad](notepad/OWNER-TEST.md), [Notes](notes/OWNER-TEST.md), [Calculator](calculator/OWNER-TEST.md), [Clock](clock/OWNER-TEST.md), [Calendar](calendar/OWNER-TEST.md), [these four together](daily/OWNER-TEST.md), [Clipboard and Archive](OWNER-PC-CLIPBOARD-ARCHIVE.md), [Clipboard and Notepad](OWNER-PC-CLIPBOARD-NOTEPAD.md)
- **Internet and fun:** [Mail](mail/OWNER-TEST.md), [Media](media/OWNER-TEST.md), [Widgets](widgets/OWNER-TEST.md), [Game Library](game-library/OWNER-TEST.md), [Packages](packages/OWNER-TEST.md), [Network](network/OWNER-TEST.md)
- **Work and agents:** [Workspaces](workspaces/OWNER-TEST.md), [Review](review/OWNER-TEST.md) (its step 1 is a safety proof still missing), [Automation](automation/OWNER-TEST.md), [Terminal](terminal/OWNER-TEST.md), [notes vault for Claude and Mistral](vault-mcp/OWNER-TEST.md)
- **JARVIS and Echo:** [Echo](desktop-agent/OWNER-TEST.md), [vault answers](jarvis/VAULT-OWNER-TEST.md), [vault memory](jarvis/VAULT-MEMORY-OWNER-TEST.md)
- **Under the hood:** [Setup](setup/OWNER-TEST.md), [Session](session/OWNER-TEST.md), [Preview](preview/OWNER-TEST.md), [its sandbox](preview/WINDOWS_SANDBOX.md), [Audio core](audio/OWNER_TEST_WINDOWS.md), [Updater](updates/MARIE-CHECKLIST.md), [Sandbox](sandbox/OWNER-TESTS.md) (its window was dropped)
