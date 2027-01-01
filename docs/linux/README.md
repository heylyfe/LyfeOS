# LyfeOS for Linux

A Linux system of our own: Bazzite (Steam, AMD drivers) under the LyfeOS name, with two desktops to choose from: KDE Plasma and XFCE. The LyfeOS apps are not in it yet.

## Try it

**Copy the files you can't lose to another drive first. It has only been tried on virtual PCs, so a spare SSD is still the safest place.**

1. Open the newest green run of [Linux image](https://github.com/heylyfe/LyfeOS/actions/workflows/linux-image.yml) and download `LyfeOS-iso` at the bottom. Unzip it.
2. Write `LyfeOS.iso` to an empty USB stick of 16 GB or more with [Fedora Media Writer](https://fedoraproject.org/workstation/download) ("Select .iso file").
3. Restart the PC, open its boot menu (often F8, F11 or F12) and pick the stick.
4. The installer opens by itself. Pick the language, the desktop and the drive, then a name with a password. The last page says which drive changes and which ones are not touched. Press Install, then restart and take the stick out.
5. Only with Secure Boot on: a blue screen appears once. With the arrow keys and Enter, choose **Enroll MOK**, **Continue**, **Yes**, type `lyfeos` (nothing shows while you type), and choose **Reboot**. This trusts Bazzite's kernel. Secure Boot stays on.
6. The first start says "Preparing System" and the PC may restart once by itself. Then sign in.
7. The welcome screen opens once: dark or light, a browser, games, apps, coding tools and AI tools. Every page can be skipped. It downloads what you pick, so connect to the internet first. It stays in the menu as **Welcome**.

Picked "Continue boot" by mistake, and now it says `bad shim signature`? Turn Secure Boot off in the BIOS, start LyfeOS, run `ujust enroll-secure-boot-key` in the terminal, turn Secure Boot on again, and do step 5 with the password `universalblue`.

### KDE or XFCE

| | KDE | XFCE |
|---|---|---|
| Good for | Most PCs, and games | An older PC, or less on the screen |
| Screens | HDR, and a different size or refresh rate for each screen | One size and refresh rate for all, no HDR (it runs on X11) |

Both get installed, and share the files, the programs and the updates. To switch, sign out and pick the other one under the password on the sign-in screen, which remembers it. What XFCE's look can't do is in [the look's README](../../os/linux/look/README.md#xfce).

### Beside Windows

Pick the drive that says "Has Windows on it", then **Install beside Windows**. The slider decides how much room each one gets. LyfeOS needs 40 GB, and Windows keeps at least 20 GB free. Each time the PC starts, a menu waits 5 seconds: LyfeOS starts by itself, or pick Windows.

The installer refuses when Windows can't be made smaller safely, and says what to do:

- **Windows was not fully shut down.** Start Windows, hold Shift while you click Shut down, then start the stick again.
- **The drive is locked with BitLocker.** Give it free space from Windows itself: Disk Management, right-click C:, Shrink Volume. Keep the recovery key at hand, because Windows may ask for it when it starts from our menu. Starting Windows from the PC's own boot menu avoids that.

To take LyfeOS off again, delete its partitions in Windows' Disk Management and make C: bigger. Then put "Windows Boot Manager" first in the BIOS.

Skipped the browser? Open **Welcome** again, or get one from **Bazaar** (the app store). Steam is in the menu.

## Games and Windows programs

- **Steam** is in the menu. Sign in, and its games run through Proton. Drivers for Xbox (cable, Bluetooth and the wireless dongle), PlayStation, Nintendo and Steam controllers are in the system.
- **An .exe or .msi** opens with a double-click. LyfeOS asks once per file: **Open** for normal programs and installers (Wine), **Open as a game** for games (Proton, downloaded the first time), or **Don't open**.
- Each program gets its own folder, about 370 MB, and its place in the menu. What it saves in Documents is in your Documents.
- To take one off: right-click it in the XFCE menu, or open **Remove Windows programs** in either desktop.

It will not work for programs that bring their own Windows driver, many with strict copy protection, and online games whose anti-cheat refuses Linux. An add-on or patch that is a separate .exe gets a folder of its own too, so it does not find the program it belongs to yet.

### Real Windows, for what Wine can't run

Open **Real Windows** in the menu. It installs Windows 11 in a hidden virtual PC, and shows its programs as normal windows beside your others. It is off until you ask for it.

1. In the BIOS, turn on **SVM Mode** (AMD) or **Virtualization Technology** (Intel). LyfeOS tells you when it is off.
2. Open **Real Windows** and pick **Download from Microsoft**, or a Windows 11 ISO file of your own. It says how far it is, and you can keep using the PC.
3. Right-click an .exe or .msi and choose **Open with**, **Real Windows**. What it installs is in your menu afterwards.

| | |
|---|---|
| Drive | 40 GB free to install. It takes about 20 GB afterwards, plus your programs |
| Memory | A third of it, 4 to 8 GB (5 GB on a PC with 16), only while it is on. It turns off five minutes after you close the last program |
| Licence | **You need your own.** Open its desktop from **Real Windows** and enter the key in Settings, System, Activation. A licence that came with a PC often may not move to a virtual one |
| Files | It sees Desktop, Documents, Downloads, Music, Pictures and Videos, and can change them. Not the rest of your home folder |
| Safety | Defender, updates, Secure Boot and the TPM are on. Windows does not ask before a program changes the system, as the setup we build on turns that question off: open only programs you trust |
| Won't work | Games with anti-cheat, and heavy 3D or video work: it can't use the graphics card. Some programs refuse any virtual PC |
| Taking it off | **Real Windows**, **Remove Windows from LyfeOS**. That deletes all of it |

## Android apps

Nothing of Android is on the PC until you ask for it.

1. Open **Android apps** in the menu and press **Set up**. It downloads about 1.1 GB and needs 5 GB on the drive.
2. **F-Droid** opens, a store for free and open-source apps. What you install there shows up in your menu.
3. An app from somewhere else: double-click its `.apk` file. LyfeOS asks first.
4. To free its memory, open **Android apps** > **Stop Android**. To take it all off, **Remove Android and all its apps** in the same window.

| | KDE | XFCE |
|---|---|---|
| Android apps | Each one has a window of its own | All in one window that looks like a tablet. Closing it stops Android |
| Copy and paste with your other apps | Text | No |

- **It can't:** see your files, or use Google Play. Apps that need Google's services, and banking apps that check the phone, often refuse to work.
- **It can:** use the internet, the devices in your home network, services on this PC, your speakers and a webcam.
- **Many games don't run.** This Android runs apps made for PC processors (x86) and apps without processor code. Files made only for phone processors (ARM) are refused with a message.
- Android has its own updates: its Settings > System > Updater.
- Google Play and a translator for ARM apps are not offered here, because they are not free to pass on. Bazzite's `ujust configure-waydroid` can add them, at your own choice and under their makers' terms.
- One person at a time: a second account on this PC can only start Android after the first one stopped it. Removing Android leaves the other accounts' app data in their `.local/share/waydroid`.

## JARVIS

1. Open **JARVIS** in the menu, or press **Ctrl+Alt+J**. The first time, its setup asks which AI model to use and downloads it (LFM 3 1.7B unless you pick another).
2. Press **Ctrl+Alt+J** and talk, in English. A black pill at the top shows what it heard and the answer, and JARVIS says it aloud. The microphone closes when you pause.

Try "Set a timer for ten minutes" or "What's the capital of France?".

- **It runs on your PC.** The internet is for downloading the engine and the model.
- **Nothing runs until you use it.** After that it stays ready until you sign out. To stop it and free its memory: right-click JARVIS in the menu, **Turn JARVIS off**. To have it from the start: its settings, **Start Jarvis with the desktop**.
- **The key** is a normal shortcut: change it in the keyboard settings of KDE or XFCE.
- **A full-screen game covers the pill.** You still hear the answer.

### Echo: JARVIS clicks and types for you

1. In JARVIS's settings, open **Echo** and turn it on.
2. Press **Ctrl+Alt+J** and say "Echo, open downloads" or "Echo, close this window".

- **It asks first** before a risky step, with **Yes** and **No** on the pill. No answer in 30 seconds is a no.
- **To stop it,** move the mouse for about a second.
- **Long jobs need the bigger brain.** Pick Gemma 4 12B as the bigger brain and download it, about 7 GB. It loads only when it is needed.
- **Say "Summon Gemma"** to talk to Gemma yourself. The pill turns gold and says Gemma. "Back to LFM three" ends it.
- Some programs, many made with web technology, do not say what is on their window. Echo cannot click in those.

Not on Linux yet: sound and media control, the weather, and making room for a game by itself. The voice is a simple one. New versions of JARVIS come with LyfeOS's own updates, whatever its settings page says.

## Performance modes

Open **Performance** in the menu, in KDE or XFCE, and pick one. In the terminal: `lyfeos-mode gaming`. A mode stays until you pick another, also after a restart.

| Mode | What it does |
|---|---|
| Normal | Nothing |
| Gaming | Messages wait silently, and file search stops indexing |
| Saver | The system's own power saver (a slower processor), and no animations |
| Minimal | No animations, no indexing, and in KDE no on-screen keyboard, which otherwise waits in memory |
| AI | The PC does not go to sleep by itself |

**Off until you tick them,** because nobody has measured them on your PC: in Gaming, **Processor at full power** and **Game first** (the scheduler scx_lavd, which is in Bazzite). With a Radeon card, **Cooler and quieter** lowers its power limit by 15%, never below what the card itself allows. For a fan curve or the voltage, **Get LACT** installs [LACT](https://github.com/ilya-zlobintsev/LACT) from Flathub. When its service runs, our tick steps aside.

**Does a tick help your game?** Keep it only if the numbers say so:

1. In Steam: right-click the game > Properties > Launch options: `MANGOHUD_CONFIG=fps_metrics=avg+0.01 mangohud %command%`
2. Play the same two minutes, without the tick. Right Shift + F9 at the start sets the numbers to zero.
3. Write down the average and the 1% number (how low it drops). Do it three times.
4. Do the same with the tick. A difference smaller than the one between your own three tries is no difference.

**Everything goes back by itself** when you pick another mode, sign out, or something crashes. After a power cut the next sign-in puts it right. A setting you changed yourself meanwhile stays yours.

## Move in from Windows

Install LyfeOS beside Windows or on another drive, then open **Move in from Windows** in the menu. It asks for your LyfeOS password, shows your Windows folders with their sizes, and copies what you pick. It also takes your wallpaper.

- **Windows stays as it is.** The drives are opened read-only, at a level where even the file system itself can't write.
- **Nothing here gets replaced.** Where a file with the same name is here already, yours stays. Stopping halfway is fine: start it again and it goes on.
- **What did not come over is listed** in `Not copied from Windows.txt` in your home folder.
- **OneDrive:** files marked with a cloud are not on the PC, only their names. They are listed, not copied. In Windows, right-click the OneDrive folder and pick "Always keep on this device" first, or get them from onedrive.com.
- **BitLocker:** many new PCs have it on without saying so. It asks for the recovery key of that drive, 48 numbers, which is on [aka.ms/myrecoverykey](https://aka.ms/myrecoverykey) for most people. LyfeOS does not keep the key. Without the key nobody can read the drive, LyfeOS included.
- **Wi-Fi:** do this in Windows first: LyfeOS Settings > Network > **Take my Wi-Fi to LyfeOS on Linux**. Windows asks for an administrator. The passwords then wait as readable text in your Windows account, so turn it off again after the move; Linux can't delete the file, because it changes nothing in Windows. Without the LyfeOS apps, in a Terminal (Admin):

  ```
  md $env:LOCALAPPDATA\LyfeOS\move
  netsh wlan export profile key=clear folder=$env:LOCALAPPDATA\LyfeOS\move
  ```

Not included: programs, shortcuts to them, and passwords saved in browsers (use the browser's own sync). If you let the installer erase the Windows drive, there is nothing left to bring over; its last page says so.

## AI agents on a screen of their own

Claude Code and Codex can work with a browser and a mouse without taking yours. Nothing of this runs until you start it.

1. Get Claude Code or Codex, and a browser, in **Welcome**.
2. Open **AI agents** in the menu, pick one, and pick the one folder it may use, or nothing.
3. A terminal opens. Sign in the first time: the box does not know your account. If the sign-in page opens on the agent's own screen, use **Take over** to fill it in.
4. Tell it what to do. Open **AI agents** again to **Watch**, **Take over** (it keeps its hands off until you close that window) or **Stop**. Closing the terminal stops it too.

| The agent can | The agent can't |
|---|---|
| Change and delete everything in the folder you gave it | See your other files, your screen, your clipboard or your messages |
| Use the internet, and other devices in your home network | Reach programs and services on this PC |
| Use its own browser, where you decide what it is signed in to | Use your browser, or what you are signed in to there |
| Use up to half the memory, and the processor when nothing else needs it | Change the system, or get administrator rights |

- It still asks before it runs commands, as always. It does not ask for each click on its own screen.
- What it did there is in `screen.log`, in `~/.local/share/lyfeos/agents/`. Of typed text only the length is kept.
- **Delete the box** in the same window signs it out and removes its browser and files. Your folder stays.
- Files it made in your folder are not in a box when **you** open or run them.
- One Claude Code and one Codex at a time. Its screen has no graphics card and no sound.

## How it is made

| File | What it does |
|---|---|
| `os/linux/Containerfile`, `build.sh` | The system: Bazzite `stable`, our name, and nothing that opens by itself |
| `os/linux/look/` | The look, the sounds and the sign-in screen |
| `os/linux/names/` | Takes Bazzite's name and logo out of menus, the terminal, the updater and the app store, and warns when an update of Bazzite brings one back |
| `os/linux/windows-programs/` | Wine, and `lyfeos-windows`, which opens, lists and removes Windows programs |
| `os/linux/real-windows/` | Real Windows: `lyfeos-real-windows` on our side, `helper.ps1` inside that Windows, a fix for FreeRDP (`freerdp.patch`), and a test that installs a real one (`.github/workflows/linux-real-windows.yml`) |
| `os/linux/android/` | Android apps: `lyfeos-android` sets up, opens and removes Waydroid, and `lyfeos-android-root` is the small part that runs as administrator |
| `os/linux/welcome/` | The welcome screen: a small Qt window (`main.cpp`, `Main.qml`) and the script that does what was picked (`lyfeos-welcome-do`) |
| `os/linux/jarvis/` | JARVIS from [heylyfe/jarvis](https://github.com/heylyfe/jarvis), compiled from the commit in `make.sh`. Ours here: the pill (`main.cpp`, `Pill.qml`), the talk key, and the service that keeps it running |
| `os/linux/move-in/` | Move in from Windows: the program, the small part of it that runs as administrator, and its test |
| `os/linux/agents/` | AI agents: `lyfeos-agent` makes the box and the windows, `lyfeos-agent-screen` is the agent's hands and eyes in it |
| `os/linux/performance/` | The performance modes: `lyfeos-mode` does them, `lyfeos-hold` asks the desktop for quiet, power or staying awake, `lyfeos-radeon` sets the card's limit. The window is `os/linux/welcome/Performance.qml` |
| `os/linux/installer/` | What runs from the stick: the system plus Fedora's installer |
| `os/linux/installer/webui/` | Our changes to the installer's pages (the look, the desktop choice, the drive steps, simpler words), as a patch on Fedora's source |
| `os/linux/make-iso.sh` | Builds both and writes the ISO. Needs Linux, root and 45 GB |
| `os/linux/test-iso.sh` | Installs the ISO on a virtual PC with Secure Boot on, starts it and takes pictures: once on an empty drive with XFCE, once with KDE beside a made-up Windows (`test-windows-drive.sh`), whose files must all be the same afterwards. Each time it also opens a small Windows installer and starts its program from the menu, lets a stand-in agent work in its box and try to get out, and sets up Android, installs an app in it and removes it again |
| `os/linux/updates/` | What makes a bad update undo itself |
| `os/linux/restore/` | Restore points: the window, and the part that runs as administrator |
| `os/linux/test-updates.sh` | Part of the test above: gives the virtual PC good and broken updates, and goes back to a restore point (`test-pc.sh` is what both share) |
| `.github/workflows/linux-image.yml` | Runs all of it on GitHub for every change |

Decisions, and why:

- **The welcome screen ships no apps.** Apps come from Flathub, coding and AI tools mostly from Homebrew (Visual Studio Code from the tap of Bazzite's makers), ComfyUI from its makers' own download, each under its own licence and with its own updates. It takes the place of Bazzite Portal, whose extras still work in the terminal with `ujust`.
- **Android through Waydroid, not an emulator.** Waydroid and Cage are already in Bazzite, so this adds a few KB. It shares the kernel with your PC: a wall, but not a separate computer. Its two menu entries make way for ours.
- **Bazzite's kernel stays.** It is made for games, and it is signed. The stick itself starts with Fedora's kernel, because every Secure Boot PC already trusts that one.
- **`ID=bazzite` stays** in `/usr/lib/os-release`, and so does the image name in Bazzite's own info file. Boot files and Bazzite's scripts look them up. The About page says "Built on Bazzite", and the updater's page about the system names the people who make it, as fair credit.
- **The installer never picks a drive or "Erase" for you** when there is something to lose. Our pages are English only for now.
- **The whole system is on the stick**, so installing needs no internet.
- **An update replaces the whole system at once**, and the last version stays in the start menu to go back to.

- **JARVIS is compiled in a build step of its own**, so its compilers never reach the PC. Its window, voice and speech programs stay separate programs, because two of them are GPL. The AI model is not on the stick: it is big, and yours to pick.
- **One image has both desktops**, instead of a second image to build, test and update. XFCE with the X server is about 30 MB to download and 94 MB on the drive. They are all Fedora's own packages, unchanged; `os/linux/look/xfce.sh` lists them. Separate programs under the GPL or LGPL (the X server: MIT and alike), and none of their code is in LyfeOS's apps.
- **Agents get X11 on a VNC screen, not a second KDE.** It is the same in KDE and XFCE, needs 7 MB, and watching comes with it. The box is Flatpak's own (bubblewrap) with podman's network (pasta), both already in Bazzite.
- **Performance modes use what the system already has:** its power profiles, and its own "do not disturb" and "stay awake". KDE and the power service drop these by themselves when our program ends. There is no memory cleaner and no list of kernel tweaks, because nothing shows that they help. The two services that need an administrator can only be started and stopped, only by whoever sits at the PC, and take no settings.
- **scx_lavd (GPL-2.0) and LACT (MIT) are other people's programs.** The first is in Bazzite, unchanged. The second is not in LyfeOS and is downloaded only when asked.

## Updates

LyfeOS looks for an update every day, or when you press the button in **System Updater**. It installs beside the running system and starts being used at the next restart.

**When an update goes wrong, LyfeOS goes back by itself.** That is after three starts without a sign-in screen, or without getting that far, or after the first sign-in without a desktop for a minute and a half. If the PC hangs, turn it off and on again; the fourth start is the version from before. A message says that it happened.

**To go back yourself:** open System Updater, **Rollback Last Update**, then restart. No desktop to do that in? Restart, press the down arrow in the start menu, and pick the second LyfeOS.

Either way your files stay as they are, and LyfeOS skips that update and waits for the next one. Things set for the whole PC since the update, such as a new Wi-Fi password or a new account password, go back too. To get the skipped version after all, use Rollback Last Update once more.

### Restore points

Going back by itself is for updates. A restore point is for you: make one before you try something, and go back to it days or months later.

1. Open **Restore points** in the menu, type a name, and give your LyfeOS password.
2. To go back, open it again, pick the point, then **Go back and restart**.

| Goes back | Stays as it is today |
|---|---|
| The LyfeOS version, with its drivers and everything in it | Your files |
| Settings of the whole PC: Wi-Fi, printers, drives, services, what Linux is started with | Apps from the app store, Wine programs, Homebrew tools |
| | Accounts and passwords, wallpaper, bar and the settings of your apps |

- **It is not a backup.** Everything is on the same drive. Copy the files you can't lose somewhere else.
- **Changed your mind?** System Updater, **Rollback Last Update** brings back how it was before you went back, until the next update.
- **No sign-in screen?** If that comes from an update, LyfeOS goes back by itself. Otherwise pick the second LyfeOS in the start menu (there is one after the first update), and open Restore points there.
- **The point is from an older LyfeOS?** Then the version you left is skipped, like after any other way back, and the next one installs as usual.
- **Room:** a point takes about 13 MB while its LyfeOS version is in use, and can hold on to several GB once updates replaced that version. Delete the ones you don't need.

In a terminal, also without a desktop: `ls /var/lib/lyfeos/restore`, then `sudo /usr/libexec/lyfeos-restore go` and the number.

How updates work: Fedora's greenboot counts the starts after an update. `/usr/libexec/lyfeos-updates` tells it whether the screen came up, and stands between the updater and `bootc` to skip a version that this PC came back from. Starting Windows from our menu does not count as a try.

PCs get updates from `ghcr.io/heylyfe/lyfeos-linux:stable`. The workflow fills it only from `vibe/main`, and only when the virtual PC test passed. That image is public, like this repository: anyone can download it, and installed PCs need no account to update.

**New Bazzite fixes** reach PCs only when our image is built again. Today that is only after a merge into `vibe/main` that touches `os/linux`. The workflow also has a weekly build and a "Run workflow" button, but GitHub offers those only for the default branch, which is `main`, and the workflow is not there. Both start working when `vibe/main` becomes the default branch.

## Limits

- The welcome screen is English only. In XFCE, the browser shows in the bar from the next sign-in (it is in the menu right away). Unsloth and ComfyUI open, but fetch several GB more on their first start, and were never tried on a graphics card. WhatsApp and Teams are fan-made windows, because Meta and Microsoft make none for Linux. Tools from Homebrew only install for the PC's first account.
- Android has only run on the virtual PC, drawn by the processor. Radeon cards, games and video in it are untested. It is set up for the graphics card the screen is on; after changing the card, remove it and set it up again.
- JARVIS and Echo were tried with a made-up microphone and models on the processor, never with a real microphone, speakers or a Radeon. Gemma 4 12B loaded and answered there, but too slowly to plan for Echo; those plans were tried with a smaller Gemma.
- Agents: tried with a stand-in agent. The real Claude Code and Codex start in the box and find their screen, but nobody has signed in and given them work there. The box shares the kernel with your PC, so it is a strong wall, not a separate computer.
- Not tried on a real PC. Graphics card, games and anti-cheat are untested.
- Performance modes: no speed, noise or power use was measured, and the Radeon limit was only tried on a made-up card. LACT was not tried either. Updates may still download while you play.
- Move in from Windows has read a made-up Windows and a BitLocker drive from cryptsetup's tests, never a real Windows.
- Not tried beside a real Windows, only beside a drive laid out like one. Any drive with a Windows-style (NTFS) partition says "Has Windows on it".
- When Fedora brings a new installer version, the build may stop until `lyfeos.patch` fits it again.
- An update that shows a sign-in screen and a desktop counts as good, also when the picture is wrong or something else is broken. Only the first sign-in after the update's first start is watched, and only for KDE and XFCE.
- Restore points are only made by hand, and leave out how your desktop looks.
- Our image has no signature of its own yet; PCs trust the download from GitHub.
- UEFI PCs only (nearly every PC since 2012).
- Before telling other people about it: read Fedora's and Bazzite's rules about their names.
