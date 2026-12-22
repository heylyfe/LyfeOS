use crate::{Point, Rect};
use design_tokens::ui::Metrics;

pub fn initial_pin_bounds(
    frame_width: u32,
    frame_height: u32,
    cursor: Point,
    work: Rect,
    dpi: u32,
) -> Option<Rect> {
    if work.is_empty() {
        return None;
    }
    let maximum = Rect::new(
        0,
        0,
        i32::try_from(work.width())
            .ok()?
            .min(Metrics::scale(480, dpi)),
        i32::try_from(work.height())
            .ok()?
            .min(Metrics::scale(360, dpi)),
    );
    let fitted = fit_frame(frame_width, frame_height, maximum)?;
    let width = fitted.width() as i32;
    let height = fitted.height() as i32;
    let offset = Metrics::scale(16, dpi);
    let x = cursor
        .x
        .saturating_add(offset)
        .clamp(work.left, work.right.saturating_sub(width));
    let y = cursor
        .y
        .saturating_add(offset)
        .clamp(work.top, work.bottom.saturating_sub(height));
    Some(Rect::new(
        x,
        y,
        x.saturating_add(width),
        y.saturating_add(height),
    ))
}

pub fn fit_frame(frame_width: u32, frame_height: u32, area: Rect) -> Option<Rect> {
    if frame_width == 0 || frame_height == 0 || area.is_empty() {
        return None;
    }
    let area_width = i32::try_from(area.width()).ok()?;
    let area_height = i32::try_from(area.height()).ok()?;
    let scale = (f64::from(area_width) / f64::from(frame_width))
        .min(f64::from(area_height) / f64::from(frame_height))
        .min(1.0);
    let width = ((f64::from(frame_width) * scale).round() as i32).clamp(1, area_width);
    let height = ((f64::from(frame_height) * scale).round() as i32).clamp(1, area_height);
    let left = area.left + (area_width - width) / 2;
    let top = area.top + (area_height - height) / 2;
    Some(Rect::new(
        left,
        top,
        left.saturating_add(width),
        top.saturating_add(height),
    ))
}
