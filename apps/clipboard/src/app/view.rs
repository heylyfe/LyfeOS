//! What the popup looks like: a search box, a list of cards, and the settings.

use std::sync::Arc;

use eframe::egui::{
    self, pos2, scroll_area::ScrollSource, vec2, Align, Align2, Button, Color32, ComboBox, Context,
    CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Id, Layout, Margin,
    Painter, Rect, Response, RichText, ScrollArea, Sense, Shape, Stroke, StrokeKind, TextEdit,
    TextureHandle, Ui, UiBuilder, WidgetInfo, WidgetType,
};

use super::{unix_time_ms, EditState, PopupApp, Selection, UiAction};
use crate::content::ClipboardContent;
use crate::theme::{PopupThemePreference, Rgb, ThemeKind, ThemeMapping};
use crate::transform::Change;

/// The family for headings and pin names.
const STRONG: &str = "strong";
const TITLE: f32 = 15.0;
const META: f32 = 13.0;
const FOOTER: f32 = 28.0;
const TILE: f32 = 36.0;
const THUMBNAIL: [u32; 2] = [280, 96];

/// Yu Gothic UI, which also draws Japanese text, mapped from Windows rather than
/// read in whole. egui's own fonts stay behind it for symbols and emoji.
pub(super) fn install_fonts(context: &Context) {
    let mut fonts = FontDefinitions::default();
    let windows = std::env::var_os("WINDIR").map(std::path::PathBuf::from);
    let load = |fonts: &mut FontDefinitions, name: &str, faces: &[(&str, u32)]| {
        let folder = windows.as_ref()?.join("Fonts");
        let (bytes, index) = faces.iter().find_map(|(file, index)| {
            Some((crate::platform::map_file(&folder.join(file))?, *index))
        })?;
        let mut data = FontData::from_static(bytes);
        data.index = index;
        fonts.font_data.insert(name.to_owned(), Arc::new(data));
        Some(name.to_owned())
    };
    let regular = load(&mut fonts, "ui", &[("YuGothM.ttc", 1), ("segoeui.ttf", 0)]);
    let strong = load(
        &mut fonts,
        "ui-strong",
        &[("YuGothB.ttc", 2), ("seguisb.ttf", 0)],
    );
    let proportional = fonts.families[&FontFamily::Proportional].clone();
    let mut with_first = |family: FontFamily, first: Option<String>| {
        let mut names = proportional.clone();
        if let Some(first) = first {
            names.insert(0, first);
        }
        fonts.families.insert(family, names);
    };
    with_first(FontFamily::Name(STRONG.into()), strong.or(regular.clone()));
    with_first(FontFamily::Proportional, regular);
    context.set_fonts(fonts);
}

fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(STRONG.into()))
}

fn plain(size: f32) -> FontId {
    FontId::proportional(size)
}

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub page: Color32,
    pub card: Color32,
    pub hover: Color32,
    pub selected: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub border: Color32,
    pub ring: Color32,
    pub ring_width: f32,
    pub primary: Color32,
    pub on_primary: Color32,
    high_contrast: bool,
}

impl Palette {
    pub fn new(mapping: &ThemeMapping) -> Self {
        let colors = &mapping.colors;
        let high_contrast = mapping.kind == ThemeKind::HighContrast;
        let tint = |amount: f32| {
            if high_contrast {
                return colors.surface.to_color32();
            }
            mix(colors.surface, colors.accent, amount)
        };
        let dark = mapping.kind == ThemeKind::Dark;
        Self {
            page: colors.background.to_color32(),
            card: colors.surface.to_color32(),
            hover: tint(if dark { 0.07 } else { 0.04 }),
            selected: tint(if dark { 0.13 } else { 0.09 }),
            text: colors.text.to_color32(),
            muted: colors.text_muted.to_color32(),
            border: colors.border.to_color32(),
            // White is already every border in high contrast.
            ring: if high_contrast {
                colors.accent.to_color32()
            } else {
                colors.focus_ring.to_color32()
            },
            ring_width: mapping.focus_width(),
            primary: colors.accent_strong.to_color32(),
            on_primary: colors.accent_text.to_color32(),
            high_contrast,
        }
    }
}

fn mix(base: Rgb, over: Rgb, amount: f32) -> Color32 {
    let channel = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * amount) as u8;
    Color32::from_rgb(
        channel(base.r, over.r),
        channel(base.g, over.g),
        channel(base.b, over.b),
    )
}

fn pastel(name: &str) -> Color32 {
    crate::theme::TokenSet::embedded()
        .color_at(&format!("palette.{name}"))
        .map(Rgb::to_color32)
        .expect("the palette has this colour")
}

/// One item, ready to draw.
struct Card {
    selection: Selection,
    kind: &'static str,
    /// A pin's own name.
    title: Option<String>,
    preview: String,
    preview_rows: usize,
    meta: String,
    age: String,
    number: Option<usize>,
}

