//! The popup drawn and typed into without a window. Nothing here touches the
//! real clipboard or keyboard. Set `CLIPBOARD_PICTURES` to a folder to keep
//! the pictures.
use super::*;
use crate::history::History;
use crate::platform::ClipboardSnapshot;
use eframe::egui::{self, pos2, vec2, Modifiers, RawInput, Rect};
use std::sync::Mutex;

#[path = "raster.rs"]
mod raster;

#[derive(Clone, Default)]
struct FakeClipboard(Arc<Mutex<Vec<ClipboardContent>>>);

impl ClipboardBackend for FakeClipboard {
    fn read(&mut self) -> Result<Option<ClipboardSnapshot>, ClipboardError> {
        Ok(None)
    }
    fn write(&mut self, content: &ClipboardContent) -> Result<(), ClipboardError> {
        self.0.lock().unwrap().push(content.clone());
        Ok(())
    }
}

struct Harness {
    app: PopupApp,
    context: Context,
    frame: eframe::Frame,
    written: FakeClipboard,
    canvas: raster::Canvas,
    size: egui::Vec2,
    scale: f32,
    time: f64,
    _temp: tempfile::TempDir,
}

fn sample(history: &mut History, pins: &mut PinStore) {
    let now = unix_time_ms();
    let picture: Vec<u8> = (0..320u32 * 180)
        .flat_map(|at| {
            let (x, y) = ((at % 320) as i32, (at / 320) as i32);
            if (x - 240).pow(2) + (y - 50).pow(2) < 500 {
                [0xF6, 0xD8, 0xC0, 255]
            } else if y > 180 - (90 - (x - 110).abs() / 2).max(30) {
                [0x18, 0x45, 0xF5, 255]
            } else {
                [0xA6, 0xC9, 0xF5, 255]
            }
        })
        .collect();
    let old = [
        (
            ClipboardContent::files(vec![
                "C:\\Users\\sam\\Documents\\plan.md".into(),
                "C:\\Users\\sam\\Documents\\budget.xlsx".into(),
            ]),
            86_400_000 * 2,
        ),
        (
            ClipboardContent::image(320, 180, &picture).unwrap(),
            7_200_000,
        ),
        (
            ClipboardContent::rich_text(
                "Green tea: 70 °C, two minutes.\n緑茶は七十度で二分。".into(),
                b"{\\rtf1 tea}",
            )
            .unwrap(),
            600_000,
        ),
        (
            ClipboardContent::text("https://example.org/articles/how-to-brew-green-tea"),
            5_000,
        ),
    ];
    for (content, age) in old {
        history
            .capture_content(content, Some("C:\\Apps\\editor.exe"), now - age)
            .unwrap();
    }
    let policy = history.config().clone();
    pins.create_pin(
        PinDraft::new(
            ClipboardContent::text("sam@example.org"),
            "Work email",
            "General",
            None,
            now - 86_400_000 * 9,
        ),
        &policy,
    )
    .unwrap();
}

