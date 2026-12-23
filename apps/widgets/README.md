# Widgets

Five small pictures on the desktop, behind every window: the time, the weather, the month, this PC and a lucky cat.

- Open **Widgets** and switch on what you want. Opening it again brings that window back; closing it leaves the widgets.
- Drag a widget to move it. It snaps to the screen's edges and to the other widgets.
- Right-click a widget, or its picture in the window, to change its look (card, or white or dark on the wallpaper) and its size.
- Click one to open Clock, Weather, Calendar or Task Manager. The cat waves.
- To have them after every sign-in, tick "Start Widgets with Windows" in Setup.

It writes one file, `%APPDATA%\LyfeOS\Widgets\widgets.json`. The weather is for the city chosen in Weather, and the month shows the events of Calendar.

## How it sits on the desktop

Ordinary windows of this program, kept at the bottom of the pile. "Show desktop" hides ordinary windows, so the program listens for a change of the front window (`SetWinEventHook`, out of context: nothing is loaded into other programs) and moves its windows to just above the desktop's own. Explorer is not changed.

## What it costs

| Widget | Work |
|---|---|
| Clock, Calendar | One drawing a minute, or a day |
| Weather | One question to Open-Meteo every 30 minutes at most, 10 minutes after a failure |
| This PC | One reading every 3 seconds, only while the widget can be seen |
| Cat | Nothing until clicked |

With [Session](../../docs/session/DESIGN.md) running, everything stops during a game, while the PC is locked and while it sleeps. Without Session, only This PC notices a window that covers it.

## Terms

The forecast is [Open-Meteo.com](https://open-meteo.com/)'s, under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), free for **non-commercial use only**. The line in the widget and the two links in its menu are required: keep them.

## Not here

Widgets made by others, skins, music, feeds, more than one of a kind, a 12-hour clock.

## Checked

Seven tests cover the saved file, placing, snapping, the words and the month. Tried in Wine 9 at 200% scale with a real forecast: about 51 MB of memory, 40 ms of processor time in 7 seconds at rest and none in Game mode. **Never run on Windows**: [owner test](../../docs/widgets/OWNER-TEST.md).
