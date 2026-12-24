# The LyfeOS pack: one installer, pick your apps

**Status:** v1 layout and the `pack` build tool are in `apps/setup/pack`. Not run on Windows yet. Nothing in this file goes in Git except this document and the tool's source: no exes, no packs, no keys.

## What it is

One folder (zip it to share) that installs any mix of LyfeOS apps on a Windows PC, per user, with no admin prompt and no internet:

```text
LyfeOS-pack-<version>\
  setup.exe                         double-click this
  setup\release.json                signed (Ed25519, app-release-v1)
  setup\payload\bin\setup.exe
  setup\payload\bin\launch.exe      the stable per-app launcher
  setup\payload\catalogue.json      which apps exist, what they need, their features
  explorer\release.json
  explorer\payload\...
  storage\...                       one folder per app
```

This is exactly the "offline bundle" Setup already reads, plus a copy of `setup.exe` at the top so there is one obvious thing to open.

## How choosing works

1. Double-click `setup.exe`. Windows asks nothing (the exe carries an `asInvoker` manifest).
2. A numbered list of the apps in this pack that are not installed yet. Type numbers or names, or press Enter for all. Anything an app needs (Storage for Explorer, Setup itself) comes along automatically.
3. One review screen: each app, its version and size, the total disk space. One question: "Go ahead?".
4. A progress bar. Ctrl+C rolls everything back.
5. "Open Explorer now?".

Running a newer pack on a PC that already has LyfeOS apps first shows the update screen: every installed app with its old and new version, one question, then the Updater switches each one over (old version kept to go back to). `setup.exe update` does only that, and the Updates app does it in a window (`apps/updater/app`): it finds the newest `LyfeOS-pack-*` in `D:\LyfeOS\build` or Downloads, or you choose the folder, and it can take one app back to the version before. The first run on a fresh PC opens with the blooming rose and five questions (language, theme, code colours, startup picture, companion); see DESIGN.md.

Shell extras (context menu, Open with, start with Windows) are off by default and turned on per app later: `setup features explorer --on context-menu`. Running the pack again later adds more apps; already-installed ones are skipped. Scripted: `setup.exe install explorer search --yes`.

## Offline vs download

- v1 is offline only. Every app in the catalogue must be in the pack; planning stops with a plain message if a file is missing, before anything is written.
- Later (optional, never required): a "light" pack with only `setup`, where apps not in the folder are downloaded through the Updater's HTTPS source. The signed manifests already list a URL per file, so the same signature checks apply. This needs the release server first, so it is not built.

## Size

Estimates, not measured: `setup.exe` about 1 to 2 MB, `launch.exe` under 0.5 MB, each native Rust app a few MB to about 15 MB. A pack with every app is likely 50 to 150 MB unzipped, less zipped. AI models (LFM 3 1.7B is about 1 GB) are not in the pack; they stay with the model manager so nobody downloads them twice.

## Signing

Two separate signatures:

1. **Release signature (have it now, free).** Each app's `release.json` is signed with the LyfeOS Ed25519 release key. `setup.exe` has the public key compiled in (`LYFEOS_RELEASE_KEY`) and refuses anything not signed with it, through the Updater's own verifier. The secret key lives only on the build machine (suggested: `D:\LyfeOS\keys\release-key.txt`, never in Git, backed up offline). Losing it means a new key and a new setup.exe for everyone.
2. **Authenticode (later, paid).** Without it, Windows SmartScreen shows "Windows protected your PC" on first run (More info, then Run anyway). Signing `setup.exe` and `launch.exe` with a code-signing certificate removes that over time. It is a paid service, so it waits until Marie decides; nothing in the design depends on it.

## Build a pack (build machine, PowerShell)

The short way builds every windowed app, writes the catalogue from each app's `setup-component.json`, makes the key once and signs everything:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-pack.ps1
```

`scripts\build-release.ps1` turns that pack into the two downloads of a release: LyfeOS as an OS, and the add-ons for your own Windows ([USB.md](USB.md)).

By hand, step by step:

```powershell
# 0. Once: make the release key. Prints the LYFEOS_RELEASE_KEY value to use below.
cargo run --release --manifest-path apps/setup/pack/Cargo.toml -- keygen D:\LyfeOS\keys\release-key.txt

# 1. Build the installer and launcher with that public key.
$env:LYFEOS_RELEASE_KEY = "<64 hex digits from step 0>"
cargo build --release --manifest-path apps/setup/cli/Cargo.toml
cargo build --release --manifest-path apps/setup/launcher/Cargo.toml

# 2. Lay out Setup's own payload.
$p = "D:\LyfeOS\build\payload-setup"
New-Item -ItemType Directory -Force "$p\bin" | Out-Null
Copy-Item apps/setup/cli/target/release/setup.exe "$p\bin\"
Copy-Item apps/setup/launcher/target/release/launch.exe "$p\bin\"
Copy-Item <your catalogue.json> "$p\catalogue.json"   # format: docs/setup/DESIGN.md

# 3. Sign each payload into an empty pack folder (Setup first: it also copies setup.exe to the top).
$pack = "D:\LyfeOS\build\LyfeOS-pack-1.0.0"
$key  = "D:\LyfeOS\keys\release-key.txt"
cargo run --release --manifest-path apps/setup/pack/Cargo.toml -- add $key $pack setup 1.0.0 $p
cargo run --release --manifest-path apps/setup/pack/Cargo.toml -- add $key $pack explorer 1.0.0 D:\LyfeOS\build\payload-explorer
# ...one line per app

# 4. Zip it to share.
Compress-Archive $pack "$pack.zip"
```

`pack add` refuses to overwrite an existing app folder or key, rejects links in a payload, and checks every signature with the Updater's verifier before writing. `--url-base https://...` sets the download URLs recorded for the future download option; the default is a placeholder.

## v2: a single `LyfeOS-Setup.exe`

When one file matters more than one folder:

- Put the pack inside `setup.exe` as a PE resource at build time, then Authenticode-sign the result, so the signature covers the apps too (data appended after the end of a signed exe is not covered).
- Read app files straight from the resource instead of unpacking to `%TEMP%`: no temp folder, nothing to clean after success, failure or cancel. This needs Setup's bundle reads to go through a small "media" trait instead of plain paths.
- Same picker, same review, same journal and rollback.

Not built yet because the folder pack already gives one obvious thing to double-click, and v2 only pays off once Authenticode signing exists.

## Does every app open?

`scripts/open-apps.ps1` opens every installed app, takes a picture of its window, and writes a table: time until the window shows, memory, and how often the app wakes up when nobody touches it. GitHub runs it on a fresh Windows for each pull request that changes an app (`.github/workflows/open-apps.yml`, free for a public repository). The pictures are in the run, under **Artifacts**. That Windows is a server version without a graphics card, so a real PC is still the last test.
