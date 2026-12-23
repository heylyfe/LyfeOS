# Safe Changes Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Two apps that save settings at once lose nothing, and an update closes an open app, opens the new version, and never happens during a game.

**Architecture:** Every save of the shared settings and of their history holds a lock file and starts from what is saved now. The Updater already puts a new version next to the old one and switches in one step, so an app is switched first, then closed and opened: there is no moment without a working version.

**Tech stack:** Rust, `std::fs::File` locks, Win32 windows and processes.

**Spec:** stage 2 of [2026-12-23-os-order.md](2026-12-23-os-order.md).

## What was wrong

- `PerUserConfigBackend::write` reads the file again before it saves, but nothing stops a second app in between, so one change could be lost.
- Settings, Screenshot and Sketch share `history.bin`. Each wrote back the history it had read when it opened, and each refused a history that names a setting it does not know.
- After an update, the old version stayed open until the user closed it, and nothing asked whether a game runs.

## Global Constraints

- No admin, no service, no polling, no killed programs. An app that does not want to close stays open.
- Only programs from the app's own folder in `Programs\LyfeOS` are asked to close.
- Works without Session. Without it nobody knows about games, so updates go on.
- No claim about Windows that was not tried on Windows.

## Review Focus

1. An app holds the settings lock and hangs or crashes: others wait a moment and then say so, and a crash frees the lock.
2. Unsaved work: the app asks its own question, and "cancel" keeps it open on the old version.
3. Updates updates itself: it does not close itself in the middle.
4. An app that hides when it is closed (Search): said honestly, not opened twice.
5. A game starts halfway through "Update all": the app at hand is finished, the rest wait.

### Task 1: One save at a time

**Files:** `apps/settings/src/{lock,config_backend,persistence,store,lib}.rs`, `apps/settings/tests/together.rs`

**Produces:** `Lock::of(&Path) -> io::Result<Lock>` (waits up to 5 s, freed on drop or crash), `Persistence::lock(&self) -> Result<Option<Lock>, PersistenceError>` (default `None`)

- [ ] Tests: 4 processes each save 25 different values and all 100 are there; two open stores each make a change and the history has both; a history with an unknown setting opens and keeps it; a held lock gives an error, not a lost change.
- [ ] See them fail, implement, see them pass on Linux and in Wine, commit.

### Task 2: Killed at any step

**Files:** `apps/updater/tests/killed.rs`

- [ ] Test: a child process updates and is aborted at its first, second, third ... step (each download, each event, before and after the switch). After each: the active version is the old or the new one, complete, and the next update works.
- [ ] Run on Linux and in Wine. If a step fails, fix the Updater. Commit.

### Task 3: Close and open again

**Files:** `apps/setup/src/running.rs` (Windows only), `apps/setup/src/lib.rs`, `apps/setup/Cargo.toml`, `apps/setup/tests/running.rs`

**Produces:** `Running::find(app_root: &Path) -> Option<Running>`, `Running::close(self, wait: Duration) -> bool`, `reopen(app_root: &Path) -> io::Result<()>`

- [ ] Test in Wine with a small example program: found by its folder, closed and really gone; one that refuses is left open and gives `false`; a program outside the folder is not found; `find` never gives this process.
- [ ] Implement with `EnumWindows` and `WM_CLOSE`. A window that is blocked by its own question gets no message. Commit.

### Task 4: The Updates window and `setup update`

**Files:** `apps/session/src/windows.rs` (`game_runs() -> bool`), `apps/updater/app/src/{lib,windows}.rs`, `apps/setup/cli/src/main.rs`, docs

**Produces:** `updates_app::summary(&Done) -> String`

- [ ] Tests for every sentence of the summary.
- [ ] Ask once before closing open apps. Refuse during a game, and stop between two apps when one starts.
- [ ] Try it in Wine with a real signed pack. Owner test steps, DESIGN and ROADMAP lines. Commit.
