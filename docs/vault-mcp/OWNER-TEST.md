# Vault MCP: owner test (Windows)

Nothing here has run on Windows yet. Linux tests and a Windows
cross-compile check passed; these steps are the first real run.

## 1. Build (once)

```powershell
cd <your LyfeOS checkout>\apps\vault-mcp
cargo build --release
mkdir "$env:LOCALAPPDATA\LyfeOS\bin" -Force
copy target\release\lyfeos-vault-mcp.exe "$env:LOCALAPPDATA\LyfeOS\bin\"
cd "$env:LOCALAPPDATA\LyfeOS\bin"
```

## 2. Check it finds your vault

```powershell
.\lyfeos-vault-mcp.exe connect
```

Expect `Vault: ...\Documents\LyfeOS Notes (N notes)`. If your Documents
folder is in OneDrive or the vault is elsewhere:
`.\lyfeos-vault-mcp.exe config vault "C:\path\to\vault"`.

## 3. Connect Claude Desktop

```powershell
.\lyfeos-vault-mcp.exe connect claude
```

Quit Claude Desktop fully (tray icon > Quit) and reopen. Ask: "Search my
vault for LyfeOS and summarise what you find." Claude should call
`vault_search` then `vault_read`.

## 4. Connect Mistral (Vibe CLI)

```powershell
.\lyfeos-vault-mcp.exe connect vibe
vibe
```

In Vibe type `/mcp lyfeos_vault`: four tools should be listed. Ask the same
question. (Le Chat on the web only takes remote HTTP connectors, so it can't
start a local program; Vibe or any desktop MCP app can.)

## 5. Other apps

Paste the JSON that `connect` prints into the app's MCP config.

## 6. Check the guard rails

1. Make `Private\test.md` containing `LyfeOS`. Search for LyfeOS: it must
   not appear.
2. Ask the agent to create a note: it must refuse (writes are off).
3. `.\lyfeos-vault-mcp.exe config writes on`, restart the app, ask again:
   a new file appears in `Inbox\` named `<date>-agent-<title>.md`.
4. `.\lyfeos-vault-mcp.exe config writes off` afterwards if you like.

## Undo

```powershell
.\lyfeos-vault-mcp.exe disconnect claude
.\lyfeos-vault-mcp.exe disconnect vibe
```

Each change left a `.lyfeos-backup` copy next to the config file. Then
delete the exe and `%APPDATA%\LyfeOS\VaultMCP`.
