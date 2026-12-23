# Decision 0010: LyfeOS as an OS is a changed Windows stick

Status: draft PR #172, 2026-12-23. Replaces the "no OS changes yet" of [decision 0002](0002-no-os-changes-yet.md) for the stick only. The apps still install without administrator rights.

- [owner] On 2026-12-23 the owner asked for an OS to install, before PC check B, and chose the tiny11 way: a script slims Microsoft's own Windows download. Each release has the OS and the add-ons for an existing Windows.
- Decision: the script changes the image on a Media Creation Tool stick with DISM. No answer file, no ISO tool, no formatting, no Windows files in Git or in a release. Reasons and limits: [docs/setup/USB.md](../../setup/USB.md).
- Kept: Defender, Update, Recovery, Edge, OneDrive, Store, Xbox, and the TPM, Secure Boot and Microsoft account checks.
- [open] A real PC, activation, anti-cheat and Smart App Control (`docs/setup/OWNER-TEST.md`, Part I).
