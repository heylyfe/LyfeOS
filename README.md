<!-- Pictures: docs/readme. Each has a light and a dark version, and GitHub shows the one that fits the reader. -->
<p align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/banner-dark.webp"><img alt="LyfeOS. Windows but Lyfed up. A woodblock print of a mountain, the sea and a small boat, with the LyfeOS launcher in front" src="docs/readme/banner-light.webp" width="100%"></picture></p>

<p align="center">
<b>31 small apps with one calm, Japanese-inspired look, on the Windows 11 you know.</b><br>
Your games, drivers and updates stay as they are.
</p>

<p align="center">
<a href="#get-lyfeos"><b>Get LyfeOS</b></a> &nbsp;·&nbsp;
<a href="#look-around">Look around</a> &nbsp;·&nbsp;
<a href="#every-app">Every app</a> &nbsp;·&nbsp;
<a href="#what-is-new-and-how-to-test-it">What is new</a> &nbsp;·&nbsp;
<a href="#what-is-tested">What is tested</a> &nbsp;·&nbsp;
<a href="#build-with-us">Build with us</a>
</p>

> [!IMPORTANT]
> **LyfeOS is early, and there is no ready-made download yet.** You can build it yourself today with the steps below. It has never run on a real home PC, only on test machines, so try it on a PC you can afford to break, and back up first.

## Look around

<table>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/weather-dark.webp"><img alt="The Weather app: a woodblock print of a mountain and the sea beside the forecast for Paris" src="docs/readme/weather-light.webp" width="100%"></picture><br><b>Weather</b><br>The picture is a small woodblock print, drawn in code. It follows the sky and the time of day in your city.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/mail-dark.webp"><img alt="The Mail app with a made-up inbox" src="docs/readme/mail-light.webp" width="100%"></picture><br><b>Mail</b><br>Gmail, iCloud, Yahoo and other IMAP accounts together, sorted into tabs.</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/settings-dark.webp"><img alt="The Settings app with its list of pages" src="docs/readme/settings-light.webp" width="100%"></picture><br><b>Settings</b><br>The Windows settings people really use, on one list. Changed your mind? Press Undo.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/widgets-dark.webp"><img alt="The Widgets app: clock, weather, calendar, this PC and a lucky cat" src="docs/readme/widgets-light.webp" width="100%"></picture><br><b>Widgets</b><br>They sit on the desktop behind your windows. Make your own from a small text file.</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/calculator-dark.webp"><img alt="The Calculator app with a paper strip of past answers" src="docs/readme/calculator-light.webp" width="100%"></picture><br><b>Calculator</b><br>Shows the answer while you type and keeps the paper strip.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/clock-dark.webp"><img alt="The Clock app counting 25 minutes" src="docs/readme/clock-light.webp" width="100%"></picture><br><b>Clock</b><br>A 25-minute focus timer, a stopwatch, alarms and world time.</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/launcher-dark.webp"><img alt="The Launcher finding the Calendar app" src="docs/readme/launcher-light.webp" width="100%"></picture><br><b>Launcher</b><br><kbd>Ctrl</kbd> + <kbd>Space</kbd>, type a few letters, press Enter. It does sums too.</td>
<td width="50%" valign="top"><img alt="The Launcher with a waving cat drawn in letters, saying Nothing found" src="docs/readme/lucky-cat.webp" width="100%"><br><b>Nothing found</b><br>There is a cat for that.</td>
</tr>
</table>

<sub>These are real windows with made-up mail and events. Most were taken while running LyfeOS on Linux through Wine, the light Widgets picture on Windows.</sub>

## Get LyfeOS

There are two ways to use it:

| | **Apps on your Windows** | **LyfeOS on a USB stick** |
|---|---|---|
| What you get | The apps, next to everything you have | A fresh Windows 11 with LyfeOS already in it |
| Your files | Stay where they are | **The drive you choose is erased** |
| Administrator rights | Only to turn off Windows tracking | Needed |
| Going back | Uninstall it like any app | Install Windows again |
| Good for | Trying it out | A spare PC or drive |

### Apps on your Windows

You need Windows 11 on a normal Intel or AMD PC (not ARM), and about 15 GB of free space while it builds.

**1. Install the tools.** Open PowerShell and paste this. Windows asks for permission for the last one.

```powershell
winget install --id Git.Git -e
winget install --id Rustlang.Rustup -e
winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```

