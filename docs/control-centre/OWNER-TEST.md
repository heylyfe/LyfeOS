# Control Centre owner test (Windows 11)

**Status: not run on Windows.** Normal user, no admin.

1. Play music in one app and a video in another, then open **Control Centre**. Expect both listed by name with their current volume.
2. Drag one slider. Expect only that app to change, and the Windows volume mixer to agree. Press **Mute**, then **Unmute**.
3. With Calculator open, press **Light**, then **Dark**. Expect both windows to change at once. Press **Windows** to go back.
4. Read **Connection**. Turn Wi-Fi off. Expect it to change within a few seconds. Turn it on again.
5. Put two apps side by side. Type `Test`, press **Save current**. Move both apps, press **Apply**. Expect both back in place.
6. Press **Undo**. Expect both where you had moved them.
7. Close one app and press **Apply** again. Expect the open one to move and no app to start.
8. Press **Sound**, **Network** and **Windows Settings**. Expect the matching Windows page.
9. Use only Tab, arrows, Space and Esc. Expect a visible focus ring everywhere, and Esc closes the window.
10. If you have two screens or 150% scaling, repeat step 5 there.

To undo: delete `Test layout.toml` in `%APPDATA%\LyfeOS\Workspaces`.
