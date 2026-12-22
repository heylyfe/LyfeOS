//! The small drawn parts of the window: type, icons, buttons and sheets.

use eframe::egui::{
    self, epaint::PathStroke, vec2, Align, Color32, CornerRadius, FontData, FontDefinitions,
    FontFamily, FontId, Layout, Pos2, Rect, RichText, Sense, Stroke, Ui, UiBuilder, Vec2,
    WidgetInfo, WidgetType,
};

use super::tokens::ThemeColors;

pub const CONTROL_RADIUS: u8 = 12;
pub const CARD_RADIUS: u8 = 20;
const STRONG: &str = "strong";

/// Windows' own typeface, as in the other apps. Without it egui's font stays.
pub fn load_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let folder = std::env::var_os("WINDIR").map(|root| std::path::Path::new(&root).join("Fonts"));
    let mut family = fonts.families[&FontFamily::Proportional].clone();
    for (name, file) in [("body", "segoeui.ttf"), (STRONG, "seguisb.ttf")] {
        let bytes = folder
            .as_ref()
            .and_then(|it| std::fs::read(it.join(file)).ok());
        if let Some(bytes) = bytes {
            fonts
                .font_data
                .insert(name.to_string(), FontData::from_owned(bytes).into());
            family.insert(0, name.to_string());
        }
        let kind = match name {
            STRONG => FontFamily::Name(STRONG.into()),
            _ => FontFamily::Proportional,
        };
        fonts.families.insert(kind, family.clone());
    }
    ctx.set_fonts(fonts);
}

/// The semibold font. The very first frame does not have it yet.
pub fn strong(ui: &Ui, size: f32) -> FontId {
    let family = FontFamily::Name(STRONG.into());
    let known = ui.fonts(|fonts| fonts.definitions().families.contains_key(&family));
    FontId::new(
        size,
        if known {
            family
        } else {
            FontFamily::Proportional
        },
    )
}

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Back,
    Forward,
    Up,
    Down,
    Find,
    More,
    Minus,
    Plus,
    Close,
    Folder,
}

impl Icon {
    pub fn paint(self, painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
        let at = |x: f32, y: f32| center + vec2(x, y) * size;
        let stroke = Stroke::new(1.6, color);
        let line = |points: Vec<Pos2>| {
            painter.add(egui::Shape::line(points, PathStroke::from(stroke)));
        };
        match self {
            Self::Back => line(vec![at(0.17, -0.33), at(-0.17, 0.0), at(0.17, 0.33)]),
            Self::Forward => line(vec![at(-0.17, -0.33), at(0.17, 0.0), at(-0.17, 0.33)]),
            Self::Up => line(vec![at(-0.33, 0.17), at(0.0, -0.17), at(0.33, 0.17)]),
            Self::Down => line(vec![at(-0.33, -0.17), at(0.0, 0.17), at(0.33, -0.17)]),
            Self::Find => {
                painter.circle_stroke(at(-0.08, -0.08), size * 0.29, stroke);
                line(vec![at(0.13, 0.13), at(0.4, 0.4)]);
            }
            Self::More => {
                for x in [-0.33, 0.0, 0.33] {
                    painter.circle_filled(at(x, 0.0), 1.8, color);
                }
            }
            Self::Minus => line(vec![at(-0.33, 0.0), at(0.33, 0.0)]),
            Self::Plus => {
                line(vec![at(-0.33, 0.0), at(0.33, 0.0)]);
                line(vec![at(0.0, -0.33), at(0.0, 0.33)]);
            }
            Self::Close => {
                line(vec![at(-0.28, -0.28), at(0.28, 0.28)]);
                line(vec![at(0.28, -0.28), at(-0.28, 0.28)]);
            }
            Self::Folder => {
                let points = vec![
                    at(-0.42, 0.32),
                    at(-0.42, -0.32),
                    at(-0.1, -0.32),
                    at(0.02, -0.18),
                    at(0.42, -0.18),
                    at(0.42, 0.32),
                ];
                painter.add(egui::Shape::closed_line(points, PathStroke::from(stroke)));
            }
        }
    }
}

/// A button without a frame until the pointer or the keyboard is on it.
pub fn icon_button(ui: &mut Ui, icon: Icon, label: &str, enabled: bool) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(36.0), sense);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, label));
    let visuals = *ui.style().interact(&response);
    if enabled && (response.hovered() || response.has_focus()) {
        ui.painter().rect(
            rect,
            visuals.corner_radius,
            visuals.weak_bg_fill,
            visuals.bg_stroke,
            egui::StrokeKind::Inside,
        );
    }
    let mut color = visuals.fg_stroke.color;
    if !enabled {
        color = ui.visuals().widgets.noninteractive.bg_stroke.color;
    }
    icon.paint(ui.painter(), rect.center(), 18.0, color);
    response.on_hover_text(label)
}

