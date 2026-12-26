# Widgets

Small pictures on the desktop, behind every window: the time, the weather, the month, this PC, a lucky cat, and whatever you add.

- Open **Widgets** and switch on what you want. Opening it again brings that window back; closing it leaves the widgets.
- Drag a widget to move it. It snaps to the screen's edges and to the other widgets.
- Right-click a widget, or its picture in the window, to change its look (card, or white or dark on the wallpaper) and its size.
- Click one to open Clock, Weather, Calendar or Task Manager. The cat waves.
- To have them after every sign-in, tick "Start Widgets with Windows" in Setup.

## The bar

The same window has a second page, **Bar**: small round islands in a row at the bottom of the screen, instead of or beside the taskbar of Windows. It is off until you switch it on.

- Switch on what you want there: the weather, processor, memory, disk, your next event, the clock, your pet, and every widget of your own. **Show the bar** turns all of it on or off, as does the switch in LyfeOS Settings, Desktop and taskbar (`widgets.exe bar-on` and `bar-off`).
- The islands follow light and dark. A short line under an icon marks an open app, a long one the app in front (rose when it asks for you).
- The island in the middle has Launcher, the apps you keep there and the open ones. Click to open, bring to the front or minimise; with more windows open, a list asks which. Right-click any app, of LyfeOS or not, for "Pin to the bar" and "Close window".
- Drag an island to move it. Right-click one to take it off.
- The last island opens Control Centre, and its arrow shows the icons that Windows keeps beside its clock.
- **Hide the Windows taskbar** uses Windows' own switch "Automatically hide the taskbar". So it still comes out when the mouse touches the screen's bottom edge beside the islands, and for the Windows key, and then stands in front of them.

**The way back.** How the taskbar was is written down before it is hidden. It comes back when you turn the bar off, close Widgets, sign out, or when Widgets crashes or is ended: a second small `widgets.exe` only waits for that. If both are gone, open Widgets again, or run `widgets.exe restore-taskbar`, or use the switch in Windows' settings.

Nothing is loaded into Explorer or any other program, and no Windows file or setting beside that one switch changes.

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

Its places and looks are in `%APPDATA%\LyfeOS\Widgets\widgets.json`, those of the bar in `bar.json` beside it. The weather is for the city chosen in Weather, and the month shows the events of Calendar.

## How it sits on the desktop

Ordinary windows of this program, kept at the bottom of the pile. "Show desktop" hides ordinary windows, so the program listens for a change of the front window (`SetWinEventHook`, out of context: nothing is loaded into other programs) and moves its windows to just above the desktop's own. Explorer is not changed.

## What it costs

| Widget | Work |
|---|---|
| Clock, Calendar | One drawing a minute, or a day |
| Weather | One question to Open-Meteo every 30 minutes at most, 10 minutes after a failure |
| This PC | One reading every 3 seconds, only while the widget can be seen |
| Cat | Nothing until clicked |
| The bar | Nothing at rest. A look at the open windows when one opens, closes or comes to the front, and the work above for what is on it |
| Your own | One drawing a minute when something in it changed, or as This PC when it shows the PC's load |

With [Session](../../docs/session/DESIGN.md) running, everything stops during a game, while the PC is locked and while it sleeps. Without Session, only This PC notices a window that covers it. In the performance mode Minimal the widgets are away until you pick another mode, except while the Widgets window is open; in Saver, This PC reads every 15 seconds.

## Where the bar's look comes from

Its floating round islands, and putting widgets on a taskbar, are ideas of [Smooth](https://github.com/fursonek/smooth) by fursonek, which you should look at if you want a whole new shell. Smooth's program is GPL-3.0, so its source was not read and nothing of it is here. [What was looked at](../../docs/THIRD_PARTY.md#appswidgets).

## Terms

The forecast is [Open-Meteo.com](https://open-meteo.com/)'s, under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), free for **non-commercial use only**. The line in the widget and the two links in its menu are required: keep them.

## Not here

Photos, music, web feeds and weather in your own widgets, skins, more than one of a built-in kind, a 12-hour clock. On the bar: small previews of windows, dragging files onto an app, a second screen, and using it with the keyboard (Win+T and Win+B still reach the taskbar of Windows, also when it hides).

## Checked

Nineteen tests cover the saved files, placing, snapping, the words, the month, your own files, and the bar: its order, its buttons and what a click does. Tried in Wine 9 at 200% scale with a real forecast.

The bar was tried on GitHub's Windows Server 2025 on 2026-12-25. The taskbar of Windows came back after closing Widgets, after ending it, after "End process tree", and with `restore-taskbar` when both processes were ended at once; it stayed hidden, with the bar there, when Explorer restarted. A maximised window ended above the bar, a full-screen one hid it, and high contrast and the icons of Store apps were right. With nothing going on it took 16 ms of processor time in 20 seconds and about 42 MB of memory (8 MB private).

**Never run on a real PC**, nor with a game: [owner test](../../docs/widgets/OWNER-TEST.md).
