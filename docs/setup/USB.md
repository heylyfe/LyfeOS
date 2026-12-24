# LyfeOS on a USB stick

Installs LyfeOS as the system of a PC. It is Windows 11 underneath, from your own Microsoft download, so games, anti-cheat, drivers and updates keep working.

**Status:** first version. Tried in a virtual machine with trial Windows 11, never on a real PC. What was tried is in the pull request.

## Make the stick (needs a Windows PC)

1. Take a USB stick of 16 GB. Everything on it will be erased in the next step.
2. Open [Microsoft's Windows 11 page](https://www.microsoft.com/software-download/windows11), run the **Media Creation Tool** and choose **USB flash drive**.
3. Unzip `LyfeOS-<version>.zip` and double-click **Make LyfeOS stick**. Say yes to Windows, check the drive letter, and type `y`. It needs 25 GB free on the PC for a while.

## Install

1. **Back up the PC.** Installing erases the drive you choose. In LyfeOS, open **Recovery**, press **Move to a new Windows**, then **Copy to a drive**. Use another drive than the stick.
2. Plug the stick in, restart, and open the boot menu (often F8, F11 or F12). Choose the stick.
3. Follow Windows Setup. You choose the drive yourself. LyfeOS never chooses one.
4. Sign in. The flower opens, asks your language, colours and pet, and installs the apps.
5. If the drive with your things is plugged in, a window offers to put them back.
6. Restart once.

## What is different from plain Windows

- **Gone:** Copilot, Widgets, News, Microsoft 365 (the advert app, not Word or Excel), Teams, Clipchamp, To Do, Solitaire, Feedback Hub, Power Automate and Dev Home. Each is still in the Store.
- **Off:** usage data, web results in the Start menu, activity history, sharing updates with other PCs, adverts, and Store apps in the background. Settings, Privacy and Apps turn each one on again.
- **In:** every LyfeOS app in the pack. Session, Helper and Launcher start with Windows.
- **As Microsoft made it:** Defender, Windows Update, Recovery, Secure Boot, TPM, drivers, Store, Xbox, OneDrive, Edge, the licence check and the sign-in with a Microsoft account.

To go back, make the stick again with the Media Creation Tool and install from it.

## How it works

`os/make-stick.ps1` works on the image with Windows' own DISM commands:

1. Takes one edition out of the stick's `install.esd`: the same edition as the PC it runs on, or the one given with `-Edition`.
2. Removes the extras from the image, so new users do not get them. The list is the one of Settings (`apps/settings/app/tests/os_image.rs` compares them).
3. Writes the same policies as Settings into the image, and switches off the `DiagTrack` service.
4. Copies the signed pack to `C:\Program Files\LyfeOS`, where only an administrator can change it.
5. Adds the drivers of this PC's own Wi-Fi and network cards, when Windows did not bring them itself, so the new Windows has internet at the first sign-in. Make the stick on the PC you will install, or leave them out with `-NoDrivers`. Not tried yet on a PC that needs one.
6. Adds `setup.exe install --fresh` to the `RunOnce` list of new users. It runs as the person, not as administrator. Each new account on the PC gets it.
7. Writes the image back as `install.wim`, or as `install.swm` parts when it is larger than 3.8 GB, because the stick is FAT32, which holds files up to 4 GB ([Microsoft's way](https://learn.microsoft.com/en-us/windows-hardware/manufacture/desktop/split-a-windows-image--wim--file-to-span-across-multiple-dvds?view=windows-11)).

The stick is not touched before the new image is finished. The boot files are never touched, so Secure Boot works as before. There is no answer file, so nothing can choose a drive or skip a question.

Compared with [tiny11builder](https://github.com/ntdevlabs/tiny11builder) (no licence file, so ideas only, no code): the same idea of removing apps from the image and editing its registry. Not taken: skipping the TPM, Secure Boot and Microsoft account checks, and removing Edge, OneDrive, Recovery or Windows Update.

## A release

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-release.ps1 -Version 0.1.0
```

makes two downloads and their checksums in `D:\LyfeOS\build\release-0.1.0`:

| File | For |
|---|---|
| `LyfeOS-0.1.0.zip` | the OS: this stick maker with the pack inside |
| `LyfeOS-Windows-addons-0.1.0.zip` | the apps only, for the Windows you already have |

Neither holds Windows files, which may not be handed out. The script publishes nothing.

## Known limits

- The LyfeOS programs have no paid signature yet. If Smart App Control is on in the new Windows, it can block them.
- Windows on ARM is not supported.
