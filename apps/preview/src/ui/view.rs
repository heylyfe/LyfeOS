use crate::{
    ArchiveEntry, ArchiveEntryKind, ArchiveFormat, ArchivePreview, DocumentBlock, DocumentFormat,
    DocumentPreview, HighlightedTextPreview, ImagePreview, PdfPreview, Preview, TextPreview,
    Thumbnail,
};
use eframe::egui::{self, vec2, ColorImage, Rect, Stroke, TextureHandle, TextureOptions};
use syntax_highlight::{Scope, Span};

use super::find::Find;
use super::parts::{
    card, column, file_size, file_tile, icon_button, left_to_right, note, one_line, sheet, strong,
    Icon, CARD_RADIUS, CONTROL_RADIUS,
};
use super::table::Table;
use super::tokens::ThemeColors;

/// Room under the content for the floating bar.
const BAR_SPACE: f32 = 84.0;

pub enum ViewAction {
    /// A sheet of a workbook.
    Page(usize),
    PagePrevious,
    PageNext,
    ZoomIn,
    ZoomOut,
    ZoomReset,
}

pub enum UiPreview {
    Text(TextView),
    Image(ImageView),
    Pdf(PdfView),
    Document(DocumentView),
    Archive(ArchivePreview),
    Unsupported(String),
}

pub struct TextView {
    pub text: String,
    pub truncated: bool,
    pub monospace: bool,
    pub label: String,
    pub spans: Vec<Span>,
    /// The rows of a CSV file.
    pub table: Option<Table>,
}

pub struct ImageView {
    pub preview: ImagePreview,
    pub texture: TextureHandle,
    pub zoom: f32,
    /// How large the picture was drawn, next to its own size.
    pub scale: f32,
}

pub struct PdfView {
    pub preview: PdfPreview,
    pub texture: TextureHandle,
    pub zoom: f32,
}

pub struct DocumentView {
    pub preview: DocumentPreview,
    pub pages: Vec<DocumentPageView>,
}

pub struct DocumentPageView {
    pub label: String,
    pub blocks: Vec<DocumentBlockView>,
    /// The cells of each block, in a workbook.
    pub tables: Vec<Option<Table>>,
}

pub enum DocumentBlockView {
    Text(String),
    Image(ImageView),
}

impl UiPreview {
    pub fn new(ctx: &egui::Context, generation: u64, preview: Preview) -> Result<Self, String> {
        Ok(match preview {
            Preview::Text(preview) => Self::Text(TextView::new("Text", preview, false)),
            Preview::Code(preview) => Self::Text(TextView::highlighted("Code", preview, true)?),
            Preview::Markdown(preview) => {
                Self::Text(TextView::highlighted("Markdown", preview, true)?)
            }
            Preview::Json(preview) => Self::Text(TextView {
                text: preview.text,
                truncated: preview.truncated,
                monospace: true,
                label: "JSON".to_string(),
                spans: Vec::new(),
                table: None,
            }),
            Preview::Csv(preview) => {
                let table = Table::new(&preview.text, b',', true);
                let mut view = TextView::new("CSV", preview, true);
                view.table = Some(table);
                Self::Text(view)
            }
            Preview::Image(preview) => Self::Image(ImageView::new(
                ctx,
                format!("preview-{generation}-image"),
                preview,
            )?),
            Preview::Pdf(preview) => {
                if preview.text.len() != preview.total_pages as usize {
                    return Err("worker returned invalid PDF text pages".to_string());
                }
                let page = preview.page;
                Self::Pdf(PdfView {
                    texture: load_thumbnail(
                        ctx,
                        &format!("preview-{generation}-pdf-{page}"),
                        &preview.thumbnail,
                    )?,
                    preview,
                    zoom: 1.0,
                })
            }
            Preview::Document(preview) => {
                Self::Document(DocumentView::new(ctx, generation, preview)?)
            }
            Preview::Archive(preview) => Self::Archive(preview),
            Preview::Unsupported(preview) => Self::Unsupported(preview.reason),
        })
    }