impl Harness {
    fn new(fill: bool) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let mut history = History::default();
        let mut pins = PinStore::default();
        if fill {
            sample(&mut history, &mut pins);
        }
        let mut app = PopupApp::new(
            PopupStores {
                history,
                pins,
                history_storage: Storage::new(temp.path().join("history.json")),
                pin_storage: PinStorage::new(temp.path().join("pins.json")),
                passphrase: None,
            },
            None,
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
            chosen(Shortcut::PasteNext),
        );
        let written = FakeClipboard::default();
        app.backend = Box::new(written.clone());
        app.press_after_hiding = || std::thread::spawn(|| {});
        app.visible = true;
        app.status = Some("Copies are kept while this window is open".into());
        let context = Context::default();
        view::install_fonts(&context);
        let mut harness = Self {
            app,
            context,
            frame: eframe::Frame::_new_kittest(),
            written,
            canvas: raster::Canvas::default(),
            size: vec2(SIZE[0], SIZE[1]),
            scale: 1.0,
            time: 0.0,
            _temp: temp,
        };
        harness.settle();
        harness
    }

    fn run(&mut self, events: Vec<egui::Event>, modifiers: Modifiers) -> egui::FullOutput {
        self.time += 1.0;
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), self.size)),
            time: Some(self.time),
            focused: true,
            modifiers,
            events,
            ..Default::default()
        };
        input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(self.scale);
        let context = self.context.clone();
        let output = context.run(input, |context| self.app.update(context, &mut self.frame));
        self.canvas.take(&output);
        output
    }

    fn settle(&mut self) -> egui::FullOutput {
        for _ in 0..3 {
            self.run(Vec::new(), Modifiers::NONE);
        }
        self.run(Vec::new(), Modifiers::NONE)
    }

    fn press(&mut self, key: Key, modifiers: Modifiers) {
        let event = |pressed| egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        };
        self.run(vec![event(true)], modifiers);
        self.run(vec![event(false)], Modifiers::NONE);
        self.settle();
    }

    fn key(&mut self, key: Key) {
        self.press(key, Modifiers::NONE);
    }

    fn text(&mut self, text: &str) {
        self.run(vec![egui::Event::Text(text.into())], Modifiers::NONE);
        self.settle();
    }

    fn history(&self) -> Vec<u64> {
        self.app.stores.history.search("")
    }

    fn pin(&self) -> u64 {
        self.app.stores.pins.pins()[0].id
    }

    fn picture(&mut self, name: &str) {
        let output = self.settle();
        let size = (
            (self.size.x * self.scale) as usize,
            (self.size.y * self.scale) as usize,
        );
        let pixels = self.canvas.draw(&self.context, output, size);
        if let Some(folder) = std::env::var_os("CLIPBOARD_PICTURES") {
            image::save_buffer(
                std::path::Path::new(&folder).join(format!("{name}.png")),
                &pixels,
                size.0 as u32,
                size.1 as u32,
                image::ExtendedColorType::Rgba8,
            )
            .unwrap();
        }
    }
}

#[test]
fn pictures_of_every_theme_and_state() {
    for (name, theme) in [
        ("light", PopupThemePreference::Light),
        ("dark", PopupThemePreference::Dark),
        ("high-contrast", PopupThemePreference::HighContrast),
    ] {
        let mut harness = Harness::new(true);
        harness.app.theme_preference = theme;
        harness.picture(&format!("after-{name}"));
        harness.press(Key::Comma, Modifiers::COMMAND);
        harness.picture(&format!("after-{name}-settings"));
        let mut empty = Harness::new(false);
        empty.app.theme_preference = theme;
        empty.picture(&format!("after-{name}-empty"));
    }
    let mut harness = Harness::new(true);
    harness.scale = 1.5;
    harness.size = vec2(MIN_SIZE[0], 640.0);
    harness.key(Key::ArrowDown);
    harness.picture("after-narrow-150-percent");
    harness.text("tea");
    harness.picture("after-search");
    let mut harness = Harness::new(true);
    harness.press(Key::P, Modifiers::COMMAND);
    harness.picture("after-editor");
}

#[test]
fn nothing_redraws_while_idle() {
    let mut harness = Harness::new(true);
    let output = harness.settle();
    let delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    assert_eq!(delay, std::time::Duration::MAX);
}

#[test]
fn enter_pastes_the_first_card_and_arrows_move() {
    let mut harness = Harness::new(true);
    assert!(harness.app.selected == Some(Selection::Pin(harness.pin())));
    harness.key(Key::ArrowDown);
    assert!(harness.app.selected == Some(Selection::History(harness.history()[0])));
    harness.key(Key::Enter);
    assert!(!harness.app.visible);
    assert_eq!(
        *harness.written.0.lock().unwrap(),
        [ClipboardContent::text(
            "https://example.org/articles/how-to-brew-green-tea"
        )]
    );
}

#[test]
fn shift_enter_pastes_plain_text() {
    let mut harness = Harness::new(true);
    harness.text("tea 70");
    harness.press(Key::Enter, Modifiers::SHIFT);
    assert!(matches!(
        harness.written.0.lock().unwrap()[0],
        ClipboardContent::Text(_)
    ));
}