/// The first few lines, with blank ones left out.
fn preview(content: &ClipboardContent, rows: usize) -> String {
    let text = match content {
        ClipboardContent::Text(text) => text.as_str(),
        ClipboardContent::RichText(rich) => rich.plain_text.as_str(),
        ClipboardContent::Image(_) => return String::new(),
        ClipboardContent::Files(files) => {
            let mut names: Vec<&str> = files
                .paths
                .iter()
                .take(rows)
                .map(|path| file_name(path))
                .collect();
            let more = files.paths.len() - names.len();
            let more = format!("and {more} more");
            if files.paths.len() > names.len() {
                names.push(&more);
            }
            return names.join("\n");
        }
    };
    text.lines()
        .map(str::trim_end)
        .filter(|line| !line.trim().is_empty())
        .take(rows)
        .map(|line| line.chars().take(200).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn file_name(path: &str) -> &str {
    path.trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(path)
}

fn describe(content: &ClipboardContent) -> String {
    match content {
        ClipboardContent::Text(_) => "Text".to_string(),
        ClipboardContent::RichText(_) => "Rich text".to_string(),
        ClipboardContent::Image(image) => format!("Image {}×{}", image.width, image.height),
        ClipboardContent::Files(files) if files.paths.len() == 1 => "1 file".to_string(),
        ClipboardContent::Files(files) => format!("{} files", files.paths.len()),
    }
}

fn age(then_ms: u64, now_ms: u64) -> String {
    let minutes = now_ms.saturating_sub(then_ms) / 60_000;
    match minutes {
        0 => "now".to_string(),
        1..=59 => format!("{minutes} min"),
        60..=1439 => format!("{} h", minutes / 60),
        _ => format!("{} d", minutes / 1440),
    }
}

impl PopupApp {
    fn cards(&self) -> Vec<Card> {
        let now = unix_time_ms();
        let pins = self.pin_results.iter().enumerate().filter_map(|(at, id)| {
            let pin = self.stores.pins.pin(*id)?;
            let category = self.stores.pins.category(pin.category_id)?;
            let summary = pin.content.summary(60);
            // An unchanged label only repeats the content below it.
            let title = (pin.label != summary).then(|| pin.label.clone());
            let preview_rows = if title.is_some() { 1 } else { 2 };
            Some(Card {
                selection: Selection::Pin(pin.id),
                kind: pin.content.kind(),
                title,
                preview: preview(&pin.content, preview_rows),
                preview_rows,
                meta: format!("{} · {}", category.name, describe(&pin.content)),
                age: age(pin.updated_at_unix_ms, now),
                number: (at < 9).then_some(at + 1),
            })
        });
        let history = self.history_results.iter().filter_map(|id| {
            let entry = self.stores.history.entry(*id)?;
            let mut meta = describe(&entry.content);
            if let Some(app) = entry.source_app.as_deref() {
                meta = format!("{meta} · {}", file_name(app));
            }
            Some(Card {
                selection: Selection::History(entry.id),
                kind: entry.content.kind(),
                title: None,
                preview: preview(&entry.content, 3),
                preview_rows: 3,
                meta,
                age: age(entry.captured_at_unix_ms, now),
                number: None,
            })
        });
        pins.chain(history).collect()
    }

    pub(super) fn draw(&mut self, context: &Context, actions: &mut Vec<UiAction>) {
        let colors = Palette::new(&self.mapping);
        self.refresh_results();
        self.naming = false;

        let panel = |margin: Margin| Frame::new().fill(colors.page).inner_margin(margin);
        egui::TopBottomPanel::top("header")
            .show_separator_line(false)
            .frame(panel(Margin {
                left: 12,
                right: 12,
                top: 12,
                bottom: 8,
            }))
            .show(context, |ui| {
                self.header(ui, colors);
                self.queue_banner(ui, colors, actions);
            });
        egui::TopBottomPanel::bottom("footer")
            .show_separator_line(true)
            .frame(panel(Margin::symmetric(12, 8)))
            .show(context, |ui| self.footer(ui, colors));
        egui::CentralPanel::default()
            .frame(panel(Margin {
                left: 12,
                right: 4,
                top: 0,
                bottom: 0,
            }))
            .show(context, |ui| {
                // A slim, quiet bar in place of the solid black one.
                ui.spacing_mut().scroll.bar_width = 6.0;
                ui.spacing_mut().scroll.foreground_color = false;
                // The bar borrows these fills; what is inside gets its own back.
                let visuals = ui.visuals().clone();
                ui.visuals_mut().extreme_bg_color = colors.page;
                let widgets = &mut ui.visuals_mut().widgets;
                widgets.inactive.bg_fill = colors.border;
                widgets.hovered.bg_fill = colors.muted;
                widgets.active.bg_fill = colors.muted;
                let scroll = ScrollArea::vertical()
                    .id_salt(self.settings)
                    .auto_shrink(false)
                    // Dragging would add an empty stop to the Tab order.
                    .scroll_source(ScrollSource::SCROLL_BAR | ScrollSource::MOUSE_WHEEL);
                scroll.show(ui, |ui| {
                    *ui.visuals_mut() = visuals;
                    // Room for the focus ring beside the scroll bar.
                    ui.set_max_width(ui.available_width() - 8.0);
                    if self.settings {
                        self.settings_page(ui, colors, actions);
                    } else {
                        self.list(ui, colors, actions);
                    }
                });
            });
        self.editor(context, colors, actions);
    }

    fn header(&mut self, ui: &mut Ui, colors: Palette) {
        ui.horizontal(|ui| {
            let height = 40.0;
            let width = ui.available_width() - height - ui.spacing().item_spacing.x;
            let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            let id = Id::new("search");
            self.search_id = Some(id);
            let focused = ui.memory(|memory| memory.has_focus(id));
            let stroke = if focused {
                Stroke::new(colors.ring_width, colors.ring)
            } else {
                Stroke::new(1.0_f32, colors.border)
            };
            ui.painter()
                .rect(rect, 10, colors.card, stroke, StrokeKind::Inside);
            magnifier(
                ui.painter(),
                pos2(rect.left() + 20.0, rect.center().y),
                colors.muted,
            );
            let field = Rect::from_min_max(
                pos2(rect.left() + 34.0, rect.top() + 6.0),
                pos2(rect.right() - 8.0, rect.bottom() - 6.0),
            );
            let search = ui.put(
                field,
                TextEdit::singleline(&mut self.query)
                    .id(id)
                    .frame(false)
                    .vertical_align(Align::Center)
                    .hint_text("Search pins and history")
                    .desired_width(field.width()),
            );
            if std::mem::take(&mut self.focus_search) {
                search.request_focus();
            }
            self.search_focused = search.has_focus();
            if search.changed() {
                self.settings = false;
                self.selected = None;
                self.reveal = true;
                self.refresh_results();
            }

            let (rect, button) = ui.allocate_exact_size(vec2(height, height), Sense::click());
            button.widget_info(|| {
                WidgetInfo::selected(WidgetType::Button, true, self.settings, "Settings")
            });
            let button = button.on_hover_text("Settings (Ctrl+,)");
            let fill = if self.settings {
                colors.selected
            } else if button.hovered() {
                colors.hover
            } else {
                colors.card
            };
            let stroke = if button.has_focus() {
                Stroke::new(colors.ring_width, colors.ring)
            } else {
                Stroke::new(1.0_f32, colors.border)
            };
            ui.painter()
                .rect(rect, 10, fill, stroke, StrokeKind::Inside);
            sliders(ui.painter(), rect.center(), colors.text, fill);
            if button.clicked() {
                self.settings = !self.settings;
                self.focus_search = !self.settings;
            }
        });
    }

    fn queue_banner(&mut self, ui: &mut Ui, colors: Palette, actions: &mut Vec<UiAction>) {
        if self.queue.is_empty() && !self.queue.collecting {
            return;
        }
        ui.add_space(8.0);
        boxed(ui, colors, colors.selected, |ui| {
            if let Some(next) = self.queue.next() {
                ui.label(format!(
                    "{} to paste in order. {} pastes the next: {}",
                    self.queue.len(),
                    self.next_words,
                    next.summary(40)
                ));
            } else {
                ui.label("Collecting what you copy, to paste in order.");
            }
            if ui.button("Stop").clicked() {
                actions.push(UiAction::StopQueue);
            }
        });
    }

    fn footer(&self, ui: &mut Ui, colors: Palette) {
        if let Some(status) = &self.status {
            ui.label(RichText::new(status).size(META).color(colors.text));
        }
        let mut hints =
            "Enter paste · Shift+Enter plain text · Ctrl+P pin · Del remove · Esc close"
                .to_string();
        if self.plain {
            hints = format!("Pasting as plain text · {hints}");
        }
        ui.label(RichText::new(hints).size(12.0).color(colors.muted));
    }

    fn list(&mut self, ui: &mut Ui, colors: Palette, actions: &mut Vec<UiAction>) {
        let cards = self.cards();
        let mut focused = None;
        if cards.is_empty() {
            self.empty(ui, colors);
        }
        ui.spacing_mut().item_spacing.y = 6.0;
        let mut section = None;
        for card in &cards {
            let pinned = matches!(card.selection, Selection::Pin(_));
            if section != Some(pinned) {
                section = Some(pinned);
                ui.add_space(2.0);
                let name = if pinned { "Pinned" } else { "History" };
                ui.label(RichText::new(name).font(strong(META)).color(colors.muted));
            }
            if self.card(ui, colors, card, actions) {
                focused = Some(Id::new(card.selection));
            }
        }
        ui.add_space(8.0);
        self.focused_card = focused;
        self.reveal = false;
        self.refocus = false;
    }

    fn empty(&self, ui: &mut Ui, colors: Palette) {
        let (title, hint) = if self.query.trim().is_empty() {
            (
                "Nothing copied yet",
                "Copy something while this window is open and it shows up here.",
            )
        } else {
            ("No matches", "Try fewer or different words.")
        };
        ui.add_space((ui.available_height() * 0.22).max(16.0));
        ui.vertical_centered(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(56.0, 64.0), Sense::hover());
            clipboard(ui.painter(), rect, colors);
            ui.add_space(12.0);
            ui.label(RichText::new(title).font(strong(18.0)).color(colors.text));
            ui.label(RichText::new(hint).size(14.0).color(colors.muted));
        });
    }

    /// Draws one card. `true` when the card itself holds the keyboard focus.
    fn card(
        &mut self,
        ui: &mut Ui,
        colors: Palette,
        card: &Card,
        actions: &mut Vec<UiAction>,
    ) -> bool {
        let selection = card.selection;
        let width = ui.available_width();
        let left = 12.0 + TILE + 12.0;
        let age = ui
            .painter()
            .layout_no_wrap(card.age.clone(), plain(12.0), colors.muted);
        let text_width = width - left - 12.0;
        // The first line shares its row with the age.
        let first_width = text_width - age.size().x - 8.0;
        let title = card.title.as_ref().map(|title| {
            elided(
                ui,
                title.clone(),
                strong(TITLE),
                colors.text,
                first_width,
                1,
            )
        });
        let body_color = if title.is_some() {
            colors.muted
        } else {
            colors.text
        };
        let body_width = if title.is_some() {
            text_width
        } else {
            first_width
        };
        let thumbnail = if card.kind == "image" {
            self.thumbnail(ui.ctx(), selection)
        } else {
            None
        };
        let body = (!card.preview.is_empty()).then(|| {
            elided(
                ui,
                card.preview.clone(),
                plain(TITLE),
                body_color,
                body_width,
                card.preview_rows,
            )
        });
        let title_height = title.as_ref().map_or(0.0, |galley| galley.size().y);
        let body_height = match &thumbnail {
            Some(texture) => texture.size_vec2().y,
            None => body.as_ref().map_or(20.0, |galley| galley.size().y),
        };
        let height = (10.0 + title_height + body_height + 4.0 + FOOTER + 8.0).max(TILE + 24.0);

        let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let id = Id::new(selection);
        let response = ui.interact(rect, id, Sense::click());
        let selected = self.selected == Some(selection);
        let label = format!(
            "{}{}, {}, {}",
            card.title
                .as_ref()
                .map(|title| format!("{title}: "))
                .unwrap_or_default(),
            if card.preview.is_empty() {
                card.meta.clone()
            } else {
                card.preview.clone()
            },
            card.kind,
            card.age,
        );
        response.widget_info(|| {
            WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, &label)
        });
        if selected && self.refocus {
            response.request_focus();
        }
        if selected && self.reveal {
            response.scroll_to_me(None);
        }
        if response.gained_focus() {
            self.selected = Some(selection);
            self.chosen = true;
            response.scroll_to_me(None);
        }
        let has_focus = response.has_focus();
        if has_focus {
            // Up and down move the selection, which takes the focus with it.
            ui.memory_mut(|memory| {
                memory.set_focus_lock_filter(
                    id,
                    egui::EventFilter {
                        vertical_arrows: true,
                        ..Default::default()
                    },
                )
            });
        }
        if response.clicked() {
            self.selected = Some(selection);
            self.chosen = true;
            response.request_focus();
        }
        if response.double_clicked() {
            actions.push(match selection {
                Selection::Pin(id) => UiAction::PastePin(id),
                Selection::History(id) => UiAction::PasteHistory(id),
            });
        }
        let selected = self.selected == Some(selection);
        let hovered = ui.rect_contains_pointer(rect);
        let fill = if selected {
            colors.selected
        } else if hovered {
            colors.hover
        } else {
            colors.card
        };
        let stroke = if selected {
            Stroke::new(colors.ring_width, colors.ring)
        } else {
            Stroke::new(1.0_f32, colors.border)
        };
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            painter.rect(rect, 10, fill, stroke, StrokeKind::Inside);
            let tile = Rect::from_min_size(rect.min + vec2(12.0, 12.0), vec2(TILE, TILE));
            kind_tile(painter, tile, card.kind, colors);
            if let Some(number) = card.number {
                painter.text(
                    pos2(tile.center().x, tile.bottom() + 12.0),
                    Align2::CENTER_CENTER,
                    number.to_string(),
                    plain(12.0),
                    colors.muted,
                );
            }
            painter.galley(
                pos2(rect.right() - 12.0 - age.size().x, rect.top() + 11.0),
                age,
                colors.muted,
            );
            let mut at = rect.min + vec2(left, 9.0);
            if let Some(title) = title {
                painter.galley(at, title, colors.text);
                at.y += title_height;
            }
            if let Some(texture) = &thumbnail {
                let shown = Rect::from_min_size(at + vec2(0.0, 2.0), texture.size_vec2());
                painter.image(
                    texture.id(),
                    shown,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
                painter.rect_stroke(
                    shown,
                    2,
                    Stroke::new(1.0_f32, colors.border),
                    StrokeKind::Outside,
                );
            } else if let Some(body) = body {
                painter.galley(at, body, body_color);
            } else {
                painter.text(at, Align2::LEFT_TOP, &card.meta, plain(TITLE), colors.text);
            }
        }

        let footer = Rect::from_min_max(
            pos2(rect.left() + left, rect.bottom() - 8.0 - FOOTER),
            pos2(rect.right() - 8.0, rect.bottom() - 8.0),
        );
        if selected || hovered {
            let mut row = ui.new_child(
                UiBuilder::new()
                    .id_salt(("actions", selection))
                    .max_rect(footer)
                    .layout(Layout::left_to_right(Align::Center)),
            );
            self.card_actions(&mut row, colors, selection, actions);
        } else if ui.is_rect_visible(rect) {
            let meta = elided(
                ui,
                card.meta.clone(),
                plain(META),
                colors.muted,
                text_width,
                1,
            );
            let at = pos2(footer.left(), footer.center().y - meta.size().y / 2.0);
            ui.painter().galley(at, meta, colors.muted);
        }
        has_focus
    }

    fn card_actions(
        &mut self,
        ui: &mut Ui,
        colors: Palette,
        selection: Selection,
        actions: &mut Vec<UiAction>,
    ) {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.spacing_mut().button_padding = vec2(8.0, 2.0);
        ui.spacing_mut().interact_size = vec2(28.0, FOOTER);
        ui.style_mut()
            .text_styles
            .insert(egui::TextStyle::Button, plain(META));
        if let Selection::Pin(id) = selection {
            if self.confirm_delete == Some(id) {
                ui.label(RichText::new("Delete this pin?").size(META));
                if ui.button("Delete for good").clicked() {
                    actions.push(UiAction::DeletePin(id));
                    self.confirm_delete = None;
                }
                if ui.button("Keep").clicked() {
                    self.confirm_delete = None;
                }
                return;
            }
        }
        let paste = Button::new(RichText::new("Paste").color(colors.on_primary))
            .fill(colors.primary)
            .stroke(Stroke::new(1.0_f32, colors.primary));
        if ui.add(paste).clicked() {
            actions.push(match selection {
                Selection::Pin(id) => UiAction::PastePin(id),
                Selection::History(id) => UiAction::PasteHistory(id),
            });
        }
        if ui
            .button("Queue")
            .on_hover_text("Paste it in order with other items")
            .clicked()
        {
            actions.push(UiAction::Queue(selection));
        }
        match selection {
            Selection::Pin(id) => {
                if ui.button("Edit").clicked() {
                    actions.push(UiAction::EditPin(id));
                }
                if arrow(ui, true, "Move up").clicked() {
                    actions.push(UiAction::MovePin(id, -1));
                }
                if arrow(ui, false, "Move down").clicked() {
                    actions.push(UiAction::MovePin(id, 1));
                }
            }
            Selection::History(id) => {
                if ui.button("Pin").clicked() {
                    actions.push(UiAction::NewPin(id));
                }
            }
        }
        let is_text = matches!(
            self.content(selection),
            Some(ClipboardContent::Text(_) | ClipboardContent::RichText(_))
        );
        if is_text {
            let menu = ui.menu_button("Change", |ui| {
                if ui.button("Paste as plain text").clicked() {
                    actions.push(UiAction::PastePlain(selection));
                    ui.close();
                }
                ui.separator();
                for change in Change::ALL {
                    if ui.button(change.label()).clicked() {
                        self.selected = Some(selection);
                        self.chosen = true;
                        actions.push(UiAction::Change(change));
                        ui.close();
                    }
                }
            });
            menu.response
                .on_hover_text("Copies a changed version of this text");
        }
        match selection {
            Selection::Pin(id) => {
                if ui.button("Delete").clicked() {
                    self.confirm_delete = Some(id);
                }
            }
            Selection::History(id) => {
                if ui.button("Delete").clicked() {
                    actions.push(UiAction::DeleteHistory(id));
                }
            }
        }
    }

    /// A small copy of a copied picture, made when its card is first drawn and
    /// dropped when the popup hides.
    fn thumbnail(&mut self, context: &Context, selection: Selection) -> Option<TextureHandle> {
        if let Some(made) = self.thumbnails.get(&selection) {
            return made.clone();
        }
        let made = self.content(selection).and_then(|content| {
            let ClipboardContent::Image(picture) = &content else {
                return None;
            };
            let rgba = picture.decoded_rgba().ok()?;
            let full = image::RgbaImage::from_raw(picture.width, picture.height, rgba)?;
            let scale = (THUMBNAIL[0] as f32 / picture.width as f32)
                .min(THUMBNAIL[1] as f32 / picture.height as f32)
                .min(1.0);
            let size = |side: u32| ((side as f32 * scale).round() as u32).max(1);
            let small =
                image::imageops::thumbnail(&full, size(picture.width), size(picture.height));
            let shown = egui::ColorImage::from_rgba_unmultiplied(
                [small.width() as usize, small.height() as usize],
                small.as_raw(),
            );
            Some(context.load_texture("thumbnail", shown, egui::TextureOptions::LINEAR))
        });
        self.thumbnails.insert(selection, made.clone());
        made
    }

    fn settings_page(&mut self, ui: &mut Ui, colors: Palette, actions: &mut Vec<UiAction>) {
        // The faint edge alone makes an empty box look like nothing at all.
        let visuals = &mut ui.visuals_mut().widgets;
        visuals.inactive.bg_stroke = Stroke::new(1.0_f32, colors.muted);
        // Round corners make a checkbox look like a radio button.
        for state in [
            &mut visuals.inactive,
            &mut visuals.hovered,
            &mut visuals.active,
        ] {
            state.corner_radius = CornerRadius::same(4);
        }
        ui.spacing_mut().item_spacing.y = 8.0;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Settings")
                    .font(strong(20.0))
                    .color(colors.text),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Done").clicked() {
                    self.settings = false;
                    self.focus_search = true;
                }
            });
        });

        group(ui, colors, "Theme", |ui| {
            ui.horizontal_wrapped(|ui| {
                for preference in [
                    PopupThemePreference::System,
                    PopupThemePreference::Light,
                    PopupThemePreference::Dark,
                    PopupThemePreference::HighContrast,
                ] {
                    ui.selectable_value(&mut self.theme_preference, preference, preference.label());
                }
            });
            if self
                .applied_theme
                .is_some_and(|(_, reduced_motion)| reduced_motion)
            {
                ui.label("Reduced motion enabled");
            }
        });

        group(ui, colors, "Copy and paste", |ui| {
            ui.checkbox(&mut self.queue.collecting, "Collect what I copy");
            hint(
                ui,
                colors,
                "Keep this window open and copy several things. Then paste them in order.",
            );
            ui.checkbox(&mut self.plain, "Paste as plain text");
            ui.horizontal_wrapped(|ui| {
                ui.menu_button("Change text", |ui| {
                    for change in Change::ALL {
                        if ui.button(change.label()).clicked() {
                            actions.push(UiAction::Change(change));
                            ui.close();
                        }
                    }
                });
                if ui.button("Pin what is on the clipboard").clicked() {
                    actions.push(UiAction::PinCurrent);
                }
            });
            hint(
                ui,
                colors,
                "Change text copies a changed version of the chosen item, or of what you copied last.",
            );
        });

        group(ui, colors, "Categories", |ui| self.categories(ui, actions));

        group(ui, colors, "History", |ui| {
            hint(
                ui,
                colors,
                "Local only. Copies are kept while this window is open.",
            );
            if self.confirm_clear {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Clear all history? Pins stay.");
                    if ui.button("Clear for good").clicked() {
                        actions.push(UiAction::ClearHistory);
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm_clear = false;
                    }
                });
            } else if ui.button("Clear history").clicked() {
                self.confirm_clear = true;
            }
        });

        group(ui, colors, "Keys", |ui| {
            hint(
                ui,
                colors,
                "Up and Down choose a card. Enter pastes it, Shift+Enter as plain text.\n\
                 Ctrl+P pins or edits it. Del removes it (a pin asks first).\n\
                 Tab to the cards, then 1–9 pastes a pin and P pins.\n\
                 Ctrl+, opens these settings. Esc goes back, then closes.",
            );
        });

        ui.horizontal(|ui| {
            if ui.button("Hide window").clicked() {
                actions.push(UiAction::Hide);
            }
            if ui.button("Exit Clipboard").clicked() {
                actions.push(UiAction::Exit);
            }
        });
        ui.add_space(8.0);
    }

    fn categories(&mut self, ui: &mut Ui, actions: &mut Vec<UiAction>) {
        let categories = self.stores.pins.categories().to_vec();
        ui.horizontal(|ui| {
            let label = ui.label("New");
            let name = ui
                .add(TextEdit::singleline(&mut self.new_category).desired_width(180.0))
                .labelled_by(label.id);
            self.naming |= name.has_focus();
            if ui.button("Add").clicked() {
                actions.push(UiAction::AddCategory(self.new_category.clone()));
            }
        });
        ui.horizontal_wrapped(|ui| {
            let selected = categories
                .iter()
                .find(|category| category.id == self.managed_category)
                .or_else(|| categories.first());
            ComboBox::from_id_salt("category")
                .selected_text(
                    selected
                        .map(|category| category.name.as_str())
                        .unwrap_or(""),
                )
                .show_ui(ui, |ui| {
                    for category in &categories {
                        if ui
                            .selectable_value(
                                &mut self.managed_category,
                                category.id,
                                &category.name,
                            )
                            .changed()
                        {
                            self.category_name_edit = category.name.clone();
                        }
                    }
                })
                .response
                .on_hover_text("Category to manage");
            let name =
                ui.add(TextEdit::singleline(&mut self.category_name_edit).desired_width(140.0));
            self.naming |= name.has_focus();
            if ui.button("Rename").clicked() {
                actions.push(UiAction::RenameCategory(
                    self.managed_category,
                    self.category_name_edit.clone(),
                ));
            }
            if arrow(ui, true, "Move category up").clicked() {
                actions.push(UiAction::MoveCategory(self.managed_category, -1));
            }
            if arrow(ui, false, "Move category down").clicked() {
                actions.push(UiAction::MoveCategory(self.managed_category, 1));
            }
            if ui.button("Delete").clicked() {
                actions.push(UiAction::DeleteCategory(self.managed_category));
            }
        });
    }

    fn editor(&mut self, context: &Context, colors: Palette, actions: &mut Vec<UiAction>) {
        let Some(mut state) = self.editing.clone() else {
            return;
        };
        let modal = egui::Modal::new(Id::new("pin editor"))
            .frame(
                Frame::new()
                    .fill(colors.card)
                    .stroke(Stroke::new(1.0_f32, colors.border))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::same(16)),
            )
            .show(context, |ui| {
                ui.set_width((context.screen_rect().width() - 80.0).min(380.0));
                edit_fields(ui, colors, &mut state, actions)
            });
        self.editing = if modal.should_close() || modal.inner {
            self.focus_search = true;
            None
        } else {
            Some(state)
        };
    }
}