    pub fn format_label(&self) -> String {
        match self {
            Self::Text(view) => view.label.clone(),
            Self::Image(view) => {
                format!("{:?} image", view.preview.format).replacen("Png", "PNG", 1)
            }
            Self::Pdf(_) => "PDF".to_string(),
            Self::Document(view) => match view.preview.format {
                DocumentFormat::Docx => "Word document",
                DocumentFormat::Pptx => "Slides",
                DocumentFormat::Xlsx => "Spreadsheet",
            }
            .to_string(),
            Self::Archive(view) => match view.format {
                ArchiveFormat::Zip => "ZIP archive",
                ArchiveFormat::Tar => "TAR archive",
                ArchiveFormat::TarGz => "TAR.GZ archive",
                ArchiveFormat::SevenZip => "7z archive",
            }
            .to_string(),
            Self::Unsupported(_) => "Unsupported".to_string(),
        }
    }

    /// What kind of file it is, and how much is in it.
    pub fn details(&self) -> String {
        let label = self.format_label();
        let count = |count: usize, one: &str| match count {
            1 => format!("{label}, 1 {one}"),
            _ => format!("{label}, {count} {one}s"),
        };
        match self {
            Self::Image(view) => {
                let (width, height) = (view.preview.width, view.preview.height);
                format!("{label}, {width} × {height}")
            }
            Self::Pdf(_) => count(self.page_count(), "page"),
            Self::Document(view) => match view.preview.format {
                DocumentFormat::Docx => label,
                DocumentFormat::Pptx => count(view.pages.len(), "slide"),
                DocumentFormat::Xlsx => count(view.pages.len(), "sheet"),
            },
            Self::Text(TextView {
                table: Some(table), ..
            }) => count(table.len(), "row"),
            Self::Archive(view) => {
                let total = view.total_entries.map(|total| total as usize);
                count(total.unwrap_or(view.entries.len()), "item")
            }
            _ => label,
        }
    }

    pub fn page_count(&self) -> usize {
        match self {
            Self::Pdf(view) => view.preview.total_pages as usize,
            Self::Document(view) => view.pages.len(),
            _ => 1,
        }
    }

    pub fn adjust_zoom(&mut self, amount: f32) {
        let zoom = match self {
            Self::Image(view) => &mut view.zoom,
            Self::Pdf(view) => &mut view.zoom,
            _ => return,
        };
        *zoom = (*zoom + amount).clamp(0.25, 4.0);
    }

    pub fn reset_zoom(&mut self) {
        match self {
            Self::Image(view) => view.zoom = 1.0,
            Self::Pdf(view) => view.zoom = 1.0,
            _ => {}
        }
    }

