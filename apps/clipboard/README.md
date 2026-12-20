# Clipboard

Standalone, local-only text clipboard history for Windows 11, with a platform-neutral Rust core and a headless CLI. It has no network client, telemetry, updater, account, or background service. No upstream application code was imported.

## Defaults

| Setting | Default |
|---|---|
| Capture | Text only, on demand |
| History size | 100 entries |
| Age retention | 30 days |
| Maximum entry size | 64 KiB of UTF-8 text |
| Maximum total text | 1 MiB |
| Duplicates | Exact duplicates suppressed |
| Sensitive filter | Enabled |
| Encryption | Disabled; opt-in with a passphrase |
| Storage | Per-user local application-data directory |

Age, count, and total-byte retention are enforced whenever the CLI loads or captures history; the per-entry size limit is enforced on capture. Oldest entries are evicted first. There is no resident process to expire files while the app is not running. CLI stdin and the Windows backend each cap input at 16 MiB before policy checks.

The default excluded applications are 1Password, Bitwarden, Dashlane, Enpass, Keeper, KeePass, KeePassXC, LastPass, NordPass, Password Safe, Proton Pass, Pwsafe, RoboForm, and Zoho Vault. Matching ignores case, executable paths, and a trailing `.exe`. Use `allow-app` to remove a default or `exclude-app` to add a custom process name.

## Build and verify

The crate is independent of any parent Cargo workspace. Rust 1.85 or newer is declared in `Cargo.toml`; current verification used Rust 1.100.1.

```sh
cd apps/clipboard
cargo test --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
rustup target add x86_64-pc-windows-msvc
cargo check --locked --all-targets --target x86_64-pc-windows-msvc
cargo clippy --locked --all-targets --target x86_64-pc-windows-msvc -- -D warnings
```

The Windows checks compile the Win32 backend but do not replace runtime testing on Windows 11.

## CLI

Run commands from `apps/clipboard`. The global `--file` option overrides the history path. `CLIPBOARD_HISTORY_FILE` can also set that path.

```sh
cargo run -- capture
cargo run -- capture --stdin --app editor < input.txt
cargo run -- list
cargo run -- show 1
cargo run -- copy 1
cargo run -- clear
cargo run -- exclude-app PrivateNotes
cargo run -- allow-app PrivateNotes
cargo run -- exclusions
cargo run -- encrypt
```

`capture` reads the Windows clipboard and attempts to identify its owner process. `--stdin` is intended for headless use and tests; non-Windows clipboard access otherwise returns `Unsupported`. `list` prints metadata only. `show` and `copy` require an explicit entry ID. `clear` deletes the active history file without asking for its passphrase.

For a new encrypted history, use `cargo run -- capture --encrypt`. For an existing plaintext history, `cargo run -- encrypt` migrates it. Passphrases are prompted interactively, must contain 12 to 1024 characters, and are not stored. A forgotten passphrase makes encrypted history unrecoverable.

Default paths are:

- Windows: `%LOCALAPPDATA%\Clipboard\history.json`
- Linux/other: `$XDG_DATA_HOME/Clipboard/history.json`, or `~/.local/share/Clipboard/history.json` when `XDG_DATA_HOME` is unset

The JSON root contains `format_version`, `entries`, `next_id`, and `config`. Retention and filtering defaults can be changed by editing `config` while no command is using the file. The declared format version is 1; unsupported versions are rejected.

## Storage and encryption

Writes use a temporary file in the same directory, `sync_all`, and atomic replacement. Unix history files are created with mode `0600`; Windows files inherit the per-user directory ACL. Plaintext history is JSON. Encrypted history uses this versioned binary layout:

1. Eight-byte `CLIPHST1` marker, authenticated as associated data.
2. Sixteen-byte random Argon2 salt.
3. Twenty-four-byte random XChaCha20 nonce.
4. Authenticated ciphertext and Poly1305 tag.

Keys are derived with Argon2id version 1.3, 19 MiB memory, two iterations, one lane, and a 32-byte output. Encryption uses XChaCha20-Poly1305. Random values come from the operating system. Wrong passphrases and tampering fail authentication. Temporary plaintext buffers and removed entry text are zeroized on a best-effort basis.

## Security limits

- Sensitive-data detection is best-effort, not a guarantee that every secret is recognized. It covers common password-manager CSV/XML/JSON/1PIF exports, credential assignments, private keys, known token formats, JWTs, authorization headers, and long mixed-case high-entropy tokens. It can reject benign high-entropy text.
- Per-app exclusion depends on Windows revealing the clipboard owner process. Protected processes or permission restrictions can make the source unknown; content-based filters still run.
- Images, files, and non-text clipboard formats are not captured.
- Clearing and zeroization do not guarantee secure erasure from SSD wear leveling, backups, crash dumps, swap, or every copy made by the OS or caller.
- Atomic temporary files are cleaned on handled errors, but a power loss can leave a temporary file. Clearing removes the active history file, not unrelated directory contents.
- Encryption protects the file at rest, not text already placed on the system clipboard or revealed with `show`/`copy`.

See [SPEC.md](SPEC.md) for scope, architecture, verification matrix, performance budgets, and rollback.
