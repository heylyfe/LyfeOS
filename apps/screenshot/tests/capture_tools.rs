use design_tokens::ui::UiTheme;
use design_tokens::Rgb;
use screenshot::theme::{Bgra, ScreenshotColors};
use screenshot::{
    color_at, copy_color_with_retry, fit_frame, hex_color, initial_pin_bounds, validate_hotkeys,
    DesktopFrame, FakeClipboard, Frame, Hotkey, Monitor, Point, Rect, RetryPolicy,
    COLOR_PICKER_HOTKEY, LYFEOS_GLOBAL_HOTKEYS, PIN_HOTKEY,
};

fn desktop() -> DesktopFrame {
    let bounds = Rect::new(-20, -10, 60, 50);
    let mut pixels = vec![255; 80 * 60 * 4];
    pixels[..4].copy_from_slice(&[0x33, 0x22, 0x11, 0]);
    DesktopFrame {
        bounds,
        image: Frame::packed_bgra(80, 60, pixels).unwrap(),
        monitors: vec![Monitor::new(0, bounds, 96, true)],
        active_window: None,
    }
}

#[test]
fn screen_colours_use_desktop_coordinates_and_copy_uppercase_hex() {
    let desktop = desktop();
    let picked = color_at(&desktop, Point::new(-20, -10)).unwrap();
    assert_eq!(
        picked,
        Rgb {
            r: 0x11,
            g: 0x22,
            b: 0x33
        }
    );
    assert_eq!(hex_color(picked), "#112233");
    let mut clipboard = FakeClipboard::default();
    let copied =
        copy_color_with_retry(&mut clipboard, picked, RetryPolicy::default(), &mut |_| {}).unwrap();
    assert_eq!(copied, "#112233");
    assert_eq!(clipboard.texts, vec!["#112233"]);
    assert_eq!(
        hex_color(Rgb {
            r: 0,
            g: 0xab,
            b: 0xff
        }),
        "#00ABFF"
    );
    assert_eq!(
        hex_color(color_at(&desktop, Point::new(59, 49)).unwrap()),
        "#FFFFFF"
    );
    assert_eq!(color_at(&desktop, Point::new(-21, -10)), None);
    assert_eq!(color_at(&desktop, Point::new(60, 49)), None);
}

#[test]
fn screenshot_colours_use_shared_ui_theme_roles() {
    let theme = UiTheme::high_contrast();
    let colors = ScreenshotColors::from_theme(theme);
    assert_eq!(colors.paper, Bgra::from_rgb(theme.surface));
    assert_eq!(colors.ink, Bgra::from_rgb(theme.text));
    assert_eq!(colors.cobalt, Bgra::from_rgb(theme.accent_fill));
    assert_eq!(colors.on_accent, Bgra::from_rgb(theme.accent_text));
}

#[test]
fn pin_placement_preserves_aspect_ratio_and_stays_inside_work_area() {
    let work = Rect::new(-100, -50, 1100, 750);
    assert_eq!(
        initial_pin_bounds(400, 200, Point::new(0, 0), work, 96),
        Some(Rect::new(16, 16, 416, 216))
    );
    assert_eq!(
        initial_pin_bounds(1000, 500, Point::new(1090, 740), work, 96),
        Some(Rect::new(620, 510, 1100, 750))
    );
    assert_eq!(
        fit_frame(200, 100, Rect::new(10, 20, 110, 120)),
        Some(Rect::new(10, 45, 110, 95))
    );
    assert_eq!(initial_pin_bounds(0, 100, Point::default(), work, 96), None);
    assert_eq!(fit_frame(100, 100, Rect::default()), None);
}

#[test]
fn new_global_hotkeys_are_unused_and_cannot_be_reassigned_to_capture() {
    for (fixed, key) in [(PIN_HOTKEY, b'P'), (COLOR_PICKER_HOTKEY, b'K')] {
        assert!(!LYFEOS_GLOBAL_HOTKEYS.contains(&fixed));
        let capture = fixed.parse::<Hotkey>().unwrap();
        assert_eq!(capture.virtual_key(), Some(u32::from(key)));
        assert!(validate_hotkeys(&capture).is_err());
    }
    assert_ne!(PIN_HOTKEY, COLOR_PICKER_HOTKEY);
    let capture = "Ctrl+Alt+S".parse::<Hotkey>().unwrap();
    assert!(validate_hotkeys(&capture).is_ok());
}
