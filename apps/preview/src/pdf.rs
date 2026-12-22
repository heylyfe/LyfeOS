use crate::budget::Deadline;
use crate::{PdfPreview, PreviewError, PreviewOptions, Thumbnail};
use hayro::hayro_interpret::font::GlyphRun;
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::kurbo::{Affine, BezPath, Rect};
use hayro::hayro_interpret::{
    interpret_page, BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image,
    ImageDrawProps, InterpreterCache, InterpreterSettings, RenderContent, SoftMask,
};
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};

pub(crate) fn preview(
    bytes: &[u8],
    page: u32,
    options: &PreviewOptions,
    deadline: &Deadline,
) -> Result<PdfPreview, PreviewError> {
    let document = Pdf::new(bytes.to_vec())
        .map_err(|error| PreviewError::InvalidData(format!("invalid PDF: {error}")))?;
    deadline.check()?;
    let pages = document.pages();
    if pages.is_empty() {
        return Err(PreviewError::InvalidData("PDF has no pages".to_string()));
    }
    if pages.len() > options.max_pdf_pages {
        return Err(PreviewError::LimitExceeded("PDF page count cap"));
    }
    let total_pages = u32::try_from(pages.len())
        .map_err(|_| PreviewError::LimitExceeded("PDF page count cap"))?;
    let page_index = usize::try_from(page)
        .map_err(|_| PreviewError::InvalidData("PDF page index is too large".to_string()))?;
    let page_ref = pages.get(page_index).ok_or_else(|| {
        PreviewError::InvalidData(format!("PDF page index {page} is outside 0..{total_pages}"))
    })?;
    let (source_width, source_height) = page_ref.render_dimensions();
    if !source_width.is_finite()
        || !source_height.is_finite()
        || source_width <= 0.0
        || source_height <= 0.0
    {
        return Err(PreviewError::InvalidData(
            "PDF page dimensions must be finite and positive".to_string(),
        ));
    }
    if source_width > options.max_image_dimension as f32
        || source_height > options.max_image_dimension as f32
    {
        return Err(PreviewError::LimitExceeded("PDF page dimension cap"));
    }
    deadline.check()?;

    let max_axis = options.max_thumbnail_dimension.min(u32::from(u16::MAX)) as f64;
    let source_width_f64 = f64::from(source_width);
    let source_height_f64 = f64::from(source_height);
    let mut scale = 1.0_f64
        .min(max_axis / source_width_f64)
        .min(max_axis / source_height_f64);
    let max_pixels = options
        .max_image_pixels
        .min(options.max_image_alloc_bytes / 4);
    let source_pixels = source_width_f64 * source_height_f64;
    if source_pixels > 0.0 {
        scale = scale.min((max_pixels as f64 / source_pixels).sqrt());
    }
    if !scale.is_finite() || scale <= 0.0 {
        return Err(PreviewError::LimitExceeded("PDF page pixel cap"));
    }
    let scale = scale as f32;
    let width = (source_width * scale) as u32;
    let height = (source_height * scale) as u32;
    if width == 0 || height == 0 {
        return Err(PreviewError::LimitExceeded(
            "PDF page aspect ratio exceeds thumbnail budget",
        ));
    }
    let output_pixels = u64::from(width) * u64::from(height);
    if output_pixels > options.max_image_pixels {
        return Err(PreviewError::LimitExceeded("PDF page pixel cap"));
    }
    let output_bytes = output_pixels
        .checked_mul(4)
        .ok_or(PreviewError::LimitExceeded("PDF page allocation cap"))?;
    if output_bytes > options.max_image_alloc_bytes {
        return Err(PreviewError::LimitExceeded("PDF page allocation cap"));
    }

    let (text, text_truncated) = extract_text(&document, options, deadline)?;
    let settings = InterpreterSettings {
        render_content: RenderContent::PAGE,
        ..InterpreterSettings::default()
    };
    let render_settings = RenderSettings {
        glyph_caching: false,
        ..RenderSettings::default()
    };
    let pixmap = hayro::render(
        page_ref,
        &RenderCache::new(),
        &settings,
        &render_settings,
        &PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: WHITE,
        },
    );
    deadline.check()?;
    if u32::from(pixmap.width()) != width || u32::from(pixmap.height()) != height {
        return Err(PreviewError::InvalidData(
            "PDF renderer returned inconsistent page dimensions".to_string(),
        ));
    }
    let mut rgba = Vec::with_capacity(output_bytes as usize);
    for pixel in pixmap.data() {
        let alpha = pixel.a;
        if alpha == 0 {
            rgba.extend_from_slice(&[0, 0, 0, 0]);
        } else if alpha == 255 {
            rgba.extend_from_slice(&[pixel.r, pixel.g, pixel.b, alpha]);
        } else {
            rgba.extend_from_slice(&[
                unpremultiply(pixel.r, alpha),
                unpremultiply(pixel.g, alpha),
                unpremultiply(pixel.b, alpha),
                alpha,
            ]);
        }
    }
    if rgba.len() != output_bytes as usize {
        return Err(PreviewError::InvalidData(
            "PDF renderer returned an inconsistent pixel buffer".to_string(),
        ));
    }
    Ok(PdfPreview {
        page,
        total_pages,
        thumbnail: Thumbnail {
            width,
            height,
            rgba,
        },
        text,
        text_truncated,
    })
}