**2. Download and build LyfeOS.** Close PowerShell, open it again and paste this. The first build is long, so leave it running.

```powershell
git clone -b vibe/main https://github.com/heylyfe/LyfeOS C:\LyfeOS\source
cd C:\LyfeOS\source
powershell -ExecutionPolicy Bypass -File scripts\build-pack.ps1 -Out C:\LyfeOS\build -Key C:\LyfeOS\keys\release-key.txt
```

**3. Install it.** Double-click `setup.exe` in `C:\LyfeOS\build\LyfeOS-pack-0.1.0`. A rose opens, asks a few questions, and you pick the apps you want.

<p align="center"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/readme/rose-still.webp"><img alt="A pink rose made of letters grows, blooms and blows away, and LyfeOS appears in gold" src="docs/readme/rose.gif" width="640"></picture></p>

- **"Windows protected your PC"?** The apps have no paid signature yet. Press **More info**, then **Run anyway**. If Smart App Control is on, it can block them.
- **Only want a look?** This opens two apps without installing them, and cleans up afterwards:

  ```powershell
  C:\LyfeOS\build\LyfeOS-pack-0.1.0\setup.exe try notes calculator
  ```

- **Had enough?** Windows Settings, Apps, Installed apps, LyfeOS, Uninstall. Files you made stay.

### LyfeOS on a USB stick

> [!CAUTION]
> Installing from the stick erases the drive you choose. This way has only been tried in parts, in virtual machines, and never from start to finish on a real PC.

You need a USB stick of 16 GB and 25 GB of free space. Do steps 1 and 2 above first, then:

1. Make the stick maker, in the same PowerShell window:

   ```powershell
   powershell -ExecutionPolicy Bypass -File scripts\build-release.ps1 -Version 0.1.0 -Out C:\LyfeOS\build
   ```

2. Make a normal Windows stick with Microsoft's [Media Creation Tool](https://www.microsoft.com/software-download/windows11).
3. Unzip `C:\LyfeOS\build\release-0.1.0\LyfeOS-0.1.0.zip` and double-click **Make LyfeOS stick**.
4. Back up your PC, start it from the stick, and follow Windows Setup.

The [full guide](docs/setup/USB.md) covers backing up, the boot menu, what is removed and how to go back.

### When the first release is out