    /// Text that can be searched and copied: page, block on it, and the text.
    /// Images have none.
    pub fn texts(&self) -> Vec<(usize, usize, &str)> {
        match self {
            Self::Text(view) => vec![(0, 0, &view.text)],
            Self::Pdf(view) => view
                .preview
                .text
                .iter()
                .enumerate()
                .filter(|(_, text)| !text.trim().is_empty())
                .map(|(page, text)| (page, 0, text.as_str()))
                .collect(),
            Self::Document(view) => {
                let pages = view.pages.iter().enumerate();
                pages
                    .flat_map(|(page, view)| {
                        let blocks = view.blocks.iter().enumerate();
                        blocks.filter_map(move |(block, view)| match view {
                            DocumentBlockView::Text(text) => Some((page, block, text.as_str())),
                            DocumentBlockView::Image(_) => None,
                        })
                    })
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// Zoom, and pages that are not sheets, have buttons over the content.
    pub fn draw_bar(&self, ui: &mut egui::Ui, page: usize) -> Vec<ViewAction> {
        let mut actions = Vec::new();
        let mut button = |ui: &mut egui::Ui, icon, label, enabled, action| {
            if icon_button(ui, icon, label, enabled).clicked() {
                actions.push(action);
            }
        };
        let total = self.page_count();
        let pages = total > 1 && !self.is_workbook();
        if pages {
            let back = page > 0;
            button(
                ui,
                Icon::Back,
                "Previous page",
                back,
                ViewAction::PagePrevious,
            );
            ui.label(format!("{} of {total}", page + 1));
            let next = page + 1 < total;
            button(ui, Icon::Forward, "Next page", next, ViewAction::PageNext);
        }
        let scale = match self {
            Self::Image(view) => view.scale,
            Self::Pdf(view) => view.zoom,
            _ => return actions,
        };
        if pages {
            ui.add(egui::Separator::default().vertical().spacing(12.0));
        }
        button(ui, Icon::Minus, "Zoom out", true, ViewAction::ZoomOut);
        let label = format!("{:.0}%", scale * 100.0);
        let label = egui::Button::new(label)
            .frame_when_inactive(false)
            .min_size(vec2(56.0, 36.0));
        let fit = ui.add(label).on_hover_text("Fit to the window");
        button(ui, Icon::Plus, "Zoom in", true, ViewAction::ZoomIn);
        if fit.clicked() {
            actions.push(ViewAction::ZoomReset);
        }
        actions
    }

    pub fn has_bar(&self) -> bool {
        let pages = self.page_count() > 1 && !self.is_workbook();
        pages || matches!(self, Self::Image(_) | Self::Pdf(_))
    }

    fn is_workbook(&self) -> bool {
        matches!(self, Self::Document(view) if view.preview.format == DocumentFormat::Xlsx)
    }

    pub fn draw(
        &mut self,
        ui: &mut egui::Ui,
        page: usize,
        find: &mut Find,
        colors: ThemeColors,
    ) -> Vec<ViewAction> {
        match self {
            Self::Text(view) => view.draw(ui, find, colors),
            Self::Image(view) => view.draw(ui, colors),
            Self::Pdf(view) => view.draw(ui, page, find, colors),
            Self::Document(view) => return view.draw(ui, page, find, colors),
            Self::Archive(view) => draw_archive(ui, view, colors),
            Self::Unsupported(reason) => note(ui, reason, colors),
        }
        Vec::new()
    }
}

/// Reserves the picture's place, in the middle when there is room to spare.
fn draw_picture(
    ui: &mut egui::Ui,
    texture: &TextureHandle,
    size: egui::Vec2,
    room: egui::Vec2,
    colors: ThemeColors,
) {
    let (area, _) = ui.allocate_exact_size(size.max(room), egui::Sense::hover());
    let place = Rect::from_center_size(area.center(), size);
    egui::Image::new(texture)
        .corner_radius(4)
        .paint_at(ui, place);
    let line = Stroke::new(1.0, colors.border);
    ui.painter()
        .rect_stroke(place, 4, line, egui::StrokeKind::Outside);
}

impl PdfView {
    fn draw(&self, ui: &mut egui::Ui, page: usize, find: &mut Find, colors: ThemeColors) {
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let room = ui.available_width();
                let width = (room - 48.0).clamp(100.0, 800.0) * self.zoom;
                let image = self.texture.size_vec2();
                let size = vec2(width, width * image.y / image.x);
                ui.add_space(8.0);
                draw_picture(ui, &self.texture, size, vec2(room, 0.0), colors);
                ui.add_space(16.0);
                sheet(ui, colors, |ui| self.draw_text(ui, page, find, colors));
                ui.add_space(BAR_SPACE);
            });
    }

    fn draw_text(&self, ui: &mut egui::Ui, page: usize, find: &mut Find, colors: ThemeColors) {
        let pages = &self.preview.text;
        let text = pages.get(page).map(String::as_str).unwrap_or("");
        if !text.trim().is_empty() {
            ui.label(egui::RichText::new("Page text").font(strong(ui, 16.0)));
            note(ui, "Select it and press Ctrl+C to copy.", colors);
            ui.add_space(8.0);
            let job = plain_job(ui, text, false, colors);
            find.show(ui, job, (page, 0), colors);
        } else if !self.preview.text_truncated && pages.iter().all(|text| text.trim().is_empty()) {
            let scanned = "This PDF has no selectable text. It may be a scanned document.";
            note(ui, scanned, colors);
        } else {
            note(ui, "This page has no selectable text.", colors);
        }
        if self.preview.text_truncated {
            note(ui, "This PDF has more text than Preview can show.", colors);
        }
    }
}

impl TextView {
    fn new(label: &str, preview: TextPreview, monospace: bool) -> Self {
        Self {
            text: preview.text,
            truncated: preview.truncated,
            monospace,
            label: label.to_string(),
            spans: Vec::new(),
            table: None,
        }
    }

