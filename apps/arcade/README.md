# Arcade

All your games on one wall, from every launcher: Steam, Epic, Xbox, GOG, EA, Ubisoft, Battle.net, Riot, Rockstar and Amazon, and any program you add yourself. The last game you played is at the top with Play. A click on a cover opens that game's page.

- Type anywhere to find a game. The buttons at the top show one launcher, your favourites or what you hid.
- Point at a cover for a Play button. On the keyboard: arrow keys, Enter, Esc.
- Each game has its own settings: always use the fast graphics card, be quiet while playing, another cover, hide it, make it a favourite.

## What it reads, and what it changes

Arcade reads the lists that the launchers keep on this PC. It never writes to them, never signs in anywhere, and never touches a game's files or its running program: no overlay, no injection, nothing for anti-cheat to see. Play asks the launcher to start the game, as its own shortcut does. GOG and EA games, and your own, start by their program.

| What | Where |
|---|---|
| Your favourites, covers, hidden and added games | `%APPDATA%\LyfeOS\Arcade\arcade.json` |
| Covers from Epic | `%LOCALAPPDATA%\LyfeOS\Arcade\covers` |
| Fast graphics card | Windows' own setting for that program, for this user only: `HKCU\Software\Microsoft\DirectX\UserGpuPreferences`. Off takes it away again |

The internet is used for one thing: Epic keeps no covers on the PC, so Arcade downloads each one once, from the address in Epic's own list, and only from Epic's servers.

"Quiet while playing" goes through Session. Session reads the `quiet` part of `arcade.json` to know which programs are games. Without Session it does nothing.

## Limits

- Only installed games show, not the ones you own but have not installed.
- Steam, Ubisoft and some others do not say which program draws the game, so Arcade takes the largest one in its folder and names it on the page.
- Xbox games have no "Fast graphics card" switch: Windows knows them by another name.
- Hours played are only known for Steam.
- Games from Battle.net, Rockstar and Amazon are found in Windows' list of installed programs.

## Checked

Unit tests cover every launcher's files, the list and the wall's sums. The window ran in Wine 9 with invented launchers and stand-in pictures: light, dark, high contrast, 200% scale, an empty PC, search, hide, add, play and a failed start. **Never run on Windows, with a real launcher, a real game or anti-cheat.** The steps for that are in [docs/arcade/OWNER-TEST.md](../../docs/arcade/OWNER-TEST.md).

`arcade.exe list` prints what it found.
