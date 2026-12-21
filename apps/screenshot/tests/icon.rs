use screenshot::theme::ScreenshotColors;
use screenshot::{icon_frame, ICON_SIZE};

#[test]
fn original_icon_is_opaque_and_uses_shared_tokens() {
    let icon = icon_frame();
    let colors = ScreenshotColors::from_tokens();
    assert_eq!((icon.width(), icon.height()), (ICON_SIZE, ICON_SIZE));
    assert_eq!(icon.pixel(0, 0), Some(colors.cobalt.channels()));
    assert_eq!(icon.pixel(16, 16), Some(colors.cobalt.channels()));
    assert_eq!(icon.pixel(12, 16), Some(colors.lilac.channels()));
    assert_eq!(icon.pixel(4, 4), Some(colors.sky.channels()));
    assert!(icon.pixels().chunks_exact(4).all(|pixel| pixel[3] == 255));
}

#[test]
fn icon_has_a_real_viewfinder_pattern_not_a_solid_placeholder() {
    let icon = icon_frame();
    let colors = ScreenshotColors::from_tokens();
    let unique = icon
        .pixels()
        .chunks_exact(4)
        .filter(|pixel| *pixel != colors.paper.channels())
        .count();
    assert!(unique > 100);
    assert_ne!(icon.pixel(8, 8), icon.pixel(4, 4));
}
