# Media

One local Windows 11 app for images, audio, and video. The portable Rust core handles playlists, a FIFO queue, shuffle/repeat, an opt-in tagged music library, image decoding and quick edit, SRT/VTT subtitles, slideshow timing, video resume, playback settings, and playback commands behind traits. The Windows front-end uses Win32, GDI, Media Foundation, and System Media Transport Controls (SMTC). It does not bundle codecs or a media framework.

**Windows verification status: nothing ran on Windows.** Linux tests and MSVC cross-checks do not prove Win32, Media Foundation, SMTC/system overlay, mini-player, clipboard, Sketch, subtitle, global-hotkey, accessibility, DPI, or codec behavior. Follow [docs/media/OWNER-TEST.md](../../docs/media/OWNER-TEST.md) on a physical Windows 11 PC.

## Run

```powershell
cd apps/media
cargo run --locked --release
cargo run --locked --release -- "C:\path\to\picture.png"
```

With no argument, a standard Open dialog appears. A file or folder can also be dropped onto the window. On non-Windows systems the binary only reports that the interactive front-end requires Windows; the headless tests remain portable.

Media never installs itself, registers file associations, changes default apps, adds autostart, elevates, or accesses the network. Persistent app data is limited to optional per-user JSON files at `%LOCALAPPDATA%\LyfeOS\Media\positions.json` and `settings.json` (`%APPDATA%` is the fallback). Music folders, playlist/queue state, and mini-player mode are session-only; no folder is scanned by default. To roll back, close Media, delete the executable, and optionally delete those two JSON files.

## Defaults and controls

- Images open fitted without upscaling. Animated GIFs play at their own pace, or wait for Space when Windows animations are turned off. Editing one keeps the frame on screen. Playback opens paused at the saved volume and speed; defaults are 100% and 1x. Minimizing a playing video pauses it; music plays on.
- Opening a file/folder creates a playlist from all supported items in that folder, sorted case-insensitively with numbers in order (`img2` before `img10`). Previous/Next crosses media kinds, passes over files that will not open, keeps playing if you were playing, and wraps with the default **repeat all**. When a track ends, the queue plays on, then the next track; a video that ends stays. Dropping several files opens the first and queues the others. Shuffle starts off. Opening another folder replaces the playlist and resets these session settings.
- **Playlist > Add to playlist** appends without changing the current item. **Add to queue** appends to a FIFO queue that takes precedence on Next. Queue consumption occurs only after a successful load. Repeat cycles **all → one → off**.
- Videos resume their saved position after Media Foundation reports a duration. Position is saved on navigation, pause/seek, close, and approximately every five seconds while playing. Ended or zero-position entries are removed. Audio does not use video resume entries.
- **Slideshow** advances every five seconds through images only, skipping audio/video. It stops at a repeat-off boundary and when minimized; manual non-image navigation turns it off.
- Media uses `design_tokens::ui::UiTheme` directly. Windows' per-user app preference selects light or dark tokens, with light as the fallback. High-contrast mode takes precedence; system color/settings changes refresh the theme. There is no manual theme UI or persisted override.
- The music library's selected row uses the shared rose shiori, accent text/hairline, and a 2 px focus ring at 96 DPI, scaled with `Metrics`. Surfaces are solid; there is no glass, blur, or animation.
- The status bar is a standard STATIC control for UI Automation and includes playback, queue/repeat/shuffle/slideshow, subtitle, library, mini-player, and warning state. Menus, Open, and EXIF details use standard Windows controls. Custom image and owner-drawn library rows still need Narrator acceptance passes.
- Per-monitor DPI awareness is requested. Fonts and owner-drawn row metrics refresh on DPI changes. The icon is generated in code from design tokens; there are no stock icons or external image assets.

| Action | Control |
|---|---|
| Open a new playlist | Ctrl+O or File > Open |
| Add to playlist / FIFO queue | Playlist menu |
| Previous / next playlist item | Left / Right |
| Shuffle on/off | S |
| Cycle repeat all/one/off | T |
| Clear queue | Playlist > Clear queue |
| Slideshow on/off | F5 |
| Play / pause | Space or Windows system media play/pause |
| Next / previous item | Right / Left or Windows system media next/previous |
| Seek backward / forward 10 seconds | Shift+Left / Shift+Right |
| Previous / next frame (video, GIF; pauses first) | Ctrl+Left / Ctrl+Right |
| Loop a section: mark start, mark end, stop | L |
| Volume down / up by 10 percentage points | Down / Up |
| Speed down / up by 0.25x (0.5x–2x) | `,` / `.` or Navigate menu |
| Mute | M |
| Sleep timer: pause after 30 or 60 minutes, or off | Z or Navigate menu |
| Save a word of the last line as a flashcard | W or Subtitles menu |
| Mini player on top / restore | F2 or Navigate menu |
| Show music library | Ctrl+L or Library menu |
| Zoom | Mouse wheel, `+`, or `-` |
| Pan | Drag the image |
| Fit / actual size | 0 / 1; double-click also fits |
| Rotate left / right | Shift+R / R |
| Copy the rotated image as a DIB | Ctrl+C |
| Crop to the visible zoom/pan rectangle | Image > Crop to visible view |
| Resize to 50% / 200% / 1920 px wide | Image menu presets |
| Save as a new PNG | Image > Save as new PNG |
| Save a new PNG and open it in Sketch | Image > Save a new PNG and open in Sketch |
| Image details and EXIF | I |

