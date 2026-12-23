# One Gaming State Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Session knows whether a game is running and tells every LyfeOS app, so they all go quiet together and come back together.

**Architecture:** Session looks at the window in front when Windows says it changed, decides with a small tested state machine, and publishes one new event. Apps read one function, `session_core::gaming()`. A setting, `gaming.mode`, lets the owner force it on or off from Settings or Control Centre.

**Tech Stack:** Rust 2021, `windows-sys` 0.61.2 in Session, the named pipe protocol 1 of PR #154. No new third-party crate.

**Spec:** `docs/session/DESIGN.md` ("What this makes possible", item 1), `docs/resource-engine/DESIGN.md` section 5.1 (detection rules and times), and stage 1 of `docs/superpowers/plans/2026-12-23-os-order.md`.

**Start from:** `claude/project-thread-fpiwkn` (PR #154), or `vibe/main` once #154 is merged there.

## Global Constraints

- No injection, no in-context hooks, no kernel parts. `SetWinEventHook` only with `WINEVENT_OUTOFCONTEXT`. Open another process only with `PROCESS_QUERY_LIMITED_INFORMATION`.
- Enter gaming after 5 continuous seconds of evidence, leave after 15 without it.
- Full screen means the window covers at least 99% of its monitor's width and height (`rcMonitor`, not `rcWork`).
- No repeating timer. A timer may run once, and only while a decision is open or once 30 seconds after the front window changed.
- `PROTOCOL` stays 1. Older apps skip the new event.
- Every app works the same as today when Session is not running.
- Session sends that a game runs, never which one.
- User-facing words are plain and never promise more FPS.
- Update each changed app's `Cargo.lock`, and its `SBOM.md` where it has one. Never push to `main`. Put `[skip ci]` in commit messages: there are no Actions minutes left.
- Windows checks on Linux: `rustup target add x86_64-pc-windows-gnu`, mingw-w64, Wine, `Xvfb :9` with `DISPLAY=:9`, and `CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER` set to a script that runs Wine under `env -i`. Wine is not Windows; say "tried in Wine" and no more.

Below, `WIN` stands for `--target x86_64-pc-windows-gnu`.

## Review Focus

1. Session ends or crashes while a game runs: apps go back to normal and do not stay quiet for ever. (Task 3)
2. Alt+Tab out of a game for a few seconds: nothing changes, and no model loads. (Task 3)
3. A game launcher fills the screen: that is not a game. (Task 1)
4. Anti-cheat hides the game's path: no crash, and exclusive full screen still counts. (Task 4)
5. The settings file holds an unknown `gaming.mode`: it counts as `auto`. (Task 3)

## Files

| File | Job |
|---|---|
| `apps/resource-engine/src/games.rs` (new) | Which paths are games. The only list of game folders |
| `apps/settings/src/providers/gaming.rs` (new) | The setting `gaming.mode` |
| `apps/session/src/gaming.rs` (new) | The rules and times. No Windows calls |
| `apps/session/src/front.rs` (new, Windows only) | What is in front right now |
| `apps/session/src/{lib,hub,windows,main}.rs` | The event, `gaming()`, `listen()`, and the wiring |
| `apps/{daily-core,launcher,mail,jarvis-host,control-centre}` | Use it |

---

### Task 1: One list of game folders

**Files:**
- Create: `apps/resource-engine/src/games.rs`
- Modify: `apps/resource-engine/src/lib.rs`, `apps/workspaces/src/safety.rs`, `apps/workspaces/Cargo.toml`, `apps/resource-engine-bench/src/sensors/windows/foreground.rs`

**Interfaces:**
- Produces: `resource_engine::is_game_path(exe: &str) -> bool`, `resource_engine::GAME_FOLDERS: &[&str]`

- [ ] **Step 1: Write the failing test** in `games.rs`

```rust
#[test]
fn games_are_known_by_their_folder_and_launchers_are_not_games() {
    for game in [
        r"D:\SteamLibrary\steamapps\common\Battlefield 6\bf6.exe",
        "d:/steamapps/common/x/y.exe",
        r"C:\XboxGames\Forza\Content\forza.exe",
        r"C:\Program Files\EA Games\Battlefield 6\bf6.exe",
    ] {
        assert!(is_game_path(game), "{game}");
    }
    for other in [
        "",
        r"C:\Windows\explorer.exe",
        r"C:\Program Files (x86)\Steam\steam.exe",
        r"C:\Program Files (x86)\Epic Games\Launcher\Portal\Binaries\Win64\EpicGamesLauncher.exe",
        r"C:\Riot Games\Riot Client\RiotClientServices.exe",
        r"C:\Program Files (x86)\Battle.net\Battle.net.exe",
    ] {
        assert!(!is_game_path(other), "{other}");
    }
}
```

- [ ] **Step 2: Run it, expect a compile error:** `cargo test --manifest-path apps/resource-engine/Cargo.toml games`
- [ ] **Step 3: Implement.** Move `PATH_PARTS` out of Workspaces' `safety.rs` unchanged as `GAME_FOLDERS`. A path is a game when it holds one of them (lower case, `/` read as `\`) and its file name is not `epicgameslauncher.exe`, `epicwebhelper.exe`, `riotclientservices.exe`, `riotclientux.exe`, `riot client.exe`, `battle.net.exe` or `battle.net launcher.exe`.
- [ ] **Step 4: Use it.** `DenyList::is_game` returns true for `is_game_path(exe)` or a folder the user added to `path_parts`; `DenyList::default().path_parts` stays the full list, so `denies` still refuses launchers. To tell the two apart, `is_game` checks only the `path_parts` that are not in `GAME_FOLDERS`. In `foreground.rs`, evidence needs `allowlist_match || is_game_path(path)`, so JARVIS knows games without a hand-made list.
- [ ] **Step 5: Run and expect all to pass:** `cargo test` for `apps/resource-engine` and `apps/workspaces`, then `cargo check WIN --manifest-path apps/resource-engine-bench/Cargo.toml`
- [ ] **Step 6: Commit:** `Games: one list of game folders for Workspaces and Resource Engine [skip ci]`

### Task 2: The setting

**Files:**
- Create: `apps/settings/src/providers/gaming.rs`
- Modify: `apps/settings/src/providers/mod.rs`, `apps/settings/src/lib.rs`, `apps/settings/app/src/names.rs`
- Test: `apps/settings/tests/providers.rs`

**Interfaces:**
- Produces: `settings::GAMING_MODE: &str = "gaming.mode"`, `settings::GamingSettingsProvider`

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn gaming_mode_is_a_choice_and_starts_on_auto() {
    let schema = settings::schema_for_key(settings::GAMING_MODE).unwrap();
    assert_eq!(schema.default_value().as_str(), Some("auto"));
    for good in ["auto", "on", "off"] {
        assert!(schema.validate(&SettingValue::from(good)).is_ok(), "{good}");
    }
    assert!(schema.validate(&SettingValue::from("maybe")).is_err());
}
```

- [ ] **Step 2: Run it, expect it to fail:** `cargo test --manifest-path apps/settings/Cargo.toml gaming_mode`
- [ ] **Step 3: Implement** the provider like `HelperSettingsProvider`, with `SettingRule::Choice`. Add it to `register_providers` and to `schema_for_key`. In `names.rs`: name `Game mode`, words `game gaming quiet jeu fps`, `Unit::None`.
- [ ] **Step 4: Run and expect all to pass:** `cargo test` for `apps/settings` and `apps/settings/app`. The app's `every_setting_has_a_name_and_every_page_is_listed_once` covers the name.
- [ ] **Step 5: Commit:** `Settings: Game mode, automatic by default [skip ci]`

### Task 3: The rules, the event and what apps read

**Files:**
- Create: `apps/session/src/gaming.rs`
- Modify: `apps/session/src/lib.rs`, `apps/session/src/hub.rs`, `apps/session/src/windows.rs` (`join` only)

**Interfaces:**
- Consumes: `settings::GAMING_MODE`
- Produces, in `session_core`:
  - `Event::Gaming { on: bool }`, on the wire `{"event":"gaming","on":true}`
  - `enum Mode { Auto, On, Off }`, `Mode::of(values: &Values) -> Mode`
  - `struct Dwell { enter: Duration, leave: Duration }` (`Copy`), `Default` 5 s and 15 s
  - `Gaming::new(dwell: Dwell)`, `set_mode(&mut self, Mode)`, `look(&mut self, game_in_front: bool, now: Instant) -> Option<Duration>` (how long until the next look is needed), `is_on(&self) -> bool`
  - `Hub::set_gaming(&mut self, on: bool)`
  - `gaming() -> Option<bool>`; `None` means that Session is not connected
  - `listen(on_event: impl FnMut(Event) + Send + 'static)` (Windows): like `join`, but the app is not started again after a crash

- [ ] **Step 1: Write the failing tests** for the rules in `gaming.rs`

```rust
fn after(start: Instant, seconds: u64) -> Instant {
    start + Duration::from_secs(seconds)
}

#[test]
fn a_game_counts_after_five_seconds_and_ends_after_fifteen() {
    let (mut gaming, start) = (Gaming::new(Dwell::default()), Instant::now());
    assert_eq!(gaming.look(true, start), Some(Duration::from_secs(5)));
    assert!(!gaming.is_on());
    assert_eq!(gaming.look(true, after(start, 5)), None);
    assert!(gaming.is_on());
    assert_eq!(gaming.look(false, after(start, 60)), Some(Duration::from_secs(15)));
    assert!(gaming.is_on());
    assert_eq!(gaming.look(false, after(start, 75)), None);
    assert!(!gaming.is_on());
}

#[test]
fn a_short_look_elsewhere_changes_nothing() {
    let (mut gaming, start) = (Gaming::new(Dwell::default()), Instant::now());
    gaming.look(true, start);
    gaming.look(true, after(start, 5));
    gaming.look(false, after(start, 20));
    assert_eq!(gaming.look(true, after(start, 30)), None);
    // The fifteen seconds start again.
    assert_eq!(gaming.look(false, after(start, 36)), Some(Duration::from_secs(15)));
    assert!(gaming.is_on());
}

#[test]
fn the_owner_wins_and_an_unknown_choice_is_automatic() {
    let mut gaming = Gaming::new(Dwell::default());
    gaming.set_mode(Mode::On);
    assert!(gaming.is_on());
    let start = Instant::now();
    gaming.look(true, start);
    gaming.look(true, after(start, 5));
    gaming.set_mode(Mode::Off);
    assert!(!gaming.is_on());
    // The game was still being watched.
    gaming.set_mode(Mode::Auto);
    assert!(gaming.is_on());

    let mode = |value: serde_json::Value| {
        Mode::of(&Values::from([("gaming.mode".to_owned(), value)]))
    };
    assert_eq!(mode(json!({"type": "string", "value": "on"})), Mode::On);
    assert_eq!(mode(json!({"type": "string", "value": "off"})), Mode::Off);
    assert_eq!(mode(json!({"type": "string", "value": "maybe"})), Mode::Auto);
    assert_eq!(mode(json!(7)), Mode::Auto);
    assert_eq!(Mode::of(&Values::new()), Mode::Auto);
}
```

- [ ] **Step 2: Write the failing tests** for the hub in `hub.rs`, and for what an app reads in `lib.rs`

```rust
#[test]
fn a_game_is_told_once_and_to_an_app_that_starts_during_it() {
    let mut hub = Hub::default();
    let (early, _) = hub.join(1, None);
    hub.set_gaming(true);
    hub.set_gaming(true);
    let (late, _) = hub.join(2, None);
    hub.set_gaming(false);
    let on = r#"{"event":"gaming","on":true}"#;
    let off = r#"{"event":"gaming","on":false}"#;
    assert_eq!(early.try_iter().collect::<Vec<_>>(), [on, off]);
    assert_eq!(late.try_iter().collect::<Vec<_>>(), [on, off]);
}

#[test]
fn an_app_is_not_quiet_for_ever_when_session_goes() {
    let state = State::default();
    assert_eq!(state.gaming(), None);
    state.heard(&Event::Joined);
    assert_eq!(state.gaming(), Some(false));
    state.heard(&Event::Gaming { on: true });
    assert_eq!(state.gaming(), Some(true));
    state.lost();
    assert_eq!(state.gaming(), None);
}
```

`State` is private: one `AtomicU8`, and one `static` of it behind `gaming()`.

- [ ] **Step 3: Run them, expect compile errors:** `cargo test --manifest-path apps/session/Cargo.toml --lib`
- [ ] **Step 4: Implement.** `join` and `listen` share one loop. It calls `heard` before `on_event`, and `lost` when the events end. `listen` starts its thread only on its first call in a process, so an app may call it from two places. An app uses `join` or `listen`, never both. `Hub::join` puts the gaming line in the new listener's queue when a game runs. `gaming()` also exists off Windows, where it is always `None`.
- [ ] **Step 5: Run and expect all to pass**, the old tests too: the command of step 3, then `cargo check WIN --manifest-path apps/session/Cargo.toml`
- [ ] **Step 6: Commit:** `Session: the gaming state and how apps read it [skip ci]`

### Task 4: Session sees the game

**Files:**
- Create: `apps/session/src/front.rs`, `apps/session/examples/fake_game.rs`
- Modify: `apps/session/src/windows.rs`, `apps/session/src/main.rs`, `apps/session/Cargo.toml` (`resource-engine`; features `Win32_Graphics_Gdi`, `Win32_UI_Accessibility`, `Win32_UI_Shell`), `docs/session/DESIGN.md`
- Test: `apps/session/tests/session.rs`

**Interfaces:**
- Consumes: `is_game_path`, `Gaming`, `Dwell`, `Mode`, `Hub::set_gaming`
- Produces: `Config.dwell: Dwell`; `front::Front { exe: Option<String>, full_screen: bool, exclusive: bool }`, `Front::now() -> Front`, `Front::is_game(&self) -> bool`

- [ ] **Step 1: Write the failing rule test** in `front.rs`

```rust
#[test]
fn only_a_full_screen_game_counts() {
    let game = Some(r"D:\steamapps\common\a\a.exe".to_owned());
    let video = Some(r"C:\Program Files\VLC\vlc.exe".to_owned());
    let front = |exe: &Option<String>, full_screen, exclusive| Front {
        exe: exe.clone(),
        full_screen,
        exclusive,
    };
    assert!(front(&game, true, false).is_game());
    assert!(!front(&game, false, false).is_game());
    assert!(!front(&video, true, false).is_game());
    // Anti-cheat may hide the path. Exclusive full screen is enough.
    assert!(front(&None, true, true).is_game());
    assert!(!front(&None, true, false).is_game());
}
```

- [ ] **Step 2: Write the failing whole test** in `tests/session.rs`. `fake_game.rs` opens a borderless window over the whole monitor, brings it to the front, and closes it when a file `leave` appears beside it. Give the tests' `config` a dwell of 300 ms and 600 ms.

```rust
#[test]
fn a_full_screen_game_and_the_switch_reach_every_app() {
    let test = Test::start("gaming");
    let events = test.events();
    let folder = test.folder.join("steamapps/common/fake");
    std::fs::create_dir_all(&folder).unwrap();
    let game = folder.join("game.exe");
    std::fs::copy(example("fake_game"), &game).unwrap();
    let mut running = std::process::Command::new(&game).spawn().unwrap();
    // `news` keeps sending WM_DISPLAYCHANGE, which also makes Session look:
    // Wine may not report a new front window. It skips DisplayChanged.
    assert_eq!(test.news(&events), Event::Gaming { on: true });
    std::fs::write(folder.join("leave"), "").unwrap();
    running.wait().unwrap();
    assert_eq!(test.news(&events), Event::Gaming { on: false });

    test.save(r#"{"gaming.mode":{"type":"string","value":"on"}}"#);
    let mut heard = vec![next(&events), next(&events)];
    heard.retain(|event| matches!(event, Event::Gaming { .. }));
    assert_eq!(heard, [Event::Gaming { on: true }]);
    test.stop();
}
```

`example(name)` is the path that the crash test already builds for `probe`, taken out into a function. `Test::news(&self, &Receiver<Event>) -> Event` gives up after 20 seconds like `next`.

- [ ] **Step 3: Run them, expect them to fail:** `cargo test WIN --manifest-path apps/session/Cargo.toml`
- [ ] **Step 4: Implement `Front::now()`.** `exclusive` is `SHQueryUserNotificationState` answering `QUNS_RUNNING_D3D_FULL_SCREEN`. That call answers "busy" for many games ([report](https://learn.microsoft.com/en-us/answers/questions/1086527/shqueryusernotificationstate-returns-quns-busy-ins)), which is why the folder rule exists too. Any call that fails gives `None` or `false`, never an error.
- [ ] **Step 5: Wire it.**
  - Look at each `EVENT_SYSTEM_FOREGROUND`, at `WM_DISPLAYCHANGE` and at the one-shot `WM_TIMER`. The hook belongs to the thread with the message loop, and its callback gets no user data: keep Session's window in a `thread_local`, because the tests run several Sessions in one process.
  - After a look, set the timer to what `Gaming::look` returns. When it returns `None` after a front change and no game is on, set it once to 30 seconds, for a game that goes full screen late.
  - Read the mode when Session starts and at each settings change. After every look and mode change call `Hub::set_gaming(gaming.is_on())`, with one lock held over both so that the last word is right.
  - `main` calls `SetProcessDpiAwarenessContext` as `crates/design-tokens` does, so the window and monitor sizes are in the same units.
  - `session status` also prints `gaming   yes` or `gaming   no`. Add `gaming: bool` with `#[serde(default)]` to `Reply::Status`.
- [ ] **Step 6: Run and expect all to pass:** the command of step 3, then the `--lib` tests on Linux.
- [ ] **Step 7: Write it down** in `docs/session/DESIGN.md`: the event, the detection rule, what it opens and never opens, that exclusive full screen counts for any program (Workspaces does this already; the Resource Engine design asked for a listed game), and these limits: a borderless game outside the known folders needs the switch, and Alt+Tab for more than 15 seconds ends the state.
- [ ] **Step 8: Commit:** `Session: tell every app when a game runs [skip ci]`

### Task 5: Clock, Calendar, Launcher and Mail go quiet

**Files:**
- Modify: `apps/daily-core/src/runtime.rs`, `apps/daily-core/Cargo.toml`, `apps/launcher/src/system.rs`, `apps/mail/src/worker.rs`, `apps/mail/src/windows.rs`, `apps/mail/Cargo.toml`

**Interfaces:**
- Consumes: `session_core::{gaming, listen}`
- Produces: `daily_core::runtime::activity(gaming: Option<bool>) -> PolicyState`; `mail_core::worker::start(connect, quiet: impl Fn() -> bool + Send + 'static, tell)`

- [ ] **Step 1: Write the failing tests**

```rust
// apps/daily-core/src/runtime.rs
#[test]
fn only_a_known_game_makes_it_quiet() {
    assert_eq!(activity(Some(true)), PolicyState::Gaming);
    assert_eq!(activity(Some(false)), PolicyState::Normal);
    assert_eq!(activity(None), PolicyState::Normal);
}

// apps/mail/src/worker.rs, with the Fake mailbox that is there
#[test]
fn no_automatic_check_during_a_game_but_refresh_works() {
    let quiet = Arc::new(AtomicBool::new(true));
    let (tell, news) = channel();
    let asks = start_every(
        Duration::from_millis(20),
        || Ok(Box::new(Fake { works: true }) as Box<dyn Mailbox>),
        { let quiet = quiet.clone(); move || quiet.load(Ordering::SeqCst) },
        move |item| drop(tell.send(item)),
    );
    assert!(news.recv_timeout(Duration::from_millis(300)).is_err());
    asks.send(Ask::Newest).unwrap();
    assert!(matches!(news.recv_timeout(Duration::from_secs(5)), Ok(News::Newest(_))));
    quiet.store(false, Ordering::SeqCst);
    assert!(matches!(news.recv_timeout(Duration::from_secs(5)), Ok(News::Newest(_))));
}
```

- [ ] **Step 2: Run them, expect compile errors:** `cargo test` for `apps/daily-core` and `apps/mail`
- [ ] **Step 3: Implement.**
  - daily-core: on Windows, an `ActivitySource` that asks `activity(session_core::gaming())` each time replaces `FixedActivity`. `system_notifier` calls `listen(|_| {})`.
  - Launcher: `build_daily` uses `FixedActivity(activity(gaming()))`. It is built anew for each action, and Launcher has already joined Session.
  - Mail: `start` calls the private `start_every(EVERY, ...)`. Only the check that nobody asked for is skipped. The window calls `listen` once and passes `|| session_core::gaming() == Some(true)`.
  - An alarm still pops up: it is `Critical`, and `critical_breaks_through` stays as it is.
- [ ] **Step 4: Run and expect all to pass:** `cargo test` for both, then `cargo build WIN` for `apps/clock`, `apps/calendar`, `apps/launcher` and `apps/mail`. A build, because a check does not link.
- [ ] **Step 5: Commit:** `Clock, Calendar, Launcher, Mail: quiet during a game [skip ci]`

### Task 6: JARVIS follows the same state

**Files:**
- Modify: `apps/jarvis-host/src/resource.rs`, `apps/jarvis-host/src/main.rs`, `apps/jarvis-host/Cargo.toml`, `docs/jarvis/HOST.md`

**Interfaces:**
- Consumes: `session_core::{gaming, listen}`, `notifications_core::ActivityPoll`
- Produces: `resource::WithSession<A, G>::new(own: A, gaming: G)` where `A: ActivityPoll, G: Fn() -> Option<bool>`, itself an `ActivityPoll`

- [ ] **Step 1: Write the failing test** in `resource.rs`

```rust
#[test]
fn session_can_quiet_jarvis_but_never_hide_low_memory() {
    let poll = |own, gaming| {
        WithSession::new(FixedActivity::new(own), move || gaming).poll().unwrap()
    };
    assert_eq!(poll(PolicyState::Normal, Some(true)), PolicyState::Gaming);
    assert_eq!(poll(PolicyState::Pressure, Some(true)), PolicyState::Pressure);
    assert_eq!(poll(PolicyState::Standby, Some(true)), PolicyState::Standby);
    assert_eq!(poll(PolicyState::Normal, Some(false)), PolicyState::Normal);
    // Its own sensors still count, and are all there is without Session.
    assert_eq!(poll(PolicyState::Gaming, Some(false)), PolicyState::Gaming);
    assert_eq!(poll(PolicyState::Gaming, None), PolicyState::Gaming);
}
```

- [ ] **Step 2: Run it, expect a compile error:** `cargo test --manifest-path apps/jarvis-host/Cargo.toml session_can_quiet`
- [ ] **Step 3: Implement**, and wrap the result of `live_activity` in it on Windows. An error from its own sensors passes through unchanged. `HOST.md` says that `--game-allowlist` is now only for games outside the usual folders.
- [ ] **Step 4: Run and expect all to pass:** `cargo test` for `apps/jarvis-host`, then `cargo check WIN` for it
- [ ] **Step 5: Commit:** `JARVIS: go quiet with the other apps during a game [skip ci]`

### Task 7: The Game mode button, and the steps for the PC

**Files:**
- Modify: `apps/control-centre/src/{lib,windows,icons}.rs`, `apps/control-centre/Cargo.toml`, `docs/session/OWNER-TEST.md`, `docs/session/DESIGN.md`, `ROADMAP.md` (Control Centre row)

**Interfaces:**
- Consumes: `settings::{GAMING_MODE, GamingSettingsProvider}`, `session_core::{gaming, listen}`
- Produces: `control_centre_core::{game_mode(path) -> Result<String, String>, set_game_mode(path, mode: &str) -> Result<(), String>, game_label(mode: &str, gaming: Option<bool>) -> (&'static str, bool)}`

- [ ] **Step 1: Write the failing tests** in `lib.rs`

```rust
#[test]
fn the_game_button_says_what_is_true() {
    assert_eq!(game_label("auto", Some(false)), ("Game mode", false));
    assert_eq!(game_label("auto", Some(true)), ("Game found", true));
    assert_eq!(game_label("on", Some(true)), ("Game on", true));
    assert_eq!(game_label("off", Some(false)), ("Game off", false));
    // Nobody would hear it.
    assert_eq!(game_label("on", None), ("Game mode", false));
}

#[test]
fn game_mode_is_saved_beside_the_theme() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("config.json");
    set_theme(&path, "dark").unwrap();
    assert_eq!(game_mode(&path).unwrap(), "auto");
    set_game_mode(&path, "on").unwrap();
    assert_eq!(game_mode(&path).unwrap(), "on");
    assert_eq!(theme(&path).unwrap(), "dark");
}
```

- [ ] **Step 2: Run them, expect compile errors:** `cargo test --manifest-path apps/control-centre/Cargo.toml`
- [ ] **Step 3: Implement.** `theme_store` registers both providers. Add a sixth round button, `Quick::Game`, between Bluetooth and Screenshot, with an original gamepad icon drawn like the others. A press goes from `on` to `auto`, and from `auto` or `off` to `on`. Without Session, a press changes nothing and says `Start Session first`. `listen` posts to the window, which reads the state again.
- [ ] **Step 4: Run and expect all to pass**, then build it for Windows and take pictures in Wine at 100% and 200%. All six labels are whole, Tab reaches the new button, and light, dark and high contrast are readable.
- [ ] **Step 5: Add to `OWNER-TEST.md`**, after the steps that are there:
  1. Start Session, Control Centre and JARVIS. Start a game with anti-cheat, full screen. After 10 seconds, `session.exe status` on a second screen, or right after Alt+Tab, says `gaming   yes`.
  2. Set a Clock timer for 1 minute and go on playing. No pop-up. It is in the notification list afterwards. An alarm does pop up.
  3. Leave the game for 20 seconds. Status says `gaming   no`.
  4. Do 1 and 3 again with the game in borderless mode, and once with a game outside the usual folders. Write down which ones were found.
  5. Press Game mode in Control Centre without a game. It lights up, and goes back to automatic with a second press.
  6. End `session.exe` in Task Manager during a game. Control Centre's button goes dark, and nothing else breaks.
- [ ] **Step 6: Commit, push the branch and open a draft PR into `vibe/main`:** `Control Centre: Game mode [skip ci]`. The PR says that nothing ran on Windows, and that no gain in FPS is measured or claimed.
