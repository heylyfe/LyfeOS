# Mail (paused, not a working app)

Paused on 2026-12-22 while open-source mail clients are compared. There is no
window, no sign-in and no connection to a mailbox yet, and Setup does not list it.

What exists, tested on Linux only:

- `html.rs`: turns a letter's HTML into plain styled text. No scripts, no pictures, nothing fetched. Spots links whose words name another website.
- `letter.rs`: opens a letter, and saves attachments without replacing files, marked as coming from the internet.
- `sort.rs`: Inbox, Updates, Promotions and Social tabs for providers that have none.
- `lib.rs`: finds the provider from the address, the accounts file (never a password), merging a refreshed list.

## Sign-in facts (checked 2026-12-22). They apply to any mail app we choose or fork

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

A finished open-source client brings its own registrations, but a fork may not use them without checking its terms.
