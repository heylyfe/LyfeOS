use crate::{
    ArchiveEntry, ArchivePreview, DocumentBlock, DocumentFormat, DocumentPreview,
    HighlightedTextPreview, ImagePreview, PdfPreview, Preview, TextPreview, Thumbnail,
};
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use syntax_highlight::Span;

use super::find::Find;
use super::tokens::ThemeColors;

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
}

pub struct ImageView {
    pub preview: ImagePreview,
    pub texture: TextureHandle,
    pub zoom: f32,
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
                label: format!("JSON {:?}", preview.root).to_lowercase(),
                spans: Vec::new(),
            }),
            Preview::Csv(preview) => Self::Text(TextView::new("CSV", preview, true)),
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
            Self::Image(view) => format!("{:?} image", view.preview.format),
            Self::Pdf(_) => "PDF".to_string(),
            Self::Document(view) => format!("{:?}", view.preview.format),
            Self::Archive(view) => format!("{:?} archive list", view.format),
            Self::Unsupported(_) => "Unsupported".to_string(),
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

    pub fn draw(
        &mut self,
        ui: &mut egui::Ui,
        page: usize,
        find: &mut Find,
        colors: ThemeColors,
    ) -> Vec<ViewAction> {
        match self {
            Self::Text(view) => {
                view.draw(ui, find, colors);
                Vec::new()
            }
            Self::Image(view) => {
                let mut actions = zoom_controls(ui, view.zoom);
                egui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add(egui::Image::new(&view.texture).fit_to_original_size(view.zoom));
                    });
                actions.extend(view.metadata(ui));
                actions
            }
            Self::Pdf(view) => {
                let mut actions = page_controls(ui, page, view.preview.total_pages as usize);
                actions.extend(zoom_controls(ui, view.zoom));
                egui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add(egui::Image::new(&view.texture).fit_to_original_size(view.zoom));
                        if view.preview.text_truncated {
                            ui.label("PDF text is truncated at the configured safety limit.");
                        }
                        let text = view.preview.text.get(page).map(String::as_str).unwrap_or("");
                        if text.trim().is_empty() {
                            if !view.preview.text_truncated
                                && view
                                    .preview
                                    .text
                                    .iter()
                                    .all(|text| text.trim().is_empty())
                            {
                                ui.label(
                                    "This PDF has no selectable text. It may be a scanned document.",
                                );
                            } else {
                                ui.label("This page has no selectable text.");
                            }
                        } else {
                            ui.label("Page text — select it and press Ctrl+C:");
                            let job = plain_job(ui, text, false, colors);
                            find.show(ui, job, (page, 0), colors);
                        }
                    });
                actions
            }
            Self::Document(view) => view.draw(ui, page, find, colors),
            Self::Archive(view) => {
                draw_archive(ui, view, colors);
                Vec::new()
            }
            Self::Unsupported(reason) => {
                ui.label("No preview renderer is available for this file type.");
                ui.label(reason.as_str());
                ui.label("Nothing was opened, extracted, or executed.");
                Vec::new()
            }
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
        })
    }

    fn draw(&self, ui: &mut egui::Ui, find: &mut Find, colors: ThemeColors) {
        if self.truncated {
            ui.label("Text is truncated at the configured safety limit.");
        }
        if self.spans.is_empty() {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let job = plain_job(ui, &self.text, self.monospace, colors);
                    find.show(ui, job, (0, 0), colors);
                });
            return;
        }
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let font_id = if self.monospace {
                    ui.style().text_styles[&egui::TextStyle::Monospace].clone()
                } else {
                    ui.style().text_styles[&egui::TextStyle::Body].clone()
                };
                let mut job = egui::text::LayoutJob::default();
                for span in &self.spans {
                    job.append(
                        &self.text[span.start..span.end],
                        0.0,
                        egui::text::TextFormat {
                            font_id: font_id.clone(),
                            color: colors.syntax(span.scope),
                            ..Default::default()
                        },
                    );
                }
                find.show(ui, job, (0, 0), colors);
            });
    }
}

impl ImageView {
    fn new(ctx: &egui::Context, name: String, preview: ImagePreview) -> Result<Self, String> {
        let texture = load_thumbnail(ctx, &name, &preview.thumbnail)?;
        Ok(Self {
            preview,
            texture,
            zoom: 1.0,
        })
    }

