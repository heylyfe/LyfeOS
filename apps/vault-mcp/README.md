# Vault MCP

Gives any AI app that speaks MCP (Claude Desktop, Mistral Vibe, Cursor,
LM Studio, ...) one shared "brain": your LyfeOS notes vault.

- Local only: the app starts `lyfeos-vault-mcp.exe` and talks to it over
  stdin/stdout. No network port, no cloud, no admin, per-user.
- Tools: `vault_search`, `vault_read`, `vault_links` (wikilinks +
  backlinks), `vault_list`. With writes on: `vault_inbox_create`,
  `vault_inbox_append`.
- Read-only by default. Writes only make new notes or append in `Inbox/`;
  nothing is ever overwritten or deleted.
- Hidden from agents: `Private/` and `Secrets/` folders, file names with
  password/secret/credential/api-key/.env/2fa/recovery-code/seed-phrase,
  notes with `private: true` or `ai: false` front matter, notes containing
  credential-looking text (private keys, GitHub/AWS/OpenAI/Anthropic/Slack/
  Google keys, `password: ...` lines), and your exclude list.

Setup: `lyfeos-vault-mcp connect claude` (or `connect vibe`), restart the
app. `lyfeos-vault-mcp connect` prints snippets for anything else.
Steps and checks: `docs/vault-mcp/OWNER-TEST.md`.

Settings (shared LyfeOS settings file, keys `vault_mcp.writes.enabled`,
`vault_mcp.root`, `vault_mcp.exclude`), until the Settings app has a page:

    lyfeos-vault-mcp config writes on|off
    lyfeos-vault-mcp config vault "D:\Notes"     (or: default)
    lyfeos-vault-mcp config exclude add Journal

Undo everything: `disconnect claude` / `disconnect vibe`, delete the exe and
`%APPDATA%\LyfeOS\VaultMCP` (rebuildable index cache).