#[test]
fn delete_removes_history_at_once_and_a_pin_after_asking() {
    let mut harness = Harness::new(true);
    harness.key(Key::Delete);
    assert_eq!(harness.app.stores.pins.pins().len(), 1, "it asks first");
    harness.key(Key::Escape);
    assert!(harness.app.visible && harness.app.confirm_delete.is_none());
    harness.key(Key::Delete);
    harness.key(Key::Delete);
    assert!(harness.app.stores.pins.pins().is_empty());
    let before = harness.history();
    harness.key(Key::Delete);
    assert_eq!(harness.history(), before[1..]);
    // With words in the search box, Delete belongs to the text.
    harness.text("tea");
    let before = harness.history();
    harness.key(Key::Delete);
    assert_eq!(harness.history(), before);
}

#[test]
fn tab_reaches_the_cards_where_digits_and_p_work() {
    let mut harness = Harness::new(true);
    // Typed in the search box, they are only text.
    harness.text("1");
    assert!(harness.app.visible && harness.written.0.lock().unwrap().is_empty());
    harness.key(Key::Backspace);
    // Past the settings button to the first card.
    harness.key(Key::Tab);
    harness.key(Key::Tab);
    assert!(harness.app.focused_card.is_some(), "a card has the focus");
    harness.key(Key::ArrowDown);
    let second = Selection::History(harness.history()[0]);
    assert!(harness.app.selected == Some(second));
    assert_eq!(harness.app.focused_card, Some(egui::Id::new(second)));
    harness.key(Key::P);
    assert!(harness.app.editing.is_some());
    harness.key(Key::Escape);
    assert!(harness.app.editing.is_none() && harness.app.visible);
    harness.key(Key::Tab);
    harness.key(Key::Tab);
    harness.app.focus_search = false;
    harness.context.memory_mut(|memory| {
        memory.request_focus(egui::Id::new(second));
    });
    harness.settle();
    harness.key(Key::Num1);
    assert_eq!(
        *harness.written.0.lock().unwrap(),
        [ClipboardContent::text("sam@example.org")]
    );
}

#[test]
fn escape_leaves_settings_before_it_hides() {
    let mut harness = Harness::new(true);
    harness.press(Key::Comma, Modifiers::COMMAND);
    assert!(harness.app.settings);
    harness.key(Key::Escape);
    assert!(!harness.app.settings && harness.app.visible);
    harness.key(Key::Escape);
    assert!(!harness.app.visible);
}

#[test]
fn the_cards_text_meets_contrast_on_every_fill() {
    for kind in ThemeKind::ALL {
        let mapping = ThemeMapping::embedded(kind).unwrap();
        let colors = view::Palette::new(&mapping);
        let ratio = |a: egui::Color32, b: egui::Color32| {
            let rgb = |c: egui::Color32| crate::theme::Rgb {
                r: c.r(),
                g: c.g(),
                b: c.b(),
            };
            rgb(a).contrast_ratio(rgb(b))
        };
        let minimum = if kind == ThemeKind::HighContrast {
            7.0
        } else {
            4.5
        };
        for fill in [colors.card, colors.hover, colors.selected] {
            assert!(ratio(colors.text, fill) >= minimum, "{kind:?}");
            assert!(ratio(colors.muted, fill) >= minimum, "{kind:?} muted");
            assert!(ratio(colors.ring, fill) >= 3.0, "{kind:?} ring");
        }
        assert!(
            ratio(colors.on_primary, colors.primary) >= minimum,
            "{kind:?}"
        );
    }
}

#[test]
fn a_new_copy_takes_the_highlight_unless_one_was_picked() {
    let mut harness = Harness::new(false);
    for (text, at) in [("one", 1), ("two", 2)] {
        let now = unix_time_ms() + at;
        harness
            .app
            .stores
            .history
            .capture(text.into(), None, now)
            .unwrap();
        harness.settle();
        assert!(harness.app.selected == Some(Selection::History(harness.history()[0])));
    }
    harness.key(Key::ArrowDown);
    let picked = harness.app.selected;
    let now = unix_time_ms() + 3;
    harness
        .app
        .stores
        .history
        .capture("three".into(), None, now)
        .unwrap();
    harness.settle();
    assert!(harness.app.selected == picked);
}
