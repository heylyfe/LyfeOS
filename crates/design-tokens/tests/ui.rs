use design_tokens::ui::{colorref, fonts, Metrics, UiTheme, THEME_NAMES};
use design_tokens::Rgb;

#[test]
fn every_theme_resolves_without_fallback_ink() {
    for name in THEME_NAMES {
        let theme = UiTheme::named(name);
        assert_eq!(theme.name, name);
        assert_ne!(
            theme.text, theme.background,
            "{name}: text equals background"
        );
    }
}

#[test]
fn filled_buttons_are_readable_in_every_theme() {
    for name in THEME_NAMES {
        let t = UiTheme::named(name);
        let min = if name == "high-contrast" { 7.0 } else { 4.5 };
        let ratio = t.accent_text.contrast_ratio(&t.accent_fill);
        assert!(ratio >= min, "{name}: button text {ratio:.2}:1 < {min}:1");
    }
}

#[test]
fn text_is_readable_on_raised_surfaces_and_focus_is_visible() {
    for name in THEME_NAMES {
        let t = UiTheme::named(name);
        for (bg, label) in [(t.surface_raised, "raised"), (t.surface, "surface")] {
            assert!(t.text.contrast_ratio(&bg) >= 4.5, "{name}: text on {label}");
            assert!(
                t.text_muted.contrast_ratio(&bg) >= 4.5,
                "{name}: muted on {label}"
            );
            assert!(
                t.focus_ring.contrast_ratio(&bg) >= 3.0,
                "{name}: focus on {label}"
            );
            assert!(
                t.danger.contrast_ratio(&bg) >= 4.5,
                "{name}: danger on {label}"
            );
        }
    }
}

#[test]
fn unknown_theme_is_dark() {
    assert_eq!(UiTheme::named("sepia"), UiTheme::dark());
}

#[test]
fn metrics_come_from_tokens_and_sit_on_the_4px_grid() {
    let m = Metrics::standard();
    assert_eq!((m.window_padding, m.gap, m.control_height), (16, 8, 32));
    for v in [
        m.window_padding,
        m.gap,
        m.control_height,
        m.radius,
        m.radius_large,
        m.icon,
    ] {
        assert_eq!(v % 4, 0, "{v} is off the 4 px grid");
    }
    assert!(m.focus_width >= 2);
    assert_eq!(Metrics::scale(16, 144), 24);
    assert_eq!(Metrics::scale(16, 0), 16);
}

#[test]
fn colorref_is_bgr() {
    assert_eq!(
        colorref(Rgb {
            r: 0x11,
            g: 0x22,
            b: 0x33
        }),
        0x0033_2211
    );
    assert!(!fonts::UI.is_empty() && !fonts::MONO.is_empty());
}