    fn highlighted(
        label: &str,
        preview: HighlightedTextPreview,
        monospace: bool,
    ) -> Result<Self, String> {
        let mut offset = 0;
        for span in &preview.spans {
            if span.start != offset
                || span.end < span.start
                || span.end > preview.text.len()
                || !preview.text.is_char_boundary(span.start)
                || !preview.text.is_char_boundary(span.end)
            {
                return Err("worker returned invalid highlight spans".to_string());
            }
            offset = span.end;
        }
        if offset != preview.text.len() {
            return Err("worker returned incomplete highlight spans".to_string());
        }
        Ok(Self {
            text: preview.text,
            truncated: preview.truncated,
            monospace,
            label: label.to_string(),
            spans: preview.spans,
            table: None,
        })
    }

    fn draw(&self, ui: &mut egui::Ui, find: &mut Find, colors: ThemeColors) {
        if self.truncated {
            column(ui, 760.0, |ui| {
                note(
                    ui,
                    "This file is long. Only the first part is shown.",
                    colors,
                );
            });
        }
        if let Some(table) = &self.table {
            column(ui, f32::INFINITY, |ui| {
                table.draw(ui, &self.text, find, (0, 0), colors);
            });
            return;
        }
        if self.monospace && self.label != "Markdown" {
            self.draw_code(ui, find, colors);
            return;
        }
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(8.0);
                sheet(ui, colors, |ui| {
                    let mut job = if self.spans.is_empty() {
                        plain_job(ui, &self.text, false, colors)
                    } else {
                        self.markdown_job(ui, colors)
                    };
                    job.wrap.max_width = ui.available_width();
                    find.show(ui, job, (0, 0), colors);
                });
                ui.add_space(24.0);
            });
    }

    /// Code keeps its long lines and has their numbers beside it.
    fn draw_code(&self, ui: &mut egui::Ui, find: &mut Find, colors: ThemeColors) {
        let format = |color| egui::text::TextFormat {
            font_id: egui::FontId::monospace(14.0),
            line_height: Some(21.0),
            color,
            ..Default::default()
        };
        let mut job = egui::text::LayoutJob::default();
        for span in &self.spans {
            let color = colors.syntax(span.scope);
            job.append(&self.text[span.start..span.end], 0.0, format(color));
        }
        if self.spans.is_empty() {
            job.append(&self.text, 0.0, format(colors.text));
        }
        let count = self.text.trim_end_matches('\n').matches('\n').count() + 1;
        let mut numbers = egui::text::LayoutJob {
            halign: egui::Align::RIGHT,
            ..Default::default()
        };
        let lines: String = (1..=count).map(|line| format!("{line}\n")).collect();
        numbers.append(&lines, 0.0, format(colors.text_muted));
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(8.0);
                ui.horizontal_top(|ui| {
                    let numbers = ui.painter().layout_job(numbers);
                    let gutter = numbers.rect.width() + 24.0;
                    let size = vec2(gutter, numbers.rect.height());
                    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    ui.painter().galley(rect.right_top(), numbers, colors.text);
                    ui.add_space(12.0);
                    find.show(ui, job, (0, 0), colors);
                    ui.add_space(24.0);
                });
                ui.add_space(24.0);
            });
    }

    /// Headings are large and the marks around them small, but still in the
    /// text, so that Find and copying see the same letters.
    fn markdown_job(&self, ui: &egui::Ui, colors: ThemeColors) -> egui::text::LayoutJob {
        let mut job = egui::text::LayoutJob::default();
        let mut spans = self.spans.iter().peekable();
        let (mut start, mut code) = (0, false);
        for line in self.text.split_inclusive('\n') {
            let end = start + line.len();
            let level = line.bytes().take_while(|byte| *byte == b'#').count();
            let heading = !code && (1..=6).contains(&level) && line[level..].starts_with(' ');
            let fence = line.starts_with("```");
            code ^= fence;
            let (font_id, line_height) = if heading {
                let size = [28.0, 21.0, 17.0, 16.0, 16.0, 16.0][level - 1];
                (strong(ui, size), size * 1.5)
            } else if code || fence {
                (egui::FontId::monospace(14.0), 22.0)
            } else {
                (egui::FontId::proportional(16.0), 26.0)
            };
            if heading || fence {
                // The mark takes no room to speak of.
                let mark = if heading { level + 1 } else { line.len() };
                let size_above = line_height + 20.0;
                let hidden = egui::text::TextFormat {
                    font_id: egui::FontId::proportional(1.0),
                    // It also makes the space above a heading.
                    line_height: Some(if heading && start > 0 {
                        size_above
                    } else {
                        12.0
                    }),
                    color: egui::Color32::TRANSPARENT,
                    ..Default::default()
                };
                job.append(&line[..mark], 0.0, hidden);
                start += mark;
            }
            while start < end {
                while spans.next_if(|span| span.end <= start).is_some() {}
                let span = spans.peek();
                let until = span.map_or(end, |span| span.end.min(end));
                let scope = span.map_or(Scope::Text, |span| span.scope);
                let color = if heading {
                    colors.text
                } else {
                    colors.syntax(scope)
                };
                let format = egui::text::TextFormat {
                    font_id: font_id.clone(),
                    line_height: Some(line_height),
                    color,
                    valign: egui::Align::BOTTOM,
                    ..Default::default()
                };
                job.append(&self.text[start..until], 0.0, format);
                start = until;
            }
        }
        job
    }
}

