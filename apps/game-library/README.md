# Game Library

All your games on one wall, from every launcher: Steam, Epic, Xbox, GOG, EA, Ubisoft, Battle.net, Riot, Rockstar and Amazon, and any program you add yourself. The last game you played is at the top with Play. A click on a cover opens that game's page.

- Type anywhere to find a game. The buttons at the top show one launcher, your favourites or what you hid.
- Point at a cover for a Play button. On the keyboard: arrow keys, Enter, Esc.
- Each game has its own settings: always use the fast graphics card, be quiet while playing, another cover, hide it, make it a favourite.

## What it reads, and what it changes

Game Library reads the lists that the launchers keep on this PC. It never writes to them, never signs in anywhere, and never touches a game's files or its running program: no overlay, no injection, nothing for anti-cheat to see. Play asks the launcher to start the game, as its own shortcut does. GOG and EA games, and your own, start by their program.

| What | Where |
|---|---|
| Your favourites, covers, hidden and added games | `%APPDATA%\LyfeOS\GameLibrary\games.json` |
| Covers from the shops | `%LOCALAPPDATA%\LyfeOS\GameLibrary\covers` |
| Fast graphics card | Windows' own setting for that program, for this user only: `HKCU\Software\Microsoft\DirectX\UserGpuPreferences`. Off takes it away again |

"Quiet while playing" goes through Session: it reads the `quiet` part of `games.json` to know which programs are games. Without Session it does nothing.

## Covers

Every game gets its own cover by itself, and a wide picture for the top. The launcher's file on this PC comes first. Where there is none, Game Library asks for it once and keeps it:

| Asked | For | What it is told |
|---|---|---|
| Steam's shop | Steam games, and every other game that Steam sells too | The game's number, or its name |
| GOG | GOG games | The game's number |
| Epic's servers | Epic games, at the address in Epic's own list | Nothing but the address |
| Microsoft Store | Xbox games, and what the others do not have | The game's name |
| Twitch's picture server | Nine games, such as World of Warcraft, that the others may not have | A fixed number |

No account, no key, nothing about you; like any website they see your internet address. A name must match, so that no game gets another one's cover. When nothing is found, or without internet, the cover is drawn and shows the game's name. It looks again after a week, or at the next start if there was no internet. Your own picture always wins.

## Limits

- Only installed games show, not the ones you own but have not installed.
- Steam, Ubisoft and some others do not say which program draws the game, so Game Library takes the largest one in its folder and names it on the page.
- Xbox games have no "Fast graphics card" switch: Windows knows them by another name.
- Hours played are only known for Steam.
- Games from Battle.net, Rockstar and Amazon are found in Windows' list of installed programs.

## Checked

Unit tests cover every launcher's files, the list and the wall's sums. The window ran in Wine 9 with invented launchers: light, dark, high contrast, 200% scale, an empty PC, search, hide, add, play and a failed start. The covers came from the real shops: 22 of 22 games, from all ten launchers, got the right one. **Never run on Windows, with a real launcher, a real game or anti-cheat.** The steps for that are in [docs/game-library/OWNER-TEST.md](../../docs/game-library/OWNER-TEST.md).

`game-library.exe list` prints what it found.