    fn metadata(&self, ui: &mut egui::Ui) -> Vec<ViewAction> {
        ui.label(format!(
            "Original dimensions: {} × {}; bounded thumbnail: {} × {}",
            self.preview.width,
            self.preview.height,
            self.preview.thumbnail.width,
            self.preview.thumbnail.height
        ));
        Vec::new()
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
            pages.push(DocumentPageView {
                label: page.label.clone(),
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
        let sheets = self.preview.format == DocumentFormat::Xlsx;
        let actions = if sheets {
            sheet_tabs(ui, page, &self.pages, colors)
        } else {
            page_controls(ui, page, self.pages.len())
        };
        if self.preview.truncated {
            ui.label("Document output is truncated at the configured safety limit.");
        }
        for warning in &self.preview.warnings {
            ui.label(format!("Warning: {warning}"));
        }
        let page_index = page;
        let Some(page) = self.pages.get(page) else {
            ui.label("This document has no displayable pages.");
            return actions;
        };
        if !sheets || self.pages.len() == 1 {
            ui.heading(&page.label);
        }
        egui::ScrollArea::vertical()
            .id_salt(page_index)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (index, block) in page.blocks.iter().enumerate() {
                    match block {
                        DocumentBlockView::Text(text) => {
                            let job = plain_job(ui, text, false, colors);
                            find.show(ui, job, (page_index, index), colors);
                        }
                        DocumentBlockView::Image(image) => {
                            ui.add(
                                egui::Image::new(&image.texture)
                                    .fit_to_original_size(1.0)
                                    .max_width(ui.available_width()),
                            );
                        }
                    }
                    ui.add_space(8.0);
                }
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
    egui::text::LayoutJob::simple(text.to_string(), font, colors.text, ui.available_width())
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
                let mut label = egui::RichText::new(&sheet.label);
                if index == page {
                    label = label.color(colors.accent_text);
                }
                if ui.selectable_label(index == page, label).clicked() {
                    actions.push(ViewAction::Page(index));
                }
            }
        });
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

fn zoom_controls(ui: &mut egui::Ui, zoom: f32) -> Vec<ViewAction> {
    let mut actions = Vec::new();
    ui.horizontal(|ui| {
        if ui.button("Zoom out").clicked() {
            actions.push(ViewAction::ZoomOut);
        }
        if ui.button("Zoom in").clicked() {
            actions.push(ViewAction::ZoomIn);
        }
        if ui.button("Reset zoom").clicked() {
            actions.push(ViewAction::ZoomReset);
        }
        ui.label(format!("{:.0}%", zoom * 100.0));
    });
    actions
}

fn page_controls(ui: &mut egui::Ui, page: usize, total: usize) -> Vec<ViewAction> {
    let mut actions = Vec::new();
    if total > 1 {
        ui.horizontal(|ui| {
            if ui
                .add_enabled(page > 0, egui::Button::new("Previous page"))
                .clicked()
            {
                actions.push(ViewAction::PagePrevious);
            }
            if ui
                .add_enabled(page + 1 < total, egui::Button::new("Next page"))
                .clicked()
            {
                actions.push(ViewAction::PageNext);
            }
            ui.label(format!("Page {} of {total}", page + 1));
        });
    }
    actions
}

fn draw_archive(ui: &mut egui::Ui, preview: &ArchivePreview, colors: ThemeColors) {
    if preview.truncated {
        ui.label("Archive list is truncated at the configured safety limit.");
    }
    if let Some(total) = preview.total_entries {
        ui.label(format!("{} of {total} entries", preview.entries.len()));
    }
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(ui, 24.0, preview.entries.len(), |ui, rows| {
            for index in rows {
                let entry = &preview.entries[index];
                draw_archive_entry(ui, entry, colors);
            }
        });
}

fn draw_archive_entry(ui: &mut egui::Ui, entry: &ArchiveEntry, colors: ThemeColors) {
    ui.horizontal(|ui| {
        ui.label(format!("{:?}", entry.kind));
        ui.label(&entry.name);
        ui.label(format!("{} bytes", entry.size));
        if entry.unsafe_path {
            ui.colored_label(colors.accent, "unsafe path; not extracted");
        }
        if entry.name_truncated {
            ui.colored_label(colors.accent, "name truncated");
        }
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