You will skip the building. The [Releases page](https://github.com/heylyfe/LyfeOS/releases) is empty today. Later it will have two files:

| File | For |
|---|---|
| `LyfeOS-Windows-addons-<version>.zip` | The apps, for the Windows you have. Unzip it and double-click `setup.exe` |
| `LyfeOS-<version>.zip` | The stick maker, for LyfeOS as the system of a PC |

## Every app

<table>
<tr>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/explorer.svg" width="56" alt=""><br><b>Explorer</b><br><sub>Your files, in tabs</sub></td>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/search.svg" width="56" alt=""><br><b>Search</b><br><sub>Finds apps, files and settings</sub></td>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/storage.svg" width="56" alt=""><br><b>Storage</b><br><sub>A map of what fills your drive</sub></td>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/archive.svg" width="56" alt=""><br><b>Archive</b><br><sub>Opens and makes zip files</sub></td>
</tr>
<tr>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/preview.svg" width="56" alt=""><br><b>Preview</b><br><sub>A quick look inside a file</sub></td>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/clipboard.svg" width="56" alt=""><br><b>Clipboard</b><br><sub>What you copied before</sub></td>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/screenshot.svg" width="56" alt=""><br><b>Screenshot</b><br><sub>Capture, mark and pin</sub></td>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/sketch.svg" width="56" alt=""><br><b>Sketch</b><br><sub>Paint with layers and brushes</sub></td>
</tr>
<tr>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/mail.svg" width="56" alt=""><br><b>Mail</b><br><sub>Every inbox in one window</sub></td>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/calendar.svg" width="56" alt=""><br><b>Calendar</b><br><sub>Events as plain files</sub></td>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/clock.svg" width="56" alt=""><br><b>Clock</b><br><sub>Timers, alarms, world time</sub></td>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/weather.svg" width="56" alt=""><br><b>Weather</b><br><sub>Do you need an umbrella?</sub></td>
</tr>
<tr>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/notes.svg" width="56" alt=""><br><b>Notes</b><br><sub>Sticky notes in Markdown</sub></td>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/notepad.svg" width="56" alt=""><br><b>Notepad</b><br><sub>A text editor with a notes vault</sub></td>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/calculator.svg" width="56" alt=""><br><b>Calculator</b><br><sub>Everyday, scientific, programmer</sub></td>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/media.svg" width="56" alt=""><br><b>Media</b><br><sub>Photos, music and video</sub></td>
</tr>
<tr>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/launcher.svg" width="56" alt=""><br><b>Launcher</b><br><sub>Type what you need</sub></td>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/control-centre.svg" width="56" alt=""><br><b>Control Centre</b><br><sub>Sound, Wi-Fi and modes</sub></td>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/settings.svg" width="56" alt=""><br><b>Settings</b><br><sub>Windows settings with an Undo</sub></td>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/widgets.svg" width="56" alt=""><br><b>Widgets</b><br><sub>Clock, weather and a lucky cat</sub></td>
</tr>
<tr>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/workspaces.svg" width="56" alt=""><br><b>Workspaces</b><br><sub>Brings your windows back</sub></td>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/game-library.svg" width="56" alt=""><br><b>Game Library</b><br><sub>Every launcher on one wall</sub></td>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/automation.svg" width="56" alt=""><br><b>Automation</b><br><sub>Do it once, then replay it</sub></td>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/helper.svg" width="56" alt=""><br><b>Helper</b><br><sub>One tray icon, every hotkey</sub></td>
</tr>
<tr>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/packages.svg" width="56" alt=""><br><b>Packages</b><br><sub>A store for free apps</sub></td>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/updates.svg" width="56" alt=""><br><b>Updates</b><br><sub>Keeps LyfeOS fresh, or goes back</sub></td>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/recovery.svg" width="56" alt=""><br><b>Recovery</b><br><sub>Snapshots of your LyfeOS data</sub></td>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/network.svg" width="56" alt=""><br><b>Network</b><br><sub>Why is the internet slow?</sub></td>
</tr>
<tr>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/browser-setup.svg" width="56" alt=""><br><b>Browser setup</b><br><sub>Brave, without the extras</sub></td>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/review.svg" width="56" alt=""><br><b>Review</b><br><sub>Checks what an AI changed</sub></td>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/lyfeos.svg" width="56" alt=""><br><b>Session</b><br><sub>Connects the apps, no window</sub></td>
<td align="center" valign="top" width="25%"><img src="crates/design-tokens/art/logos/setup.svg" width="56" alt=""><br><b>Setup</b><br><sub>Installs and removes it all</sub></td>
</tr>
</table>

**Also in the works:** JARVIS, a voice assistant that can run on your own PC, with a pixel pet that shows what it is doing. It is in the code, but not in the installer yet.

<p align="center"><img alt="The JARVIS pill: a pixel cat listens, thinks, speaks and is done" src="docs/readme/companion.webp" width="396"></p>

## What is new, and how to test it

<<<<<<< HEAD
**JARVIS and Echo, 31 December 2026.** Echo is the part that uses the mouse and keyboard for you. Everything below is new in the code. **None of it has been tried on a real home PC, a real microphone or a real graphics card.**
=======
**JARVIS and Echo, 29 to 31 December 2026.** Echo is the part that uses the mouse and keyboard for you. Everything below is new in the code. **None of it has been tried on a real home PC, a real microphone or a real graphics card.**
>>>>>>> 78a2ac6bce0e99b27ee534e9301801f27504ca7e

| New | What it does |
|---|---|
| **Stop Echo at once** | <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>Shift</kbd> + <kbd>E</kbd> freezes its mouse and keyboard in any app. It stays frozen until you press Resume on the pill |
| **Fewer wrong steps** | "Hello" no longer starts a job for Echo. "Can you open Paint?" works like "open Paint". A yes or no with nothing to answer gets a plain reply |
| **No stuck Echo** | If Echo closes in the middle of a job, JARVIS drops that job and takes the next one |
| **A card after a long job** | A task of 30 seconds or more ends with a card that lists what Echo did, with **Undo last action** |
| **Echo notices it is stuck** | It stops when it repeats the same click, goes back and forth, or nothing changes on screen |
| **Download the AI in Settings** | JARVIS, "What JARVIS thinks with": pick a model, then download it and its engine. A stopped download goes on later |
| **Choose what JARVIS hears with** | JARVIS, "What JARVIS hears with": Cohere Transcribe 2 Nano is the usual one, and there are three others and TinyASR. In a test with 320 real commands Nano got 189 fully right, TinyASR 141 |
| **JARVIS hears better** | The first words are no longer cut off, a question no longer answers an old "are you sure?", and an unplugged microphone comes back by itself |

**1. Run the automatic tests.** Needs no microphone, model or AI. For an AI agent, this is the place to start:

```powershell
foreach ($crate in 'crates/ai-downloads', 'crates/hotkeys', 'services/voice', 'services/voice-tinyasr',
    'services/voice-transcribe',
    'apps/jarvis', 'apps/jarvis-pill', 'apps/jarvis-host', 'apps/desktop-agent', 'apps/settings', 'apps/settings/app') {
  cargo test --locked --manifest-path "$crate/Cargo.toml"
  if ($LASTEXITCODE) { Write-Host "FAILED: $crate" -ForegroundColor Red }
}
```

You should see no red line.

**2. Test the download.** This opens Settings:

```powershell
cargo run --locked --release --manifest-path apps/settings/app/Cargo.toml
```

1. Open **JARVIS** and find "What JARVIS thinks with".
2. Pick Qwen3 0.6B, the smallest (397 MB), and press **Download**.
3. Press **Stop** halfway, close Settings and open it again. You should see **Go on**, and it continues from there.
4. Download the engine too (31 MB). Both rows should say "On this PC".
5. Under "What JARVIS hears with", press **Download** at Cohere Transcribe 2 Nano (528 MB). The voice detector comes with it.

The files are in `%LOCALAPPDATA%\LyfeOS\AI`. **Remove** deletes them.

**3. Test it with your voice.** Follow [JARVIS with a downloaded model](docs/jarvis/HOST.md#10-the-model-from-settings) and [stop, card and loops](docs/desktop-agent/VOICE-CONTROL.md#stop-key-card-and-loops).

> [!NOTE]
> **For an AI agent on the PC:** ask the owner before a download, before you use the microphone, and before Echo gets the mouse. Test on an empty Notepad window, never in a game. Report what you saw, and say which steps you did not run.

## Small and quiet

GitHub's Windows machine builds LyfeOS, installs it and opens every app. On 24 December 2026:

- Half of the 25 windows opened in **under 0.1 seconds**, and all but one in under 0.3.
- 25 of the 29 programs it could measure used **less than 4 MB** of memory with an empty window. The largest, Packages, used 22 MB.

That is a server with nothing else to do. A home PC with your own files in the apps will differ. You can see [the run](https://github.com/heylyfe/LyfeOS/actions/runs/51526594213) or [measure it yourself](scripts/open-apps.ps1).

## What stays Windows

LyfeOS is not a hacked Windows. Defender, Windows Update, Secure Boot, TPM, drivers, the Store and Xbox stay as Microsoft made them. There are no kernel changes, nothing is injected into games, and there are no "RAM cleaners". On your own Windows, Setup asks before it turns off tracking or removes extras such as Copilot. The USB stick does both for you. Settings turns tracking on again, and the extras are still in the Store.

## What is tested

| | |
|---|---|
| ✅ | The apps build and install on GitHub's Windows machine, and 25 of them open their window there |
| ✅ | A Windows changed by the stick maker starts in a virtual machine, with Secure Boot and TPM, and opens Setup by itself |
| ⏳ | Clipboard and Preview need a graphics driver, so they could not open there |
| ⏳ | Everyday use on a real PC, real mailboxes, games and anti-cheat |
| ⏳ | A full install from the USB stick |

## Build with us

The code is in Rust and lives on the [`vibe/main`](https://github.com/heylyfe/LyfeOS/tree/vibe/main) branch.

- **Where it is going:** [roadmap](ROADMAP.md), [design](docs/DESIGN.md), [architecture](docs/ARCHITECTURE.md)
- **What is in it now:** [list of changes](docs/VIBE-MAIN.md), [wiki](docs/wiki/index.md)
- **Before you change something:** [contributing](CONTRIBUTING.md), and [AGENTS.md](AGENTS.md) for AI agents
- **Testing on a real PC:** [first-day checklist](docs/FIRST-DAY.md), [Clipboard and Notepad](docs/OWNER-PC-CLIPBOARD-NOTEPAD.md), [Clipboard and Archive](docs/OWNER-PC-CLIPBOARD-ARCHIVE.md)
- **Other people's work we use:** [third-party list](docs/THIRD_PARTY.md)

LyfeOS as a whole has no licence yet. LyfeOS is not made by or connected to Microsoft.
