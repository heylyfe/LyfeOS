use crate::budget::Deadline;
use crate::{PdfPreview, PreviewError, PreviewOptions, Thumbnail};
use hayro::hayro_interpret::{InterpreterSettings, RenderContent};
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
    })
}

fn unpremultiply(component: u8, alpha: u8) -> u8 {
    let alpha = u16::from(alpha);
    ((u16::from(component) * 255 + alpha / 2) / alpha).min(255) as u8
}