impl ImageView {
    fn new(ctx: &egui::Context, name: String, preview: ImagePreview) -> Result<Self, String> {
        let texture = load_thumbnail(ctx, &name, &preview.thumbnail)?;
        Ok(Self {
            preview,
            texture,
            zoom: 1.0,
            scale: 1.0,
        })
    }

    /// Fits the whole picture in the window, but never blows a small one up.
    fn draw(&mut self, ui: &mut egui::Ui, colors: ThemeColors) {
        let own = vec2(self.preview.width as f32, self.preview.height as f32);
        let room = ui.available_size() - vec2(48.0, BAR_SPACE);
        let fit = (room.x / own.x).min(room.y / own.y).min(1.0);
        self.scale = fit.max(0.01) * self.zoom;
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let room = vec2(ui.available_width(), room.y.max(1.0));
                draw_picture(ui, &self.texture, own * self.scale, room, colors);
                ui.add_space(BAR_SPACE - 8.0);
            });
    }
}

impl DocumentView {
    fn new(ctx: &egui::Context, generation: u64, preview: DocumentPreview) -> Result<Self, String> {
        let mut pages = Vec::with_capacity(preview.pages.len());
        for (page_index, page) in preview.pages.iter().enumerate() {
            let mut blocks = Vec::with_capacity(page.blocks.len());
            for (block_index, block) in page.blocks.iter().enumerate() {
                blocks.push(match block {
                    DocumentBlock::Text(text) => DocumentBlockView::Text(text.clone()),
                    DocumentBlock::Image(image) => DocumentBlockView::Image(ImageView::new(
                        ctx,
                        format!("preview-{generation}-document-{page_index}-{block_index}"),
                        image.clone(),
                    )?),
                });
            }
            let sheet = preview.format == DocumentFormat::Xlsx;
            let tables = blocks.iter().map(|block| match block {
                DocumentBlockView::Text(text) if sheet => Some(Table::new(text, b'\t', false)),
                _ => None,
            });
            pages.push(DocumentPageView {
                label: page.label.clone(),
                tables: tables.collect(),
                blocks,
            });
        }
        Ok(Self { preview, pages })
    }

