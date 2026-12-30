# The look of the Linux LyfeOS

One rose, from power-on to desktop: a bud breathes while the computer starts and opens when it is ready, the open rose waits beside the sign-in and the lock screen, and its petals blow away while the desktop loads. On the desktop, the bookmark marks the window in use and a blossom closes it.

| Part | Where |
|---|---|
| Bar in three round islands, dark and light theme, splash | `files/usr/share/plasma/look-and-feel` |
| Launcher (type to search, right click to pin) | `files/usr/share/plasma/plasmoids/org.lyfeos.launcher` |
| Window frames, compiled in the image build | `windows/` |
| Lock screen layout, as a patch on KDE's file | `lock/` |
| Sign-in screen layout, as a patch on KDE's program, compiled in the image build | `sign-in/` |
| Sounds: a koto string, a small bronze bowl, wood and a drop of water, all calculated | drawn by `art/src/sound.rs` into `made/` |
| Startup screen | `files/usr/share/plymouth/themes/lyfeos` |
| XFCE: the same bar, windows and launcher | `xfce.sh`, `files/etc/xdg/xfce4`, `art/src/xfce.rs`, `art/xfce` |
| Icons, pointers, colours, bar and menu frames, rose pictures | drawn by `art/` into `made/` |

## Build

1. `./make-art.sh` draws `made/` (never in Git). Give it a folder of the LyfeOS photos to add them as wallpapers. Three of them have an unknown licence, so do not do that for an image that others get.
2. In the image build: copy `files/` and `made/` over `/`, then run `build.sh` as root.

## Sounds

Fourteen short ones for about 50 of the events that programs announce: signing in and out, messages, questions, warnings, errors, volume, plugs, the bin and more. Good news uses the notes D, G and A, bad news E flat and B flat. One switch each turns them off:

- KDE: System Settings > Sound Theme. A message for which another app asks for its own sound still makes it; Do Not Disturb stops that too, or the app's page under Notifications.
- XFCE: Settings > Appearance > Settings > Enable event sounds. KDE's programs follow at the next sign-in. The volume sound also has its own tick in the volume icon's properties.

## XFCE

The same islands, colours, icons, pointers, wallpaper and window frames, dark or light (Settings > Appearance and Settings > Window Manager: LyfeOS or LyfeOS-dark). What differs from KDE, because XFCE can't do it:

- Windows are made of small pictures: the top corners are less smooth, the bottom ones nearly square, and there is a thin frame at the sides. On a very sharp screen they do not grow with the rest.
- The launcher is XFCE's Whisker Menu in our colours, with the categories at its side.
- The lock screen is a card with the password over the wallpaper, without the big clock.
- No petals while the desktop loads.
- KDE's programs follow dark or light right away from the welcome screen, but only at the next sign-in from XFCE's settings.

## After an update of the base

- If KDE changes its lock screen file, `build.sh` warns and keeps KDE's lock screen. Then check `lock/lockscreen.patch` against the new file and write its new checksum in `lock/upstream.sha256`.
- If our sign-in screen does not fit a new KDE any more, does not compile or does not start, `build.sh` warns and keeps KDE's. Then update `sign-in/greeter.patch`. The program that checks the password is never replaced.
- The window frames are compiled against the KDE of the image, so an update that breaks them stops the build, not a computer.

## Limits

- When a window is maximised, KDE lets the bar's islands touch the edge of the screen.