struct TextExtractor<'a> {
    text: String,
    remaining: &'a mut usize,
    truncated: &'a mut bool,
    deadline: &'a Deadline,
    error: Option<PreviewError>,
    last_fill: Option<usize>,
}

impl TextExtractor<'_> {
    fn push_text(&mut self, value: &str) {
        if value.is_empty() || *self.truncated || self.error.is_some() {
            return;
        }
        if let Err(error) = self.deadline.check() {
            self.error = Some(error);
            return;
        }
        if value.len() > *self.remaining {
            let mut end = *self.remaining;
            while !value.is_char_boundary(end) {
                end = end.saturating_sub(1);
            }
            self.text.push_str(&value[..end]);
            *self.remaining = 0;
            *self.truncated = true;
            return;
        }
        self.text.push_str(value);
        *self.remaining -= value.len();
    }
}

impl<'doc> Device<'doc> for TextExtractor<'_> {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'doc>, _: &DrawMode) {}

    fn push_clip_path(&mut self, _: &ClipPath) {}

    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'doc>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }

    fn draw_glyph_run(
        &mut self,
        glyph_run: &GlyphRun<'_, 'doc>,
        _: DrawProps<'doc>,
        draw_mode: &DrawMode,
    ) {
        let pointer = glyph_run.glyphs().as_ptr() as usize;
        let duplicate_stroke =
            matches!(draw_mode, DrawMode::Stroke(_)) && self.last_fill == Some(pointer);
        self.last_fill = if matches!(draw_mode, DrawMode::Fill(_)) {
            Some(pointer)
        } else {
            None
        };
        if duplicate_stroke {
            return;
        }
        for glyph in glyph_run.glyphs() {
            let value = match glyph.as_unicode() {
                Some(BfString::Char(character)) => character.to_string(),
                Some(BfString::String(string)) => string,
                None => '\u{fffd}'.to_string(),
            };
            self.push_text(&value);
            if *self.truncated || self.error.is_some() {
                return;
            }
        }
        self.push_text("\n");
    }

    fn pop_clip(&mut self) {}

    fn pop_transparency_group(&mut self) {}

    fn draw_image(&mut self, _: Image<'doc, '_>, _: ImageDrawProps<'doc>) {}
}

fn extract_text(
    document: &Pdf,
    options: &PreviewOptions,
    deadline: &Deadline,
) -> Result<(Vec<String>, bool), PreviewError> {
    let cache = InterpreterCache::new();
    let settings = InterpreterSettings {
        render_content: RenderContent::PAGE,
        ..InterpreterSettings::default()
    };
    let mut remaining = options.max_text_bytes;
    let mut truncated = false;
    let mut texts = Vec::with_capacity(document.pages().len());
    for page in document.pages().iter() {
        deadline.check()?;
        if truncated {
            texts.push(String::new());
            continue;
        }
        let mut extractor = TextExtractor {
            text: String::new(),
            remaining: &mut remaining,
            truncated: &mut truncated,
            deadline,
            error: None,
            last_fill: None,
        };
        let mut context = Context::new(
            Affine::IDENTITY,
            Rect::new(0.0, 0.0, 1.0, 1.0),
            &cache,
            document.xref(),
            settings.clone(),
        );
        interpret_page(page, &mut context, &mut extractor);
        if let Some(error) = extractor.error.take() {
            return Err(error);
        }
        texts.push(extractor.text);
    }
    Ok((texts, truncated))
}

fn unpremultiply(component: u8, alpha: u8) -> u8 {
    let alpha = u16::from(alpha);
    ((u16::from(component) * 255 + alpha / 2) / alpha).min(255) as u8
}
