use crate::{
    write_text_with_retry, ClipboardBackend, ClipboardError, DesktopFrame, Point, RetryPolicy,
};
use design_tokens::Rgb;
use std::time::Duration;

pub fn color_at(desktop: &DesktopFrame, point: Point) -> Option<Rgb> {
    let x = u32::try_from(point.x.checked_sub(desktop.bounds.left)?).ok()?;
    let y = u32::try_from(point.y.checked_sub(desktop.bounds.top)?).ok()?;
    let pixel = desktop.image.pixel(x, y)?;
    Some(Rgb {
        r: pixel[2],
        g: pixel[1],
        b: pixel[0],
    })
}

pub fn hex_color(color: Rgb) -> String {
    format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b)
}

pub fn copy_color_with_retry(
    backend: &mut dyn ClipboardBackend,
    color: Rgb,
    policy: RetryPolicy,
    sleep: &mut dyn FnMut(Duration),
) -> Result<String, ClipboardError> {
    let hex = hex_color(color);
    write_text_with_retry(backend, &hex, policy, sleep)?;
    Ok(hex)
}
