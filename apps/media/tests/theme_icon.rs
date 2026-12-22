use media::Theme;

#[test]
fn token_themes_have_readable_body_text() {
    for theme in [Theme::light(), Theme::dark(), Theme::high_contrast()] {
        assert!(theme.text.contrast_ratio(&theme.background) >= 4.5);
        assert!(theme.text.contrast_ratio(&theme.surface) >= 4.5);
        assert!(theme.focus_ring.contrast_ratio(&theme.background) >= 3.0);
    }
}

#[test]
fn high_contrast_theme_meets_aaa_for_body_and_muted_text() {
    let theme = Theme::high_contrast();
    for color in [theme.text, theme.text_muted] {
        assert!(color.contrast_ratio(&theme.background) >= 7.0);
        assert!(color.contrast_ratio(&theme.surface) >= 7.0);
    }
}