/// The pin editor. `true` when it was cancelled.
fn edit_fields(
    ui: &mut Ui,
    colors: Palette,
    state: &mut EditState,
    actions: &mut Vec<UiAction>,
) -> bool {
    let title = if state.pin_id.is_some() {
        "Edit pin"
    } else {
        "New pin"
    };
    ui.label(RichText::new(title).font(strong(20.0)));
    let width = ui.available_width() - 8.0;
    let label = ui.label("Label");
    let name = ui
        .add(TextEdit::singleline(&mut state.label).desired_width(width))
        .labelled_by(label.id);
    // Start in the first field, once.
    let opened = ui.id().with("opened");
    let pass = ui.ctx().cumulative_pass_nr();
    let last = ui.data_mut(|data| data.get_temp::<u64>(opened));
    if last.is_none_or(|last| last + 2 < pass) {
        name.request_focus();
    }
    ui.data_mut(|data| data.insert_temp(opened, pass));
    let label = ui.label("Category");
    ui.add(TextEdit::singleline(&mut state.category).desired_width(width))
        .labelled_by(label.id);
    let label = ui.label("Text content");
    ui.add_enabled(
        state.content_editable,
        TextEdit::multiline(&mut state.text)
            .desired_rows(5)
            .desired_width(width),
    )
    .labelled_by(label.id);
    if state.content_editable {
        hint(
            ui,
            colors,
            "Editing rich text replaces it with plain text when saved.",
        );
    }
    if state.image_warning {
        ui.label("Warning: visible text in images is not scanned for secrets.");
    }
    let mut cancelled = false;
    let mut save = false;
    if let Some(warning) = &state.warning {
        ui.label(warning);
    }
    ui.horizontal(|ui| {
        let words = if state.warning.is_some() {
            "I understand; pin anyway"
        } else {
            "Save pin"
        };
        let button =
            Button::new(RichText::new(words).color(colors.on_primary)).fill(colors.primary);
        save = ui.add(button).clicked();
        cancelled = ui.button("Cancel").clicked();
    });
    if save {
        state.allow_sensitive |= state.warning.is_some();
        actions.push(UiAction::SaveEdit(state.clone()));
    }
    cancelled
}

