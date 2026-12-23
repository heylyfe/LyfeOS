# Mail owner test (Windows 11)

**Status: not run on Windows.** Normal user, no admin. Use one of your own addresses.

1. Open **Mail**, type a Gmail address, press **Next**. Follow the three steps on screen. Expect your newest mail, sorted into the same tabs as in Gmail.
2. Press **Add account** and add a Yahoo or iCloud address. Expect both under **All inboxes**, each with its own stamp.
3. Click a letter. Expect readable text, no pictures, and the letter marked as read on your phone too. Press **Mark as unread**. Expect the phone to follow.
4. Open a letter with a file and press **Save 1 file**. Expect it in Downloads.
5. Point at a link. Expect its real address in the bottom line. Click it. Expect your browser.
6. Type a word in the search. Expect the list to shrink at once. Press Enter. Expect older mail with that word too.
7. Turn Wi-Fi off and press the round button. Expect a plain message and no crash. Turn it on and press again.
8. Open Windows **Credential Manager**, Windows Credentials. Expect one `LyfeOS Mail: ...` entry per account.
9. Use only Tab, arrows, Enter and Esc. Expect a visible focus ring everywhere. Try dark mode and 150% scaling.
10. In Task Manager, note Mail's memory after ten minutes.
11. Choose an account, press **Change icon** and pick a photo from your phone. Expect it upright on the stamp. Press it again and choose **Use the letter**.
12. Choose an account and press **Remove account**. Expect its Credential Manager entry to be gone and your mail untouched on the phone.

Writing and sending, to an address of your own:

13. Press **Write**, choose the account next to **From**, write to yourself, attach a photo and press **Send**. Expect "Sent to ..." below, the letter on your phone with the photo, and **one** copy in that account's Sent folder. Do this once for each kind of account.
14. Open a letter with several people and press **Reply all**. Expect everyone but you, and the reply in the same conversation on the phone.
15. Turn Wi-Fi off and press **Send**. Expect a red line, and the letter still there. Turn Wi-Fi on and press **Send** again. Expect one letter.
16. Start a letter and close Mail. Expect a question first.

Outlook and Hotmail, after [the one-time setup](HOTMAIL-SETUP.md):

17. Press **Add account** and type a Hotmail address. Press **Sign in with Microsoft**. Expect Microsoft's own page in your browser, then your mail in the list. Then do steps 3, 6 and 13 with it, and send one file larger than 3 MB.
18. Close Mail, open it again. Expect Hotmail to load without a new sign-in.

New senders:

19. Open **New senders** and press **Hold new senders**. Send yourself a letter from an address that never wrote to you. Expect it there and not in the inbox, while a letter from someone you know goes to the inbox. Open it and press **Keep out**. Expect it to be gone here, still there on your phone, and still found by search. Open it from the search and press **Let in**. Expect it in the inbox.
20. While it is on, write to an address that never wrote to you, and answer from there. Expect the answer in the inbox.

To undo everything: remove each account in Mail, then delete the app passwords on the Google, Yahoo or Apple page. For Hotmail, remove LyfeOS Mail at https://account.live.com/consent/Manage.