/// Lays `add` out in a centred column of at most `width`.
pub fn column<R>(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let free = ui.available_rect_before_wrap();
    let width = width.min(free.width() - 48.0).max(100.0);
    let left = free.left() + ((free.width() - width) / 2.0).max(0.0);
    let rect = Rect::from_min_size(egui::pos2(left, free.top()), vec2(width, free.height()));
    let builder = UiBuilder::new().max_rect(rect);
    ui.scope_builder(builder, |ui| {
        ui.set_width(width);
        add(ui)
    })
    .inner
}

pub fn card(colors: ThemeColors, radius: u8) -> egui::Frame {
    egui::Frame::new()
        .fill(colors.surface)
        .stroke(Stroke::new(1.0, colors.border))
        .corner_radius(CornerRadius::same(radius))
}

/// A page of a document, like a sheet of paper on a desk.
pub fn sheet(ui: &mut Ui, colors: ThemeColors, add: impl FnOnce(&mut Ui)) {
    column(ui, 760.0, |ui| {
        let side = if ui.available_width() > 560.0 { 48 } else { 24 };
        card(colors, CARD_RADIUS)
            .inner_margin(egui::Margin::symmetric(side, 40))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                add(ui);
            });
    });
}

pub fn note(ui: &mut Ui, text: &str, colors: ThemeColors) {
    let text = RichText::new(text).size(14.0).color(colors.text_muted);
    ui.add(egui::Label::new(text).selectable(true).wrap());
}

/// A small pastel square that says what kind of file it is.
pub fn file_tile(ui: &Ui, rect: Rect, name: &str, folder: bool, high_contrast: bool) {
    let extension = std::path::Path::new(name)
        .extension()
        .and_then(|it| it.to_str())
        .filter(|it| it.len() <= 4)
        .unwrap_or("")
        .to_lowercase();
    let fill = if folder {
        0xF2E8B8
    } else {
        match extension.as_str() {
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" => 0xF2C4D8,
            "pdf" | "docx" | "doc" | "pptx" => 0xA6C9F5,
            "xlsx" | "csv" => 0xC4E8D2,
            "zip" | "7z" | "tar" | "gz" => 0xF6D8C0,
            _ => 0xDCD0F2,
        }
    };
    let ink = if high_contrast {
        ui.visuals().text_color()
    } else {
        Color32::from_rgb(0x17, 0x17, 0x1B)
    };
    let radius = CornerRadius::same((rect.width() * 0.28) as u8);
    if high_contrast {
        let stroke = Stroke::new(1.0, ink);
        ui.painter()
            .rect_stroke(rect, radius, stroke, egui::StrokeKind::Inside);
    } else {
        let fill = Color32::from_rgb((fill >> 16) as u8, (fill >> 8) as u8, fill as u8);
        ui.painter().rect_filled(rect, radius, fill);
    }
    if folder {
        Icon::Folder.paint(ui.painter(), rect.center(), rect.width() * 0.5, ink);
        return;
    }
    let text = if extension.is_empty() {
        "file".to_string()
    } else {
        extension
    };
    let font = strong(ui, rect.width() * 0.3);
    ui.painter()
        .text(rect.center(), egui::Align2::CENTER_CENTER, text, font, ink);
}

/// One line that ends in "…" when it does not fit.
pub fn one_line(ui: &mut Ui, text: &str, font: FontId, color: Color32) -> egui::Response {
    let text = RichText::new(text).font(font).color(color);
    ui.add(egui::Label::new(text).truncate())
}

pub fn left_to_right(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui)) {
    let layout = Layout::left_to_right(Align::Center);
    ui.scope_builder(UiBuilder::new().max_rect(rect).layout(layout), add);
}

pub fn file_size(bytes: u64) -> String {
    let mut value = bytes as f64;
    if bytes == 1 {
        return "1 byte".to_string();
    }
    if bytes < 1024 {
        return format!("{bytes} bytes");
    }
    let mut unit = "";
    for next in ["KB", "MB", "GB", "TB"] {
        if value < 1024.0 {
            break;
        }
        value /= 1024.0;
        unit = next;
    }
    if value < 10.0 {
        format!("{value:.1} {unit}")
    } else {
        format!("{value:.0} {unit}")
    }
}

#[cfg(test)]
mod tests {
    use super::file_size;

    #[test]
    fn sizes_are_short() {
        assert_eq!(file_size(0), "0 bytes");
        assert_eq!(file_size(1024), "1.0 KB");
        assert_eq!(file_size(128_545), "126 KB");
        assert_eq!(file_size(5 << 20), "5.0 MB");
        assert_eq!(file_size(3 << 40), "3.0 TB");
    }
}
