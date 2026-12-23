# Automation owner test (Windows 11)

**Status: not run on Windows.** Normal user, no admin.

1. Open **Automation** and Notepad. In Automation press **Record**. Expect the window to go away and a box at the top that counts.
2. Click in Notepad, type `hello`, press Ctrl+Alt+F9. Expect a new recording with its name selected. Type a name, press Enter. Expect "saved".
3. Press **Play**. Expect Notepad to get `hello` once more.
4. Set **Repeat** to 50 and press Ctrl+Alt+F10. Press Esc after a few rounds. Expect it to stop at once, and Ctrl, Alt and Shift not to stick.
5. Move Notepad to another corner and play again. Expect the same clicks inside Notepad. Close Notepad and play. Expect it to stop after 5 seconds and say that Notepad is not open. Open it behind another window and play. Expect it to come to the front.
6. Record a double click on a word, and two slow clicks on one button. Play at 0.5x and 4x. Expect the word selected each time and two separate clicks. With two screens at different scaling, repeat on the second one.
7. Record again. Type `aaa` in a normal field of your browser, then `bbb` in the **password** field of any sign-in page (do not sign in), then stop. Expect "3 keys were left out", or more. Open the newest file in `%APPDATA%\LyfeOS\Automation\macros` after saving: no key code 66 in it. Delete the macro.
8. Do step 7 with the password field of a Windows app, such as Mail's app password.
9. Open Task Manager as administrator, put it in front, and play a macro. Expect it to stop and say why.
10. Open Steam, put it in front, and press Ctrl+Alt+F9. Expect "Not recorded". Do not test inside an online game.
11. Ask JARVIS `play macro NAME`. Expect a question with the number of clicks and keys, and nothing before your yes.
12. Press **New routine**, add **Copy a file**, press **Run**. Expect the full paths before anything happens, then "Done".
13. Use only Tab, arrows, Enter and Space. Expect a visible focus ring everywhere. Try light mode and 150% scaling.
14. In Task Manager, note the memory of Automation, open and minimised.
15. Tell JARVIS `watch me do my morning setup` (or `regarde-moi faire ...`). Expect a question first. Say yes, do two clicks, press Ctrl+Alt+F9. Expect a macro named "my morning setup", or with a number behind it if the name was taken. Then say `do my morning setup macro`: the question of step 11 comes.

To undo everything: delete `%APPDATA%\LyfeOS\Automation`.