    fn draw(
        &mut self,
        ui: &mut egui::Ui,
        page: usize,
        find: &mut Find,
        colors: ThemeColors,
    ) -> Vec<ViewAction> {
        let workbook = self.preview.format == DocumentFormat::Xlsx;
        let mut actions = Vec::new();
        column(ui, if workbook { f32::INFINITY } else { 760.0 }, |ui| {
            if workbook {
                actions = sheet_tabs(ui, page, &self.pages, colors);
            }
            if self.preview.truncated {
                note(
                    ui,
                    "This file is long. Only the first part is shown.",
                    colors,
                );
            }
            for warning in &self.preview.warnings {
                note(ui, &format!("Left out: {warning}"), colors);
            }
            if self.pages.get(page).is_none() {
                note(ui, "This document has nothing to show.", colors);
            }
        });
        let page_index = page;
        let Some(page) = self.pages.get(page) else {
            return actions;
        };
        // One table and nothing else scrolls by itself and only draws what shows.
        if let ([DocumentBlockView::Text(text)], [Some(table)]) =
            (&page.blocks[..], &page.tables[..])
        {
            column(ui, f32::INFINITY, |ui| {
                table.draw(ui, text, find, (page_index, 0), colors);
            });
            return actions;
        }
        egui::ScrollArea::vertical()
            .id_salt(page_index)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(8.0);
                sheet(ui, colors, |ui| {
                    ui.spacing_mut().item_spacing.y = 12.0;
                    for (index, block) in page.blocks.iter().enumerate() {
                        match (block, &page.tables[index]) {
                            (DocumentBlockView::Text(text), Some(table)) => {
                                table.draw(ui, text, find, (page_index, index), colors);
                            }
                            (DocumentBlockView::Text(text), None) => {
                                let mut offset = 0;
                                for line in text.split_inclusive('\n') {
                                    let job = plain_job(ui, line.trim_end(), false, colors);
                                    let place = (page_index, index);
                                    find.show_part(ui, job, place, offset, colors);
                                    offset += line.len();
                                }
                            }
                            (DocumentBlockView::Image(image), _) => {
                                ui.add(
                                    egui::Image::new(&image.texture)
                                        .fit_to_original_size(1.0)
                                        .corner_radius(4)
                                        .max_width(ui.available_width()),
                                );
                            }
                        }
                    }
                });
                ui.add_space(BAR_SPACE);
            });
        actions
    }
}

fn plain_job(
    ui: &egui::Ui,
    text: &str,
    monospace: bool,
    colors: ThemeColors,
) -> egui::text::LayoutJob {
    let style = if monospace {
        egui::TextStyle::Monospace
    } else {
        egui::TextStyle::Body
    };
    let font = style.resolve(ui.style());
    let width = ui.available_width();
    let mut job = egui::text::LayoutJob::simple(text.to_string(), font, colors.text, width);
    for section in &mut job.sections {
        section.format.line_height = Some(26.0);
    }
    job
}