## Music library

**Library > Add folder** is the only way folders enter the library. Each chosen folder is scanned one level deep, never recursively, and repeated selection of the same canonical folder is a no-op. The library starts empty and its folders/tracks last only for the current session.

`lofty` reads title, artist, and album without scanning audio properties. Missing values fall back to the filename, `Unknown artist`, and `Unknown album`. A file with unreadable tags is skipped with a visible warning instead of aborting the whole scan. Cover art is read only for the selected track and decoded through the existing bounded image pipeline.

**Browse by artist** and **Browse by album** show groups. Double-click a group or use **Open selected** to filter its tracks; **Back to groups** clears the filter. The search edit filters the current view case-insensitively across title, artist, album, and path. Double-click a track or use **Open selected** to open it; this follows normal Open behavior, replacing the session playlist with supported items from the track's folder and leaving playback paused. **Queue next** requires an already open playlist and inserts the selected track at the front of the existing FIFO queue without changing the current item.

## Image quick edit and Sketch

Crop uses the currently visible zoom/pan rectangle; zoom or pan so the whole image is not visible. Rotation remains non-destructive and is applied when saving. Resize choices are 50%, 200%, and 1920 pixels wide with proportional height. Crop/resize change only the in-memory image.

Save-as always encodes PNG and uses create-new semantics. It rejects the original path and every existing destination; cleanup of a partial new file is attempted after a write failure. **Open in Sketch** first saves a new PNG, then starts only `%LOCALAPPDATA%\Programs\LyfeOS\sketch\launch.exe` with that path as one argument. A missing launcher produces an error; Media never substitutes Photos, Paint, a browser, or another default app. Ctrl+C continues to copy the current rotated image as a DIB.

## Subtitles

For a video named `movie.mp4`, Media tries `movie.srt`, then `movie.vtt` (and uppercase extensions) beside the file. **Subtitles > Open SRT/VTT** selects a different local file manually. SRT comma timestamps and VTT dot timestamps/cue settings are accepted; malformed blocks are skipped, and a file with no valid cues produces an honest error. No subtitle is downloaded.

For a song named `song.mp3`, Media shows the lines of `song.lrc` beside it as they are sung (idea from Memento and other small players that treat timed text as part of the music; no code used). Lyrics are **on** by default and have their own switch: **Subtitles > Toggle subtitles or lyrics** acts on what is playing. Several times on one line, `[offset:]`, word times and older non-UTF-8 files are read. No lyrics are downloaded.

