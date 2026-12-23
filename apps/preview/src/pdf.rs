use crate::budget::Deadline;
use crate::{PdfPreview, PreviewError, PreviewOptions, Thumbnail};
use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::hayro_cmap::WritingMode;
use hayro::hayro_interpret::kurbo::{Affine, BezPath, Point, Rect, Vec2};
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
    // A page is measured in points, so twice that size reads well on a screen.
    let mut scale = 2.0_f64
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

    let (text, text_truncated) = extract_text(&document, page as usize, options, deadline);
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

/// Gaps in ems: wider than this reads as a space between two words.
const WORD_GAP: f64 = 0.17;
/// Moving further than this off the line, or back along it, starts a new line.
const LINE_GAP: f64 = 0.5;

/// Where a glyph sits on the page: its start, its end and one em along the line.
#[derive(Clone, Copy)]
struct Placed {
    start: Point,
    end: Point,
    em: Vec2,
}

impl Placed {
    fn new(transform: Affine, advance: f64) -> Self {
        let start = transform * Point::ZERO;
        Self {
            start,
            end: transform * Point::new(advance, 0.0),
            em: transform * Point::new(1000.0, 0.0) - start,
        }
    }

    /// What belongs between this glyph and the next one. PDF programs split words into several
    /// draw calls and often leave spaces out, so only the positions tell.
    fn separator(&self, next: &Self) -> &'static str {
        let size = self.em.hypot().max(next.em.hypot());
        let length = self.em.hypot();
        if size == 0.0 || length == 0.0 {
            return "\n";
        }
        let gap = next.start - self.end;
        let along = gap.dot(self.em) / length / size;
        let off_line = gap.cross(self.em).abs() / length / size;
        if off_line > LINE_GAP || along < -LINE_GAP {
            "\n"
        } else if along > WORD_GAP {
            " "
        } else {
            ""
        }
    }
}

struct TextExtractor<'a> {
    text: String,
    remaining: &'a mut usize,
    truncated: &'a mut bool,
    deadline: &'a Deadline,
    last_fill: Option<usize>,
    last: Option<Placed>,
}

impl TextExtractor<'_> {
    fn push_text(&mut self, value: &str) {
        if value.is_empty() || *self.truncated {
            return;
        }
        // Text is an extra: running out of time shortens it, the page still shows.
        if self.deadline.check().is_err() {
            *self.truncated = true;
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

    fn separate(&mut self, separator: &str, next: &str) {
        let spaced = self.text.ends_with(char::is_whitespace) || next.starts_with(' ');
        if separator == "\n" || !spaced {
            self.push_text(separator);
        }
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
        props: DrawProps<'doc>,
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
        let horizontal = matches!(glyph_run.writing_mode(), WritingMode::Horizontal);
        if !horizontal && !self.text.is_empty() {
            self.push_text("\n");
        }
        for glyph in glyph_run.glyphs() {
            let value = match glyph.as_unicode() {
                Some(BfString::Char(character)) => character.to_string(),
                Some(BfString::String(string)) => string,
                None => '\u{fffd}'.to_string(),
            };
            if horizontal {
                let advance = match &**glyph {
                    Glyph::Outline(glyph) => glyph.advance_width(),
                    Glyph::Type3(glyph) => glyph.advance_width(),
                };
                let placed = Placed::new(
                    props.transform * glyph.transform(),
                    f64::from(advance.unwrap_or(500.0)),
                );
                if let Some(last) = self.last.replace(placed) {
                    self.separate(last.separator(&placed), &value);
                }
            }
            self.push_text(&value);
            if *self.truncated {
                return;
            }
        }
    }

    fn pop_clip(&mut self) {}

    fn pop_transparency_group(&mut self) {}

    fn draw_image(&mut self, _: Image<'doc, '_>, _: ImageDrawProps<'doc>) {}
}

/// The text of every page, starting with the one on screen in case time or space runs out.
fn extract_text(
    document: &Pdf,
    current: usize,
    options: &PreviewOptions,
    deadline: &Deadline,
) -> (Vec<String>, bool) {
    let cache = InterpreterCache::new();
    let settings = InterpreterSettings {
        render_content: RenderContent::PAGE,
        ..InterpreterSettings::default()
    };
    // Drawing the page needs the rest of the time.
    let deadline = Deadline::new(deadline.remaining() / 2);
    let mut remaining = options.max_text_bytes;
    let mut truncated = false;
    let pages = document.pages();
    let mut texts = vec![String::new(); pages.len()];
    let others = (0..pages.len()).filter(|index| *index != current);
    for index in std::iter::once(current).chain(others) {
        if truncated || deadline.check().is_err() {
            truncated = true;
            break;
        }
        let mut extractor = TextExtractor {
            text: String::new(),
            remaining: &mut remaining,
            truncated: &mut truncated,
            deadline: &deadline,
            last_fill: None,
            last: None,
        };
        let mut context = Context::new(
            Affine::IDENTITY,
            Rect::new(0.0, 0.0, 1.0, 1.0),
            &cache,
            document.xref(),
            settings.clone(),
        );
        interpret_page(&pages[index], &mut context, &mut extractor);
        if !extractor.text.is_empty() {
            extractor.push_text("\n");
        }
        texts[index] = extractor.text;
    }
    (texts, truncated)
}

fn unpremultiply(component: u8, alpha: u8) -> u8 {
    let alpha = u16::from(alpha);
    ((u16::from(component) * 255 + alpha / 2) / alpha).min(255) as u8
}
