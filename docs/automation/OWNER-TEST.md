# Automation owner test (Windows 11)

**Status: not run on Windows.** Normal user, no admin.

1. Open **Automation** and Notepad. In Automation press **Record**. Expect the window to go away and a box at the top that counts.
2. Click in Notepad, type `hello`, press Ctrl+Alt+F9. Expect a new recording with its name selected. Type a name, press Enter. Expect "saved".
3. Press **Play**. Expect Notepad to get `hello` once more.
4. Set **Repeat** to 50 and press Ctrl+Alt+F10. Press Esc after a few rounds. Expect it to stop at once, and Ctrl, Alt and Shift not to stick.
5. Record again. Type `aaa` in a normal field of your browser, then `bbb` in the **password** field of any sign-in page (do not sign in), then stop. Expect "3 keys were left out", or more. Open the newest file in `%APPDATA%\LyfeOS\Automation\macros` after saving: no key code 66 in it. Delete the macro.
6. Do step 5 with the password field of a Windows app, such as Mail's app password.
7. Open Task Manager as administrator, put it in front, and play a macro. Expect it to stop and say why.
8. Open Steam, put it in front, and press Ctrl+Alt+F9. Expect "Not recorded". Do not test inside an online game.
9. Ask JARVIS `play macro NAME`. Expect a question with the number of clicks and keys, and nothing before your yes.
10. Press **New routine**, add **Copy a file**, press **Run**. Expect the full paths before anything happens, then "Done".
11. Use only Tab, arrows, Enter and Space. Expect a visible focus ring everywhere. Try light mode and 150% scaling.
12. In Task Manager, note the memory of Automation, open and minimised.

To undo everything: delete `%APPDATA%\LyfeOS\Automation`.
