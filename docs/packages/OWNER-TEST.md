# Owner test: the app store in Packages

About 15 minutes, on the real PC.

1. Open Packages. Expect: a large pick of the day and shelves of apps within a few seconds, and check marks on the apps you have.
2. Type `obs`. Expect: OBS Studio first, while you type.
3. Open a small app that you do not have, such as Everything, and press Get. Expect: WinGet's own window opens and installs it, then the page says "It is on this PC now."
4. Press Uninstall and then Yes. Expect: it is gone from the PC and the button says Get again.
5. Press Get and close WinGet's window halfway. Expect: the page says that it is not on this PC.
6. On the GitHub tab, open a project and press Download. Expect: the file is in Downloads. Open it. Expect: Windows' usual SmartScreen or Defender check.
7. Paste a GitHub link in the search box and press Enter. Expect: that project's page.
8. Press My PC. Expect: the window that saves and restores your apps, as before. Each app has its own icon, or its first letter if it has none. If apps have updates, they stand first. Press Update all and then Yes. Expect: WinGet's window updates them, and they are gone from the top of the list after it.
9. Turn off the internet and open Packages again. Expect: the list still works.
10. Use only the keyboard: Tab, arrow keys, Enter, Esc. Then do it with Narrator on. Expect: it says each app's name.
11. Switch Windows between light and dark. Expect: the window follows, scroll bar too.
12. On the Code tab, press Choose tools, leave one small tool ticked that you do not have, such as GitHub CLI, and press Install. Expect: a question that names it, then one window that installs it and waits for a key, then "Done." and a green check mark. Tools you already have show that check mark from the start.
13. Only if you want them (several GB): tick Rust. Expect: C++ Build Tools is ticked too, and after installing, `cargo new hello` and `cargo run` in a new terminal print "Hello, world!".

Report back: the step number and the first error line for anything that failed.
