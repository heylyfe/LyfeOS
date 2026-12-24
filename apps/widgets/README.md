# Widgets

Small pictures on the desktop, behind every window: the time, the weather, the month, this PC, a lucky cat, and whatever you add.

- Open **Widgets** and switch on what you want. Opening it again brings that window back; closing it leaves the widgets.
- Drag a widget to move it. It snaps to the screen's edges and to the other widgets.
- Right-click a widget, or its picture in the window, to change its look (card, or white or dark on the wallpaper) and its size.
- Click one to open Clock, Weather, Calendar or Task Manager. The cat waves.
- To have them after every sign-in, tick "Start Widgets with Windows" in Setup.

## Add your own

Press **New widget**. A text file opens and the widget is on the desktop already. Change the file and save it: the widget follows at once.

```text
title: Christmas
big: {days until 25 December}
text: days to go
bar: This year {year done}
```

- The file tells what you can write, and the same text is in [src/example.txt](src/example.txt): words in four sizes, bars, pictures made of letters, a link for a click, and values such as `{time}` and `{memory}`.
- The files are in `%APPDATA%\LyfeOS\Widgets\Mine`. A file put there is a widget to switch on; a deleted one is gone. Its name is the widget's name.
- A mistake shows on the widget itself, with the number of the line.
- A file cannot run anything. A click opens an `https://` page or an app of LyfeOS, never another program, so a file from someone else is safe to try. At most 12 files.

A widget that needs code (new data, its own drawing) is a new `Kind` in `src/lib.rs`. The compiler then points at every place that needs a line for it.

## What it keeps

Its places and looks are in `%APPDATA%\LyfeOS\Widgets\widgets.json`. The weather is for the city chosen in Weather, and the month shows the events of Calendar.

## How it sits on the desktop

Ordinary windows of this program, kept at the bottom of the pile. "Show desktop" hides ordinary windows, so the program listens for a change of the front window (`SetWinEventHook`, out of context: nothing is loaded into other programs) and moves its windows to just above the desktop's own. Explorer is not changed.

## What it costs

| Widget | Work |
|---|---|
| Clock, Calendar | One drawing a minute, or a day |
| Weather | One question to Open-Meteo every 30 minutes at most, 10 minutes after a failure |
| This PC | One reading every 3 seconds, only while the widget can be seen |
| Cat | Nothing until clicked |
| Your own | One drawing a minute when something in it changed, or as This PC when it shows the PC's load |

With [Session](../../docs/session/DESIGN.md) running, everything stops during a game, while the PC is locked and while it sleeps. Without Session, only This PC notices a window that covers it. In the performance mode Minimal the widgets are away until you pick another mode, except while the Widgets window is open; in Saver, This PC reads every 15 seconds.

## Terms

The forecast is [Open-Meteo.com](https://open-meteo.com/)'s, under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), free for **non-commercial use only**. The line in the widget and the two links in its menu are required: keep them.

## Not here

Photos, music, web feeds and weather in your own widgets, skins, more than one of a built-in kind, a 12-hour clock.

## Checked

Twelve tests cover the saved file, placing, snapping, the words, the month and your own files. Tried in Wine 9 at 200% scale with a real forecast: about 51 MB of memory, 40 ms of processor time in 7 seconds at rest and none in Game mode. **Never run on Windows**: [owner test](../../docs/widgets/OWNER-TEST.md).