fn group(ui: &mut Ui, colors: Palette, title: &str, add: impl FnOnce(&mut Ui)) {
    ui.label(RichText::new(title).font(strong(META)).color(colors.muted));
    Frame::new()
        .fill(colors.card)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

fn boxed(ui: &mut Ui, colors: Palette, fill: Color32, add: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, colors.ring))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(add);
        });
}

fn hint(ui: &mut Ui, colors: Palette, words: &str) {
    ui.label(RichText::new(words).size(META).color(colors.muted));
}

fn elided(
    ui: &Ui,
    text: String,
    font: FontId,
    color: Color32,
    width: f32,
    rows: usize,
) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(text, font, color, width);
    job.wrap.max_rows = rows;
    ui.fonts(|fonts| fonts.layout_job(job))
}

/// A small up or down button, drawn so no font has to have the arrow.
fn arrow(ui: &mut Ui, up: bool, name: &str) -> Response {
    let response = ui.add(Button::new("").min_size(vec2(28.0, FOOTER)));
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), name));
    let center = response.rect.center();
    let tip = if up { -3.0 } else { 3.0 };
    ui.painter().add(Shape::line(
        vec![
            center + vec2(-5.0, -tip),
            center + vec2(0.0, tip),
            center + vec2(5.0, -tip),
        ],
        Stroke::new(1.6_f32, ui.visuals().text_color()),
    ));
    response.on_hover_text(name)
}