fn sheet_tabs(
    ui: &mut egui::Ui,
    page: usize,
    pages: &[DocumentPageView],
    colors: ThemeColors,
) -> Vec<ViewAction> {
    let mut actions = Vec::new();
    if pages.len() > 1 {
        ui.horizontal_wrapped(|ui| {
            for (index, sheet) in pages.iter().enumerate() {
                let chosen = index == page;
                let mut label = egui::RichText::new(&sheet.label);
                if chosen {
                    label = label.color(colors.accent_text);
                }
                let tab = egui::Button::selectable(chosen, label)
                    .corner_radius(CONTROL_RADIUS)
                    .min_size(vec2(0.0, 36.0));
                if ui.add(tab).clicked() {
                    actions.push(ViewAction::Page(index));
                }
            }
        });
        ui.add_space(4.0);
    }
    actions
}

fn load_thumbnail(
    ctx: &egui::Context,
    name: &str,
    thumbnail: &Thumbnail,
) -> Result<TextureHandle, String> {
    let width = usize::try_from(thumbnail.width).map_err(|_| "image width is invalid")?;
    let height = usize::try_from(thumbnail.height).map_err(|_| "image height is invalid")?;
    if width == 0 || height == 0 {
        return Err("worker returned an empty image".to_string());
    }
    let pixels = width
        .checked_mul(height)
        .ok_or_else(|| "worker image dimensions overflow".to_string())?;
    if pixels > 16_777_216 {
        return Err("worker image exceeds the UI pixel cap".to_string());
    }
    let expected_bytes = pixels
        .checked_mul(4)
        .ok_or_else(|| "worker image byte count overflows".to_string())?;
    if thumbnail.rgba.len() != expected_bytes {
        return Err("worker image dimensions do not match its RGBA bytes".to_string());
    }
    let max_texture_side = ctx.input(|input| input.max_texture_side);
    if max_texture_side > 0 && (width > max_texture_side || height > max_texture_side) {
        return Err("worker image exceeds the graphics texture limit".to_string());
    }
    let image = ColorImage::from_rgba_unmultiplied([width, height], &thumbnail.rgba);
    Ok(ctx.load_texture(name, image, TextureOptions::LINEAR))
}

fn draw_archive(ui: &mut egui::Ui, preview: &ArchivePreview, colors: ThemeColors) {
    const ROW: f32 = 56.0;
    column(ui, 760.0, |ui| {
        if preview.truncated {
            let shown = preview.entries.len();
            note(
                ui,
                &format!("Only the first {shown} items are shown."),
                colors,
            );
        }
        card(colors, CARD_RADIUS).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::ScrollArea::vertical()
                .auto_shrink([false, true])
                .show_rows(ui, ROW, preview.entries.len(), |ui, rows| {
                    for index in rows {
                        let size = vec2(ui.available_width(), ROW);
                        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                        if index + 1 < preview.entries.len() {
                            let line = Stroke::new(1.0, colors.border);
                            let across = rect.x_range().shrink(16.0);
                            ui.painter().hline(across, rect.bottom(), line);
                        }
                        draw_archive_entry(ui, rect, &preview.entries[index], colors);
                    }
                });
        });
    });
}

