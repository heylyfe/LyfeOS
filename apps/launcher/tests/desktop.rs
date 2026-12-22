use launcher_core::{
    Activation, Config, Desktop, Item, ItemKind, Launcher, OpenWindow, RankedItem, RecentStore,
    SearchProvider, SoundApp, WindowAction,
};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

struct OneApp;

impl SearchProvider for OneApp {
    fn apps(&mut self) -> Vec<Item> {
        Vec::new()
    }

    fn search(&mut self, _query: &str, _limit: usize, _files: bool) -> Vec<RankedItem> {
        let path = PathBuf::from("discord.lnk");
        let item = Item::new("app:discord", "Discord", "", ItemKind::WindowsApp, path);
        vec![RankedItem::new(item, 1_000)]
    }
}

struct FakeDesktop(Rc<RefCell<Vec<String>>>);

impl Desktop for FakeDesktop {
    fn windows(&mut self) -> Vec<OpenWindow> {
        [
            (1, "#general - Discord", "Discord"),
            (2, "shopping.txt - Notepad", "Notepad"),
            (3, "Discount list - Notepad", "Notepad"),
        ]
        .map(|(id, title, app)| OpenWindow {
            id,
            title: title.into(),
            app: app.into(),
        })
        .into()
    }

    fn sounds(&mut self) -> Result<Vec<SoundApp>, String> {
        Ok(vec![SoundApp {
            app: "Discord".into(),
            muted: false,
        }])
    }

    fn act(&mut self, window: isize, action: WindowAction) -> Result<(), String> {
        self.0.borrow_mut().push(format!("{action:?} {window}"));
        Ok(())
    }

    fn mute(&mut self, app: &str, muted: bool) -> Result<(), String> {
        self.0.borrow_mut().push(format!("mute {app} {muted}"));
        Ok(())
    }
}

/// Runs the first result of `query` and returns it with what the desktop was told.
fn run(query: &str) -> (Item, Vec<String>, Result<Activation, String>) {
    let calls = Rc::new(RefCell::new(Vec::new()));
    let folder = tempfile::tempdir().expect("folder");
    let recents = RecentStore::load(folder.path().join("recents.json"), 4);
    let mut launcher = Launcher::new(OneApp, folder.path().into(), recents, Config::default())
        .with_desktop(Box::new(FakeDesktop(Rc::clone(&calls))));
    let first = launcher.query(query).swap_remove(0);
    let done = launcher.activate(&first, daily_core::time::system_now());
    let calls = calls.borrow().clone();
    (first, calls, done)
}

#[test]
fn an_open_window_comes_before_opening_the_app_again() {
    let (first, calls, done) = run("discord");
    assert_eq!(first.title, "#general - Discord");
    assert_eq!(calls, ["Switch 1"]);
    assert_eq!(done, Ok(Activation::Done { restore: false }));
    assert_eq!(run("shop note").1, ["Switch 2"]);
}

#[test]
fn typed_actions_come_first() {
    let (first, calls, done) = run("Mute discord");
    assert_eq!(first.title, "Mute Discord");
    assert_eq!(calls, ["mute Discord true"]);
    assert_eq!(done, Ok(Activation::Done { restore: true }));
    assert_eq!(run("unmute disc").1, ["mute Discord false"]);
    assert_eq!(run("close shopping").1, ["Close 2"]);
    assert_eq!(run("minimise general").1, ["Minimize 1"]);
}

#[test]
fn an_action_never_guesses_its_target() {
    // "shpng" matches "shopping" loosely; that must not close anything.
    let (first, calls, _) = run("close shpng");
    assert_eq!(first.kind, ItemKind::WindowsApp);
    assert!(calls.is_empty());
    let (first, calls, _) = run("mute spotify");
    assert!(first.title.contains("spotify"));
    assert!(calls.is_empty());
}
