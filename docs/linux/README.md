# LyfeOS for Linux

A Linux system of our own: Bazzite (KDE Plasma, Steam, AMD drivers) under the LyfeOS name. The LyfeOS apps are not in it yet.

## Try it on a spare SSD

**The installer erases the drive you pick. Use a spare SSD, and unplug the drive with Windows first.**

1. Open the newest green run of [Linux image](https://github.com/heylyfe/LyfeOS/actions/workflows/linux-image.yml) and download `LyfeOS-iso` at the bottom. Unzip it.
2. Write `LyfeOS.iso` to an empty USB stick of 16 GB or more with [Fedora Media Writer](https://fedoraproject.org/workstation/download) ("Select .iso file").
3. Restart the PC, open its boot menu (often F8, F11 or F12) and pick the stick.
4. The installer opens by itself. Pick the language, the spare SSD, and a name with a password. Press install, then restart and take the stick out.
5. Only with Secure Boot on: a blue screen appears once. With the arrow keys and Enter, choose **Enroll MOK**, **Continue**, **Yes**, type `lyfeos` (nothing shows while you type), and choose **Reboot**. This trusts Bazzite's kernel. Secure Boot stays on.

Picked "Continue boot" by mistake, and now it says `bad shim signature`? Turn Secure Boot off in the BIOS, start LyfeOS, run `ujust enroll-secure-boot-key` in the terminal, turn Secure Boot on again, and do step 5 with the password `universalblue`.

There is no browser yet. Open **Bazaar** (the app store) and get one. Steam is in the menu.

## How it is made

| File | What it does |
|---|---|
| `os/linux/Containerfile`, `build.sh` | The system: Bazzite `stable`, our name, and nothing that opens by itself |
| `os/linux/look/` | The look (its own work, made in a separate pull request) |
| `os/linux/installer/` | What runs from the stick: the system plus Fedora's installer |
| `os/linux/make-iso.sh` | Builds both and writes the ISO. Needs Linux, root and 45 GB |
| `os/linux/test-iso.sh` | Installs the ISO on a virtual PC with Secure Boot on, starts it and takes pictures |
| `.github/workflows/linux-image.yml` | Runs all of it on GitHub for every change |

Decisions, and why:

- **Bazzite's kernel stays.** It is made for games, and it is signed. The stick itself starts with Fedora's kernel, because every Secure Boot PC already trusts that one.
- **`ID=bazzite` stays** in `/usr/lib/os-release`, and so does the image name in Bazzite's own info file. Boot files and Bazzite's scripts look them up.
- **The whole system is on the stick**, so installing needs no internet.
- **An update replaces the whole system at once**, and the last version stays in the start menu to go back to.

## Updates

Installed PCs look for updates at `ghcr.io/heylyfe/lyfeos-linux:stable`. The workflow fills it only after a merge into `vibe/main`, and only when the virtual PC test passed.

GitHub makes that package private at first. Until the owner makes it public, installed PCs keep working but get no updates: [Packages](https://github.com/heylyfe?tab=packages) > `lyfeos-linux` > Package settings > Change visibility > Public.

## Limits

- Not tried on a real PC. Graphics card, games and anti-cheat are untested.
- Bazzite's fixes arrive only when our image is built again, which is on a merge or by hand (Actions > Linux image > Run workflow builds a stick, but does not publish). A daily build needs the workflow on `main`.
- Our image has no signature of its own yet; PCs trust the download from GitHub.
- UEFI PCs only (nearly every PC since 2012).
- Before giving it to other people: read Fedora's and Bazzite's rules about their names.
