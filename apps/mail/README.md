# Mail

Every inbox in one light window. Gmail, Yahoo, iCloud and any other IMAP mailbox.
Outlook and Hotmail come next: they need Microsoft's own sign-in (see below).

**Never run on Windows, never tried with a real mailbox.** Tried in Wine with fake
Gmail, Yahoo and iCloud servers. Owner test: [docs/mail/OWNER-TEST.md](../../docs/mail/OWNER-TEST.md).

## What it does

- All inboxes, or one account. Each account has its own postage stamp.
- Inbox, Updates, Promotions and Social tabs. Gmail is asked for its own answer; for the others the letter's headers decide, on this PC.
- Typing in the search filters what is shown. Enter searches the whole inbox on the servers.
- Opens a letter as text, marks it read, saves its files to Downloads.
- Looks for new mail every five minutes while the window is open.

Not yet: writing, replying, deleting, folders other than the inbox, pictures, notifications.

## Safety

- Passwords are only in Windows Credential Manager (`LyfeOS Mail: <address>`). `%APPDATA%\LyfeOS\Mail\accounts.json` holds addresses and server names. Mail is kept in memory, never on disk. There is no server of ours.
- Only encrypted connections (port 993), checked by Windows. A server that cannot prove its name gets nothing.
- A letter's HTML becomes plain styled text: no scripts, no pictures, nothing fetched. Links open in the browser after a click, their real address shows below, and a link whose words name another website asks first.
- Saved files are marked as coming from the internet and never replace a file.

## Parts

`imap.rs` the mailbox, `worker.rs` one thread per account, `letter.rs` and `html.rs` reading, `sort.rs` tabs, `secrets.rs` Credential Manager, `windows.rs` + `draw.rs` + `reader.rs` the window. Libraries and licences: [SBOM.md](SBOM.md). `imap` is a pinned pre-release because the last stable version is years old. `mail-parser` stays on 0.11 until the toolchain reaches Rust 1.98.

## Sign-in facts (checked 2026-12-22). 

| Provider | What works | What the owner must do |
|---|---|---|
| Gmail | App password ([needs 2-Step Verification](https://support.google.com/accounts/answer/185833)), or Google sign-in | Nothing for app passwords. For Google sign-in: a Google Cloud project |
| Yahoo | [App password](https://help.yahoo.com/kb/SLN15241.html); Yahoo does not offer it on every account | Nothing |
| iCloud | [App-specific password](https://support.apple.com/en-us/102525), `imap.mail.me.com` | Nothing |
| Outlook, Hotmail | [Only Microsoft sign-in](https://support.microsoft.com/en-us/outlook/pop-imap-and-smtp-settings-for-outlook-com); IMAP is off by default, so Microsoft Graph is easier | Register an app once. This [needs a directory](https://learn.microsoft.com/en-us/entra/identity-platform/quickstart-register-app), in practice an Azure sign-up that may ask for a card |

[Google's rules](https://support.google.com/cloud/answer/15549945) for its own sign-in:

- Personal mode: no check and no 7-day expiry, but only for the one Google account that made the project.
- Testing: up to 100 listed people, and sign-in expires after 7 days.
- Published but not verified: a warning screen, and 100 people in total, ever.
- More than that: [verification](https://developers.google.com/identity/protocols/oauth2/production-readiness/restricted-scope-verification) with a website and privacy policy. The yearly security assessment is for apps that pass mail through a server; Google keeps the right to ask others.
