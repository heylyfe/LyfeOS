use notepad::editor::{App, Config};
use notepad::fake::FakeFs;
use notepad::palette::{
    CommandId, CommandPalette, PaletteItem, PaletteItemId, PaletteMode, PaletteOutcome,
    COMMAND_DEFINITIONS,
};
use notepad::vault::Date;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn app() -> App {
    let fs = Arc::new(FakeFs::new());
    fs.put_file_direct(Path::new("/a.txt"), b"hello");
    fs.put_file_direct(Path::new("/b.txt"), b"beta");
    fs.put_file_direct(Path::new("/vault/A.md"), b"# Alpha\n\n[[B]]\n\nbodyneedle");
    fs.put_file_direct(Path::new("/vault/B.md"), b"# Beta");
    fs.put_file_direct(
        Path::new("/vault/Inbox/2024-02-29-clipboard-7-inbox.md"),
        b"---\ntitle: \"Inbox Note\"\n---\n\nexternalneedle",
    );
    let mut config = Config::for_data_dir(PathBuf::from("/data"));
    config.default_vault = PathBuf::from("/vault");
    App::new(fs, config)
}

fn command(palette: &mut CommandPalette, app: &mut App, id: CommandId) -> PaletteItem {
    palette
        .items(app)
        .unwrap()
        .into_iter()
        .find(|item| item.id == PaletteItemId::Command(id))
        .unwrap()
}

#[test]
fn command_filter_and_selection_are_deterministic() {
    let mut app = app();
    let mut palette = CommandPalette::new();
    assert_eq!(
        palette.items(&mut app).unwrap().len(),
        COMMAND_DEFINITIONS.len()
    );
    palette.set_query("graph");
    let items = palette.items(&mut app).unwrap();
    assert!(items
        .iter()
        .any(|item| item.id == PaletteItemId::Command(CommandId::Graph)));
    palette.set_query("syntax");
    assert!(palette
        .items(&mut app)
        .unwrap()
        .iter()
        .any(|item| { item.id == PaletteItemId::Command(CommandId::Settings) }));
    palette.move_selection(1, 3);
    assert_eq!(palette.selected_index(), 1);
    palette.move_selection(-99, 3);
    assert_eq!(palette.selected_index(), 0);
    palette.move_selection(99, 3);
    assert_eq!(palette.selected_index(), 2);
    palette.move_selection(1, 0);
    assert_eq!(palette.selected_index(), 0);
}

#[test]
fn editor_commands_execute_and_recent_opens_the_original_index() {
    let mut app = app();
    let mut palette = CommandPalette::new();
    let item = command(&mut palette, &mut app, CommandId::NewTab);
    assert_eq!(
        palette.execute(&mut app, &item).unwrap(),
        PaletteOutcome::Close
    );
    assert_eq!(app.tabs().len(), 1);

    let id = app.open_file(Path::new("/a.txt")).unwrap();
    app.set_caret(id, 0).unwrap();
    app.insert_text(id, "x").unwrap();
    let item = command(&mut palette, &mut app, CommandId::Undo);
    palette.execute(&mut app, &item).unwrap();
    assert_eq!(app.tab_mut(id).unwrap().buffer.text().unwrap(), "hello");
    let item = command(&mut palette, &mut app, CommandId::Redo);
    palette.execute(&mut app, &item).unwrap();
    assert_eq!(app.tab_mut(id).unwrap().buffer.text().unwrap(), "xhello");
    let item = command(&mut palette, &mut app, CommandId::Save);
    palette.execute(&mut app, &item).unwrap();
    assert!(!app.tab(id).unwrap().dirty);
    let item = command(&mut palette, &mut app, CommandId::ToggleWrap);
    palette.execute(&mut app, &item).unwrap();
    assert!(app.tab(id).unwrap().wrap);
    let item = command(&mut palette, &mut app, CommandId::ZoomIn);
    palette.execute(&mut app, &item).unwrap();
    assert!(app.tab(id).unwrap().zoom > 1.0);
    let item = command(&mut palette, &mut app, CommandId::ZoomOut);
    palette.execute(&mut app, &item).unwrap();
    assert!((app.tab(id).unwrap().zoom - 1.0).abs() < 0.0001);
    let item = command(&mut palette, &mut app, CommandId::Settings);
    assert_eq!(
        palette.execute(&mut app, &item).unwrap(),
        PaletteOutcome::OpenSettings
    );

    app.open_file(Path::new("/b.txt")).unwrap();
    let item = command(&mut palette, &mut app, CommandId::OpenRecent);
    assert_eq!(
        palette.execute(&mut app, &item).unwrap(),
        PaletteOutcome::ModeChanged
    );
    assert_eq!(palette.mode(), PaletteMode::Recent);
    palette.set_query("a.txt");
    let items = palette.items(&mut app).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].id, PaletteItemId::Recent(1));
    palette.execute(&mut app, &items[0]).unwrap();
    assert_eq!(
        app.active_tab().unwrap().path.as_deref(),
        Some(Path::new("/a.txt"))
    );
}

#[test]
fn vault_commands_search_open_notes_daily_note_and_graph() {
    let mut app = app();
    app.open_vault(Path::new("/vault")).unwrap();
    let mut palette = CommandPalette::new();
    palette.set_mode(PaletteMode::VaultNotes);
    palette.set_query("Alpha");
    let items = palette.items(&mut app).unwrap();
    assert_eq!(items[0].id, PaletteItemId::VaultNote("A.md".to_string()));
    palette.execute(&mut app, &items[0]).unwrap();
    assert_eq!(
        app.active_tab().unwrap().path.as_deref(),
        Some(Path::new("/vault/A.md"))
    );

    palette.set_mode(PaletteMode::VaultSearch);
    palette.set_query("externalneedle");
    let items = palette.items(&mut app).unwrap();
    assert_eq!(
        items[0].id,
        PaletteItemId::VaultNote("Inbox/2024-02-29-clipboard-7-inbox.md".to_string())
    );
    palette.execute(&mut app, &items[0]).unwrap();

    palette.set_mode(PaletteMode::Commands);
    let item = command(&mut palette, &mut app, CommandId::DailyNote);
    palette.execute(&mut app, &item).unwrap();
    let daily_path = Path::new("/vault/Daily").join(format!("{}.md", Date::today_utc().iso()));
    assert_eq!(
        app.active_tab().unwrap().path.as_deref(),
        Some(daily_path.as_path())
    );
    let item = command(&mut palette, &mut app, CommandId::RebuildIndex);
    palette.execute(&mut app, &item).unwrap();
    let item = command(&mut palette, &mut app, CommandId::Graph);
    assert_eq!(
        palette.execute(&mut app, &item).unwrap(),
        PaletteOutcome::OpenGraph
    );
    let item = command(&mut palette, &mut app, CommandId::QuickSwitch);
    assert_eq!(
        palette.execute(&mut app, &item).unwrap(),
        PaletteOutcome::ModeChanged
    );
    assert_eq!(palette.mode(), PaletteMode::VaultNotes);
    palette.set_mode(PaletteMode::Commands);
    let item = command(&mut palette, &mut app, CommandId::FullTextSearch);
    assert_eq!(
        palette.execute(&mut app, &item).unwrap(),
        PaletteOutcome::ModeChanged
    );
    assert_eq!(palette.mode(), PaletteMode::VaultSearch);
}