fn draw_archive_entry(ui: &mut egui::Ui, rect: Rect, entry: &ArchiveEntry, colors: ThemeColors) {
    let folder = entry.kind == ArchiveEntryKind::Directory;
    let path = entry.name.trim_end_matches('/');
    let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
    let tile = Rect::from_min_size(rect.left_center() + vec2(16.0, -18.0), vec2(36.0, 36.0));
    let high_contrast = colors.background == egui::Color32::BLACK;
    file_tile(ui, tile, name, folder, high_contrast);
    let mut end = String::new();
    if entry.unsafe_path {
        end.push_str("Unsafe path, not extracted  ");
    }
    if entry.name_truncated {
        end.push_str("Name cut short  ");
    }
    if entry.kind == ArchiveEntryKind::Link {
        end.push_str("Link  ");
    }
    if !folder {
        end.push_str(&file_size(entry.size));
    }
    let font = egui::FontId::proportional(14.0);
    let end = ui
        .painter()
        .layout_no_wrap(end, font.clone(), colors.text_muted);
    let mut words = rect.shrink2(vec2(16.0, 0.0));
    words.min.x = tile.right() + 12.0;
    let at = egui::pos2(
        words.right() - end.size().x,
        rect.center().y - end.size().y / 2.0,
    );
    words.max.x = at.x - 16.0;
    ui.painter().galley(at, end, colors.text_muted);
    left_to_right(ui, words, |ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let bold = strong(ui, 15.0);
        one_line(ui, name, bold, colors.text);
        one_line(ui, parent, font, colors.text_muted);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HighlightedTextPreview, ImageFormat, JsonRoot};
    use syntax_highlight::{highlight, Language, Scope, Span};

    #[test]
    fn invalid_worker_images_are_rejected_before_allocation() {
        let ctx = egui::Context::default();
        let preview = Preview::Image(ImagePreview {
            format: ImageFormat::Png,
            width: 16_384,
            height: 16_384,
            thumbnail: Thumbnail {
                width: 16_384,
                height: 16_384,
                rgba: Vec::new(),
            },
        });
        assert!(UiPreview::new(&ctx, 1, preview).is_err());
    }

    #[test]
    fn image_zoom_is_bounded() {
        let ctx = egui::Context::default();
        let preview = Preview::Image(ImagePreview {
            format: ImageFormat::Png,
            width: 1,
            height: 1,
            thumbnail: Thumbnail {
                width: 1,
                height: 1,
                rgba: vec![255, 255, 255, 255],
            },
        });
        let mut preview = UiPreview::new(&ctx, 1, preview).unwrap();
        preview.adjust_zoom(100.0);
        let UiPreview::Image(view) = &preview else {
            panic!("wrong preview");
        };
        assert_eq!(view.zoom, 4.0);
        preview.adjust_zoom(-100.0);
        let UiPreview::Image(view) = &preview else {
            panic!("wrong preview");
        };
        assert_eq!(view.zoom, 0.25);
    }

    #[test]
    fn highlighted_text_is_validated_and_rendered_headlessly() {
        let ctx = egui::Context::default();
        let invalid = Preview::Code(HighlightedTextPreview {
            text: "fn".to_string(),
            truncated: false,
            spans: vec![Span {
                start: 1,
                end: 2,
                scope: Scope::Keyword,
            }],
        });
        assert!(UiPreview::new(&ctx, 1, invalid).is_err());

        let text = "fn main() {}";
        let mut preview = UiPreview::new(
            &ctx,
            1,
            Preview::Code(HighlightedTextPreview {
                text: text.to_string(),
                truncated: false,
                spans: highlight(Language::Rust, text),
            }),
        )
        .unwrap();
        let UiPreview::Text(view) = &preview else {
            panic!("wrong preview");
        };
        assert!(view.spans.iter().any(|span| span.scope == Scope::Keyword));
        let tokens = super::super::tokens::TokenSet::embedded().unwrap();
        let colors = tokens
            .colors(super::super::tokens::ResolvedTheme::Dark)
            .unwrap();
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                preview.draw(ui, 0, &mut Find::default(), colors);
            });
        });
        assert!(output.platform_output.commands.is_empty());
    }

    #[test]
    fn text_view_renders_headlessly() {
        let ctx = egui::Context::default();
        let tokens = super::super::tokens::TokenSet::embedded().unwrap();
        let colors = tokens
            .colors(super::super::tokens::ResolvedTheme::Light)
            .unwrap();
        let mut preview = UiPreview::new(
            &ctx,
            1,
            Preview::Json(crate::JsonPreview {
                text: "{\"url\":\"https://invalid.example\"}".to_string(),
                truncated: false,
                root: JsonRoot::Object,
            }),
        )
        .unwrap();
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                preview.draw(ui, 0, &mut Find::default(), colors);
            });
        });
        assert!(output.platform_output.commands.is_empty());
    }
}
