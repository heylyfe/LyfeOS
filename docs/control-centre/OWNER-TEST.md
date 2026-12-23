# Control Centre owner test (Windows 11)

**Status: not run on Windows.** Normal user, no admin.

1. Play music in one app and a video in another, then open **Control Centre**. Expect both listed by name, with their logo to the right of it and their current volume. Expect round window corners on Windows 11.
2. Drag the big slider, then click somewhere else on it. Expect the Windows volume to follow both times. Press the speaker button twice. Expect all sound to stop and come back.
   Then drag one small slider. Expect only that app to change, its percentage to follow, and the Windows volume mixer to agree. Press **Mute**, then **Unmute**.
3. With Calculator open, press **Light**, then **Dark**. Expect both windows to change at once. Press **Windows** to go back.
4. Read the line under the cards. Press the **Wi-Fi** button. Expect the words to change and the dot to turn hollow within a few seconds. Turn it on again.
5. Put two apps side by side. Type `Test`, press **Save**. Expect a `Test` tile whose map matches your screen. Move both apps, click the tile. Expect both back in place.
6. Press **Undo**. Expect both where you had moved them.
7. Close one app and click `Test` again. Expect the open one to move and no app to start.
8. Press **Sound settings**, **Network settings** and **Windows settings**. Expect the matching Windows page.
9. Press **Mic** and check in Windows' sound settings that every default microphone is muted. Press it again. Press **Bluetooth** twice (not if your mouse or keyboard uses it). Press **Do not disturb**. Expect its Windows page. Press **Screenshot**. Expect Control Centre to close and not be in the picture.
10. Use only Tab, arrows, Space and Esc. Expect a visible focus ring everywhere, and Esc closes the window.
11. If you have two screens or 150% scaling, repeat step 5 there.
12. If a slider with a sun shows, drag it. Expect the screen to get darker and brighter within about a second, and to stay so after Esc. If none shows, look for **DDC/CI** in the monitor's own menu, switch it on, and open Control Centre again.

To undo: delete `Test layout.toml` in `%APPDATA%\LyfeOS\Workspaces`.
