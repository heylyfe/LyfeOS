# Mail

Every inbox in one light window. Gmail, Yahoo, iCloud, Outlook, Hotmail and any other IMAP mailbox.

**Outlook and Hotmail are off until the owner registers the app with Microsoft once:** [docs/mail/HOTMAIL-SETUP.md](../../docs/mail/HOTMAIL-SETUP.md).

**Never run on Windows, never tried with a real mailbox.** Tried in Wine with fake
Gmail, Yahoo, iCloud and Microsoft servers. Owner test: [docs/mail/OWNER-TEST.md](../../docs/mail/OWNER-TEST.md).

## What it does

- All inboxes, or one account. Each account has its own postage stamp, with a letter or your own picture (**Change icon**).
- **New senders** (off until you turn it on in its tab): a person who never wrote to you before waits there until you open their letter and press **Let in** or **Keep out**. Codes, receipts and other automatic mail never wait. Nothing changes in the mailbox: other devices see every letter, and search here does too. Whoever you write to from here is let in. Someone you wrote to from another device still waits once, because only the inbox is read. The sender's address is taken as it is written in the letter, so this keeps things calm but is no protection against forged mail. Decisions are in `%APPDATA%\LyfeOS\Mail\senders.json`. The idea is known from HEY and Kurir; no code from them is used.
- Inbox, Updates, Promotions and Social tabs. Gmail is asked for its own answer; for the others the letter's headers decide, on this PC.
- Typing in the search filters what is shown. Enter searches the whole inbox on the servers.
- Opens a letter as text, marks it read, saves its files to Downloads.
- Writes, replies and replies to all, with files (18 MB together, 14 MB on iCloud), from any of your accounts. One letter at a time.
- Looks for new mail every five minutes while the window is open. Every half hour in the performance mode Saver, and only when you press Refresh during a game or in Minimal.

Not yet: forwarding, Bcc, your name beside your address, saved drafts, deleting, folders other than the inbox, pictures, notifications, company Microsoft 365 accounts.

## Safety

- Passwords are only in Windows Credential Manager (`LyfeOS Mail: <address>`). `%APPDATA%\LyfeOS\Mail\accounts.json` holds addresses and server names. Mail is kept in memory, never on disk. There is no server of ours.
- For Outlook, Mail never sees the password. You sign in on Microsoft's page in your own browser, and Credential Manager keeps the key that Microsoft gives back. The key can read, change and send mail, nothing else.
- Only encrypted connections (IMAP 993, SMTP 465 or 587 with STARTTLS, HTTPS for Microsoft), checked by Windows. A server that cannot prove its name gets nothing.
- A letter's HTML becomes plain styled text: no scripts, no pictures, nothing fetched. Links open in the browser after a click, their real address shows below, and a link whose words name another website asks first.
- An account picture is a small copy of a file you picked, in `%APPDATA%\LyfeOS\Mail\icons`. Windows' GDI+ reads it. Pictures from letters never get there.
- A letter is sent once and never retried by itself. If the connection dies before the server answers, Mail says to look in Sent first. A letter that was not sent stays open. **It is only in memory**: closing Mail loses it, after a question.
- Letters go out as plain text.
- Saved files are marked as coming from the internet and never replace a file.

## Parts

`imap.rs` and `outlook.rs` the mailboxes, `write.rs` a letter to send, `smtp.rs` sending it, `worker.rs` one thread per account, `letter.rs` and `html.rs` reading, `sort.rs` tabs, `senders.rs` new senders, `secrets.rs` Credential Manager, `windows.rs` + `draw.rs` + `reader.rs` + `picture.rs` the window. Libraries and licences: [SBOM.md](SBOM.md). `imap` is a pinned pre-release because the last stable version is years old. `mail-parser` stays on 0.11 until the toolchain reaches Rust 1.98.

## Why there are no provider logos (checked 2026-12-22)

All four want permission first, so the default stamp is our own drawing and no logo is in Git. The names in plain text are fine.

- [Google](https://about.google/brand-resource-center/brand-elements/): product icons go through its approval form.
- [Yahoo](https://guce.yahoo.com/terms?locale=en-US): no logos without separate written permission.
- [Apple](https://www.apple.com/legal/intellectual-property/guidelinesfor3rdparties.html): no Apple logo or icon without a written licence.
- [Microsoft](https://www.microsoft.com/en-us/legal/intellectualproperty/trademarks): no logos or app icons without a licence.

## Sign-in facts (checked 2026-12-22)

| Provider | What works | What the owner must do |
|---|---|---|
| Gmail | App password ([needs 2-Step Verification](https://support.google.com/accounts/answer/185833)), or Google sign-in | Nothing for app passwords. For Google sign-in: a Google Cloud project |
| Yahoo | [App password](https://help.yahoo.com/kb/SLN15241.html); Yahoo does not offer it on every account | Nothing |
| iCloud | [App-specific password](https://support.apple.com/en-us/102525), `imap.mail.me.com` | Nothing |
| Outlook, Hotmail | [Only Microsoft sign-in](https://support.microsoft.com/en-us/outlook/pop-imap-and-smtp-settings-for-outlook-com); IMAP is off by default, so Mail uses [Microsoft Graph](https://learn.microsoft.com/en-us/graph/outlook-send-mime-message) | [Register the app once](../../docs/mail/HOTMAIL-SETUP.md). This [needs a directory](https://learn.microsoft.com/en-us/entra/identity-platform/quickstart-register-app), in practice an Azure sign-up that may ask for a card |

[Google's rules](https://support.google.com/cloud/answer/15549945) for its own sign-in:

- Personal mode: no check and no 7-day expiry, but only for the one Google account that made the project.
- Testing: up to 100 listed people, and sign-in expires after 7 days.
- Published but not verified: a warning screen, and 100 people in total, ever.
- More than that: [verification](https://developers.google.com/identity/protocols/oauth2/production-readiness/restricted-scope-verification) with a website and privacy policy. The yearly security assessment is for apps that pass mail through a server; Google keeps the right to ask others.