**W** pauses and shows the words of the line that was just said, also when subtitles are off. The word you pick becomes a fill-in-the-gap flashcard, such as `L'eau est ____. :: froide`, at the end of `%USERPROFILE%\Documents\LyfeOS Notes\Study\Words from subtitles.md`. Notepad practises it with **Practise flashcards**. There is no dictionary: write the meaning after the word in the note if you want it. Japanese has no spaces, so there a word is a guess from where kanji, kana and katakana change. The idea comes from [Memento](https://github.com/ripose-jp/Memento) (GPL-2.0) and [asbplayer](https://github.com/asbplayer/asbplayer) (AGPL-3.0), which send words to Anki; no code used.

Subtitles default to **off**, 20 logical pixels, and zero delay. Toggle, text size (12–48 px), and delay (±10 seconds in 500 ms steps) are in the Subtitles menu. Positive delay makes text appear later; negative delay makes it earlier. Text appears in a solid, centered, themed child control above the video, not a transparent or blurred overlay. These settings persist in `settings.json`.

## Windows media keys and mini player

SMTC is initialized for the main HWND and publishes text title/artist/album metadata and play/pause/next/previous state to Windows. Windows routes media keys and its system overlay through that session; Media does not register competing global hotkeys when SMTC succeeds.

If SMTC setup fails, Media partially disables it and tries the older all-or-nothing `RegisterHotKey` fallback for play/pause and next. If either registration conflicts, both remain unregistered and Media shows a warning. No low-level keyboard hook is installed in either path.

Mini player is off by default and session-only. F2 switches the existing window to a 480×220 logical-pixel topmost window and restores its previous rectangle and non-topmost state on the second press. It uses the same menus and keyboard controls; it is not a second process or an injected overlay.

## Formats and limits

Images: PNG, JPEG, WebP, GIF (animated), and BMP. AVIF is deliberately not enabled; the candidate decoders did not pass this prototype's provenance, completeness, and licence review. See [SBOM.md](SBOM.md).

Audio filename extensions: MP3, WAV, M4A, AAC, WMA, FLAC, OGG, and Opus. Video filename extensions: MP4, M4V, MOV, WMV, AVI, MKV, WebM, MPEG, and MPG. An extension only selects the Media Foundation path; actual playback depends entirely on codecs already installed on Windows. Tag readability varies by container and is fail-soft. Unsupported codecs produce an error rather than a download or bundled fallback.

| Limit | Default |
|---|---:|
| Encoded image input | 128 MiB |
| Image width / height | 16,384 pixels per axis |
| Decoded image count | 40,000,000 pixels |
| Decoder allocation limit | 256 MiB |
| EXIF fields / characters per value | 64 / 256 |
| Music tracks / audio file size | 16,384 / 512 MiB |
| Retained cover art per selected read | 8 MiB |
| Subtitle input / cues | 4 MiB / 10,000 |
| Subtitle text | 8 lines / 512 characters per cue |
| Subtitle size / delay | 12–48 px / ±10 seconds |
| Playback speed | 0.5x–2x in 0.25x steps |
| Zoom | 5%–6400% |
| Clipboard open attempts | 5 |
| Slideshow interval | 5 seconds |
| Video resume entries / JSON file size | 256 / 1 MiB |
| Settings JSON file size | 64 KiB |
| Position flush while playing | About every 5 seconds |
| Media timer | 250 ms, only for active playback/slideshow and not minimized |

The resume and settings stores reject corrupt, wrong-version, oversized, or out-of-range data and set the file aside as `*.damaged.json`, start afresh and say so. If the file cannot be read or moved, persistence remains memory-only with a status warning. Writes use same-directory process-specific temporary files and rename replacement. Multiple simultaneous Media instances can overwrite each other's updates (last writer wins).

Folder enumeration, tag/cover reads, image decode/edit, and DIB conversion currently run synchronously on the UI thread. Large files can therefore briefly block interaction. The shell folder picker uses a 260-unit path buffer; longer selections fail visibly rather than being truncated. No startup, decode, playback, memory, CPU, or power measurement has been made; “fast” is a goal, not a verified result.

## Architecture and verification

`src/library.rs`, `music.rs`, `edit.rs`, `subtitles.rs`, `settings.rs`, `positions.rs`, `image.rs`, `view.rs`, `playback.rs`, and `session.rs` are headless. Integration tests generate PNG/JPEG/WebP/GIF/BMP and ID3/cover fixtures in memory; no media or binaries are committed. Fake backends cover tags, subtitles, image operations, playback, clipboard, queue failure atomicity, repeat, slideshow, resume, and settings. `src/platform/windows*` contains the thin Win32/Media Foundation/SMTC adapter.

Media Foundation starts with `MFSTARTUP_NOSOCKET`, reads a canonical local file through `MFCreateFile`, and uses `MF_MEDIA_ENGINE_PLAYBACK_HWND`. UNC and device paths are rejected. A replacement engine is created and configured with saved volume/rate before the old one is shut down; backend `open` errors must preserve the previous item. There is no ffmpeg/mpv worker.

```sh
cd apps/media
cargo fmt --package media -- --check
cargo test --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo check --locked --all-targets --target x86_64-pc-windows-msvc
cargo clippy --locked --all-targets --target x86_64-pc-windows-msvc -- -D warnings
```

The agent ran these on Linux with Rust/Cargo 1.100.1: **43 portable tests passed**, formatting and strict Linux/MSVC Clippy passed, and the MSVC all-target compile-check passed. **`cargo-deny` and `cargo-audit` are not installed, so those licence/advisory scans were not run.** Exact resolved packages and declared licences were inventoried with `cargo metadata`; no GPL/LGPL/AGPL/SSPL expression appears. **Nothing ran on Windows.** See [DESIGN.md](../../docs/media/DESIGN.md) for architecture and risks, [OWNER-TEST.md](../../docs/media/OWNER-TEST.md) for acceptance steps, and [SBOM.md](SBOM.md) for every resolved package's exact version, licence, URL, and rationale.
