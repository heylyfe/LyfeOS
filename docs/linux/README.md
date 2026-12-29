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

There is no browser yet. Open **Bazaar** (the app store) and get one. Steam is in the menu.

## How it is made

| File | What it does |
|---|---|
| `os/linux/Containerfile`, `build.sh` | The system: Bazzite `stable`, our name, and nothing that opens by itself |
| `os/linux/look/` | The look (its own work, made in a separate pull request) |
| `os/linux/installer/` | What runs from the stick: the system plus Fedora's installer |
| `os/linux/installer/webui/` | Our changes to the installer's pages (the look, the desktop choice, the drive steps, simpler words), as a patch on Fedora's source |
| `os/linux/make-iso.sh` | Builds both and writes the ISO. Needs Linux, root and 45 GB |
| `os/linux/test-iso.sh` | Installs the ISO on a virtual PC with Secure Boot on, starts it and takes pictures: once on an empty drive with XFCE, once with KDE beside a made-up Windows (`test-windows-drive.sh`), whose files must all be the same afterwards |
| `os/linux/updates/` | What makes a bad update undo itself |
| `os/linux/test-updates.sh` | Part of the test above: gives the virtual PC good and broken updates (`test-pc.sh` is what both share) |
| `.github/workflows/linux-image.yml` | Runs all of it on GitHub for every change |

Decisions, and why:

- **Bazzite's kernel stays.** It is made for games, and it is signed. The stick itself starts with Fedora's kernel, because every Secure Boot PC already trusts that one.
- **`ID=bazzite` stays** in `/usr/lib/os-release`, and so does the image name in Bazzite's own info file. Boot files and Bazzite's scripts look them up.
- **The installer never picks a drive or "Erase" for you** when there is something to lose. Our pages are English only for now.
- **The whole system is on the stick**, so installing needs no internet.
- **An update replaces the whole system at once**, and the last version stays in the start menu to go back to.

- **One image has both desktops**, instead of a second image to build, test and update. XFCE with the X server is about 30 MB to download and 94 MB on the drive. They are all Fedora's own packages, unchanged; `os/linux/look/xfce.sh` lists them. Separate programs under the GPL or LGPL (the X server: MIT and alike), and none of their code is in LyfeOS's apps.

## Updates

LyfeOS looks for an update every day, or when you press the button in **System Updater**. It installs beside the running system and starts being used at the next restart.

**When an update goes wrong, LyfeOS goes back by itself.** That is after three starts without a sign-in screen, or without getting that far, or after the first sign-in without a desktop for a minute and a half. If the PC hangs, turn it off and on again; the fourth start is the version from before. A message says that it happened.

**To go back yourself:** open System Updater, **Rollback Last Update**, then restart. No desktop to do that in? Restart, press the down arrow in the start menu, and pick the second LyfeOS.

Either way your files stay as they are, and LyfeOS skips that update and waits for the next one. Things set for the whole PC since the update, such as a new Wi-Fi password or a new account password, go back too. To get the skipped version after all, use Rollback Last Update once more.

How it works: Fedora's greenboot counts the starts after an update. `/usr/libexec/lyfeos-updates` tells it whether the screen came up, and stands between the updater and `bootc` to skip a version that this PC came back from. Starting Windows from our menu does not count as a try.

PCs get updates from `ghcr.io/heylyfe/lyfeos-linux:stable`. The workflow fills it only from `vibe/main`, and only when the virtual PC test passed. That image is public, like this repository: anyone can download it, and installed PCs need no account to update.

**New Bazzite fixes** reach PCs only when our image is built again. Today that is only after a merge into `vibe/main` that touches `os/linux`. The workflow also has a weekly build and a "Run workflow" button, but GitHub offers those only for the default branch, which is `main`, and the workflow is not there. Both start working when `vibe/main` becomes the default branch.

## Limits

- Not tried on a real PC. Graphics card, games and anti-cheat are untested.
- Not tried beside a real Windows, only beside a drive laid out like one. Any drive with a Windows-style (NTFS) partition says "Has Windows on it".
- When Fedora brings a new installer version, the build may stop until `lyfeos.patch` fits it again.
- An update that shows a sign-in screen and a desktop counts as good, also when the picture is wrong or something else is broken. Only the first sign-in after the update's first start is watched, and only for KDE and XFCE.
- Our image has no signature of its own yet; PCs trust the download from GitHub.
- UEFI PCs only (nearly every PC since 2012).
- Before telling other people about it: read Fedora's and Bazzite's rules about their names.
