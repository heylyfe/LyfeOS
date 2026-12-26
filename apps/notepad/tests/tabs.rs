//! Tabs: order, switching, the strip's labels and sizes, and restoring them all.

mod common;

use common::{abs, test_app};
use notepad::fake::FakeFs;
use notepad::tab_strip;
use notepad::{App, TabId};
use std::sync::Arc;

fn three(app: &mut App) -> [TabId; 3] {
    [app.new_tab(), app.new_tab(), app.new_tab()]
}

fn order(app: &App) -> Vec<TabId> {
    app.tabs().iter().map(|tab| tab.id).collect()
}

#[test]
fn switching_goes_both_ways_and_by_number() {
    let mut app = test_app(&Arc::new(FakeFs::new()), "/data");
    app.cycle_tab_back();
    app.activate_number(1);
    assert_eq!(app.active_tab_id(), None);
    let [a, b, c] = three(&mut app);
    app.cycle_tab();
    assert_eq!(app.active_tab_id(), Some(a));
    app.cycle_tab_back();
    assert_eq!(app.active_tab_id(), Some(c));
    app.activate_number(2);
    assert_eq!(app.active_tab_id(), Some(b));
    app.activate_number(8); // no eighth tab: nothing happens
    assert_eq!(app.active_tab_id(), Some(b));
    app.activate_number(9); // 9 is always the last one
    assert_eq!(app.active_tab_id(), Some(c));
}

#[test]
fn moving_a_tab_keeps_the_one_in_front() {
    let mut app = test_app(&Arc::new(FakeFs::new()), "/data");
    let [a, b, c] = three(&mut app);
    app.activate_tab(b).unwrap();
    app.move_tab(a, 2).unwrap();
    assert_eq!(order(&app), [b, c, a]);
    assert_eq!(app.active_tab_id(), Some(b));
    app.move_tab(b, 99).unwrap();
    assert_eq!(order(&app), [c, a, b]);
    assert_eq!(app.active_tab_id(), Some(b));
    assert!(app.move_tab(1234, 0).is_err());
}

#[test]
fn every_tab_and_its_unsaved_text_comes_back_in_order() {
    let fs = Arc::new(FakeFs::new());
    let file = abs("/a.txt");
    fs.put_file_direct(&file, b"one");
    {
        let mut app = test_app(&fs, "/data");
        let a = app.open_file(&file).unwrap();
        app.set_caret(a, 3).unwrap();
        app.insert_text(a, " more").unwrap();
        let empty = app.new_tab();
        let note = app.new_tab();
        app.insert_text(note, "draft").unwrap();
        app.move_tab(note, 0).unwrap();
        app.activate_tab(empty).unwrap();
        for id in [a, note] {
            app.autosave_now(id).unwrap();
        }
        app.save_session_now().unwrap();
    }
    let mut app = test_app(&fs, "/data");
    assert!(app.restore_session().unwrap().warnings.is_empty());
    let ids = order(&app);
    let shown: Vec<(String, bool, String)> = ids
        .iter()
        .map(|id| {
            let tab = app.tab_mut(*id).unwrap();
            let len = tab.buffer.scanned_len();
            (
                tab.title.clone(),
                tab.dirty,
                tab.buffer.slice(0, len).unwrap(),
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("Untitled-2".into(), true, "draft".into()),
            ("a.txt".into(), true, "one more".into()),
            ("Untitled-1".into(), false, String::new()),
        ]
    );
    assert_eq!(app.active_tab_id(), Some(ids[2]));
}

#[test]
fn strip_names_and_tooltips() {
    assert_eq!(tab_strip::accessible_name("a.txt", false), "a.txt");
    assert_eq!(tab_strip::accessible_name("a.txt", true), "a.txt (unsaved)");
    let path = abs("/notes/a.txt");
    assert_eq!(
        tab_strip::tooltip(Some(&path), "a.txt"),
        path.display().to_string()
    );
    assert_eq!(tab_strip::tooltip(None, "Untitled-1"), "Untitled-1");
}

#[test]
fn tabs_share_the_width_within_limits_and_scale_with_dpi() {
    assert_eq!(tab_strip::item_width(900, 2, 96), 220);
    assert_eq!(tab_strip::item_width(900, 6, 96), 150);
    assert_eq!(tab_strip::item_width(900, 100, 96), 56);
    assert_eq!(tab_strip::item_width(1800, 2, 192), 440);
    assert_eq!(tab_strip::item_width(0, 0, 96), 56);
}

#[test]
fn a_dragged_tab_lands_under_the_pointer() {
    // Three tabs, 100 wide, the first starting at 2.
    assert_eq!(tab_strip::drop_index(-50, 2, 100, 3), 0);
    assert_eq!(tab_strip::drop_index(101, 2, 100, 3), 0);
    assert_eq!(tab_strip::drop_index(102, 2, 100, 3), 1);
    assert_eq!(tab_strip::drop_index(5000, 2, 100, 3), 2);
    // Scrolled: the first tab is off to the left.
    assert_eq!(tab_strip::drop_index(10, -198, 100, 3), 2);
}
