# Turn Hotmail and Outlook on (once, about 10 minutes)

Microsoft lets an app read Hotmail only when the app's owner has registered it. Any browser works; the Windows PC is not needed. Checked 2026-12-22 against Microsoft's [registration guide](https://learn.microsoft.com/en-us/entra/identity-platform/quickstart-register-app) and [address guide](https://learn.microsoft.com/en-us/entra/identity-platform/reply-url).

1. Open https://entra.microsoft.com and sign in with your Microsoft account. If it says that you have no directory, make one at https://aka.ms/signUpForAzure first. People report that it asks for a bank card. The registration itself is free.
2. Go to **Entra ID**, **App registrations**, **New registration**.
3. Name it `LyfeOS Mail`. Under **Supported account types** choose **Personal accounts only**. Press **Register**.
4. Open **Authentication**, add the platform **Mobile and desktop applications**, type `http://localhost` as the custom address and save.
5. Open **Overview** and copy the **Application (client) ID**.

Put that ID in `APP` in `apps/mail/src/outlook.rs`, between the quotes. It is not a secret and may be in Git. **Do not make a client secret**: Mail doesn't use one.

To undo it: delete the registration on the same page. Anyone who signed in can also remove the app at https://account.live.com/consent/Manage.