fn magnifier(painter: &Painter, at: egui::Pos2, color: Color32) {
    let stroke = Stroke::new(1.8_f32, color);
    painter.circle_stroke(at + vec2(-1.5, -1.5), 5.5, stroke);
    painter.line_segment([at + vec2(2.5, 2.5), at + vec2(7.0, 7.0)], stroke);
}

fn sliders(painter: &Painter, at: egui::Pos2, color: Color32, fill: Color32) {
    let stroke = Stroke::new(1.6_f32, color);
    for (row, knob) in [(-6.0, 4.0), (0.0, -4.0), (6.0, 1.0)] {
        painter.line_segment([at + vec2(-9.0, row), at + vec2(9.0, row)], stroke);
        painter.circle(at + vec2(knob, row), 2.6, fill, stroke);
    }
}

/// The square that says what kind of thing a card holds.
fn kind_tile(painter: &Painter, rect: Rect, kind: &str, colors: Palette) {
    let fill = match kind {
        "text" => "sky",
        "rich text" => "lilac",
        "image" => "mint",
        _ => "peach",
    };
    let (fill, ink, edge) = if colors.high_contrast {
        (colors.card, colors.text, colors.border)
    } else {
        let fill = pastel(fill);
        (fill, pastel("ink"), fill)
    };
    painter.rect(
        rect,
        9,
        fill,
        Stroke::new(1.0_f32, edge),
        StrokeKind::Inside,
    );
    let stroke = Stroke::new(1.6_f32, ink);
    let at = rect.center();
    let line = |a: (f32, f32), b: (f32, f32)| {
        painter.line_segment([at + vec2(a.0, a.1), at + vec2(b.0, b.1)], stroke);
    };
    match kind {
        "text" => {
            line((-8.0, -6.0), (8.0, -6.0));
            line((-8.0, 0.0), (8.0, 0.0));
            line((-8.0, 6.0), (3.0, 6.0));
        }
        "rich text" => {
            painter.text(at, Align2::CENTER_CENTER, "Aa", strong(16.0), ink);
        }
        "image" => {
            let frame = Rect::from_center_size(at, vec2(19.0, 16.0));
            painter.rect_stroke(frame, 3, stroke, StrokeKind::Middle);
            painter.circle_filled(at + vec2(4.0, -3.0), 2.0, ink);
            line((-8.0, 5.0), (-3.0, 0.0));
            line((-3.0, 0.0), (3.0, 7.0));
        }
        _ => {
            let outline = [
                (-7.0, -9.0),
                (2.0, -9.0),
                (7.0, -4.0),
                (7.0, 9.0),
                (-7.0, 9.0),
            ];
            painter.add(Shape::closed_line(
                outline.iter().map(|p| at + vec2(p.0, p.1)).collect(),
                stroke,
            ));
            line((2.0, -9.0), (2.0, -4.0));
            line((2.0, -4.0), (7.0, -4.0));
        }
    }
}

/// The empty state: a blank clipboard.
fn clipboard(painter: &Painter, rect: Rect, colors: Palette) {
    let stroke = Stroke::new(2.0_f32, colors.muted);
    let board = Rect::from_min_max(rect.min + vec2(4.0, 8.0), rect.max - vec2(4.0, 0.0));
    painter.rect(board, 8, colors.card, stroke, StrokeKind::Inside);
    let clip = Rect::from_center_size(pos2(rect.center().x, rect.top() + 9.0), vec2(24.0, 12.0));
    painter.rect(clip, 4, pastel("sky"), stroke, StrokeKind::Inside);
    for (row, end) in [(28.0, 14.0), (38.0, 14.0), (48.0, 2.0)] {
        let y = rect.top() + row;
        painter.line_segment(
            [
                pos2(rect.center().x - 14.0, y),
                pos2(rect.center().x + end, y),
            ],
            stroke,
        );
    }
}
