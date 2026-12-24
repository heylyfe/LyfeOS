use clipboard_history::theme::{
    reduced_motion_from_system, DisplayMetrics, PopupThemePreference, Rgb, ThemeKind, ThemeMapping,
    TokenError, TokenSet, CANONICAL_JSON,
};
use egui::{Color32, TextStyle, Theme};

fn color(value: Color32) -> Rgb {
    let [r, g, b, _] = value.to_array();
    Rgb { r, g, b }
}

fn assert_contrast(foreground: Rgb, background: Rgb, minimum: f64, usage: &str) {
    let ratio = foreground.contrast_ratio(background);
    assert!(
        ratio + f64::EPSILON >= minimum,
        "{usage}: {} on {} has ratio {ratio:.3}, requires {minimum:.3}",
        foreground.to_hex(),
        background.to_hex()
    );
}

#[test]
fn canonical_json_loads_themes_aliases_and_zero_motion() {
    assert_eq!(CANONICAL_JSON, design_tokens::EMBEDDED_JSON);
    let tokens = TokenSet::from_json(CANONICAL_JSON).unwrap();
    assert_eq!(tokens.version().unwrap(), "0.1.0");
    let mut theme_names = tokens.theme_names();
    theme_names.sort_unstable();
    assert_eq!(theme_names, vec!["dark", "high-contrast", "light"]);
    assert_eq!(
        tokens.color_at("themes.light.colors.background").unwrap(),
        tokens.color_at("palette.paper").unwrap()
    );
    assert_eq!(
        ThemeMapping::embedded(ThemeKind::Light)
            .unwrap()
            .colors
            .surface_raised,
        tokens.color_at("themes.light.colors.surface").unwrap()
    );
    assert_eq!(
        tokens.color_at("themes.dark.colors.accentStrong").unwrap(),
        tokens.color_at("palette.cobalt").unwrap()
    );
    assert_eq!(tokens.pixels_at("spacing.scale.2").unwrap(), 8.0);
    assert_eq!(tokens.pixels_at("radii.md").unwrap(), 8.0);
    assert_eq!(tokens.pixels_at("typography.fontSize.md").unwrap(), 16.0);
    assert_eq!(
        tokens.milliseconds_at("motion.duration.fast").unwrap(),
        100.0
    );
    assert_eq!(
        tokens
            .milliseconds_at("motion.reducedMotion.duration.normal")
            .unwrap(),
        0.0
    );
}

#[test]
fn style_mapping_matches_canonical_tokens_for_every_theme() {
    let tokens = TokenSet::embedded();
    for kind in ThemeKind::ALL {
        let theme = kind.as_str();
        let mapping = ThemeMapping::from_tokens(tokens, kind).unwrap();
        let mut style = egui::Style::default();
        mapping.apply(&mut style, false);

        assert_eq!(style.visuals.dark_mode, kind != ThemeKind::Light);
        assert!(!style.interaction.selectable_labels);
        assert_eq!(
            color(style.visuals.panel_fill),
            tokens
                .color_at(&format!("themes.{theme}.colors.background"))
                .unwrap()
        );
        assert_eq!(
            color(style.visuals.window_fill),
            tokens
                .color_at(&format!("themes.{theme}.colors.surface"))
                .unwrap()
        );
        assert_eq!(
            color(style.visuals.extreme_bg_color),
            mapping.colors.background
        );
        assert_eq!(
            color(style.visuals.faint_bg_color),
            mapping.colors.surface_raised
        );
        assert_eq!(
            color(style.visuals.weak_text_color.unwrap()),
            mapping.colors.text_muted
        );
        assert_eq!(
            color(style.visuals.widgets.noninteractive.fg_stroke.color),
            mapping.colors.text
        );
        assert_eq!(
            color(style.visuals.widgets.inactive.bg_fill),
            mapping.colors.surface
        );
        assert_eq!(
            color(style.visuals.widgets.hovered.bg_fill),
            mapping.colors.surface_raised
        );
        assert_eq!(
            color(style.visuals.widgets.hovered.bg_stroke.color),
            mapping.colors.focus_ring
        );
        assert_eq!(
            style.visuals.widgets.hovered.bg_stroke.width,
            mapping.focus_width()
        );
        assert_eq!(
            color(style.visuals.widgets.active.bg_fill),
            mapping.colors.surface_raised
        );
        assert_eq!(
            color(style.visuals.widgets.active.fg_stroke.color),
            mapping.colors.text
        );
        assert_eq!(
            color(style.visuals.selection.bg_fill),
            mapping.colors.surface_raised
        );
        assert_eq!(
            color(style.visuals.selection.stroke.color),
            mapping.colors.accent
        );

        assert_eq!(style.spacing.item_spacing.x, mapping.spacing.item);
        assert_eq!(style.spacing.item_spacing.y, mapping.spacing.item);
        assert_eq!(
            style.spacing.window_margin.left,
            mapping.spacing.window as i8
        );
        assert_eq!(style.spacing.button_padding.x, mapping.spacing.button_x);
        assert_eq!(style.spacing.button_padding.y, mapping.spacing.button_y);
        assert_eq!(style.spacing.interact_size.x, mapping.spacing.interact);
        assert_eq!(style.spacing.interact_size.y, mapping.spacing.interact);
        assert_eq!(style.spacing.indent, mapping.spacing.indent);
        assert_eq!(style.spacing.scroll.bar_width, mapping.spacing.item);
        assert_eq!(
            style.visuals.window_corner_radius.nw,
            mapping.radii.lg as u8
        );
        assert_eq!(
            style.visuals.widgets.inactive.corner_radius.nw,
            mapping.radii.md as u8
        );
        assert_eq!(
            style.text_styles.get(&TextStyle::Small).unwrap().size,
            mapping.typography.xs
        );
        assert_eq!(
            style.text_styles.get(&TextStyle::Body).unwrap().size,
            mapping.typography.md
        );
        assert_eq!(
            style.text_styles.get(&TextStyle::Button).unwrap().size,
            mapping.typography.md
        );
        assert_eq!(
            style.text_styles.get(&TextStyle::Heading).unwrap().size,
            mapping.typography.xl
        );
        assert_eq!(
            style.text_styles.get(&TextStyle::Monospace).unwrap().size,
            mapping.typography.sm
        );
        assert_eq!(
            style
                .text_styles
                .get(&TextStyle::Name("PopupTitle".into()))
                .unwrap()
                .size,
            mapping.typography.xxl
        );
        assert_eq!(
            mapping.typography.line_normal,
            tokens.number_at("typography.lineHeight.normal").unwrap() as f32
        );
        assert_eq!(
            mapping.focus_width(),
            if kind == ThemeKind::HighContrast {
                3.0
            } else {
                2.0
            }
        );
    }
}

#[test]
fn every_canonical_contrast_pair_meets_its_wcag_requirement() {
    let tokens = TokenSet::embedded();
    let pairs = tokens.contrast_pairs().unwrap();
    assert!(pairs.len() >= 30);
    for pair in pairs {
        assert_contrast(
            pair.foreground,
            pair.background,
            pair.min_ratio,
            &format!(
                "{} / {}",
                pair.theme.as_deref().unwrap_or("shared"),
                pair.usage
            ),
        );
    }
}

#[test]
fn popup_contrast_pairs_and_actual_style_colors_meet_wcag() {
    for kind in ThemeKind::ALL {
        let mapping = ThemeMapping::embedded(kind).unwrap();
        let mut style = egui::Style::default();
        mapping.apply(&mut style, false);
        for pair in &mapping.contrast_pairs {
            assert_contrast(
                pair.foreground,
                pair.background,
                pair.min_ratio,
                &format!("{} / {}", kind.as_str(), pair.usage),
            );
        }

        let actual = [
            (
                "inactive control",
                color(style.visuals.widgets.inactive.fg_stroke.color),
                color(style.visuals.widgets.inactive.bg_fill),
                if kind == ThemeKind::HighContrast {
                    7.0
                } else {
                    4.5
                },
            ),
            (
                "hovered control",
                color(style.visuals.widgets.hovered.fg_stroke.color),
                color(style.visuals.widgets.hovered.bg_fill),
                if kind == ThemeKind::HighContrast {
                    7.0
                } else {
                    4.5
                },
            ),
            (
                "active control",
                color(style.visuals.widgets.active.fg_stroke.color),
                color(style.visuals.widgets.active.bg_fill),
                if kind == ThemeKind::HighContrast {
                    7.0
                } else {
                    4.5
                },
            ),
            (
                "selection",
                color(style.visuals.selection.stroke.color),
                color(style.visuals.selection.bg_fill),
                if kind == ThemeKind::HighContrast {
                    7.0
                } else {
                    4.5
                },
            ),
            (
                "body on panel",
                color(style.visuals.widgets.noninteractive.fg_stroke.color),
                color(style.visuals.panel_fill),
                if kind == ThemeKind::HighContrast {
                    7.0
                } else {
                    4.5
                },
            ),
            (
                "muted on panel",
                color(style.visuals.weak_text_color.unwrap()),
                color(style.visuals.panel_fill),
                if kind == ThemeKind::HighContrast {
                    7.0
                } else {
                    4.5
                },
            ),
        ];
        for (usage, foreground, background, minimum) in actual {
            assert_contrast(
                foreground,
                background,
                minimum,
                &format!("{} / {usage}", kind.as_str()),
            );
        }

        let focus = color(style.visuals.widgets.hovered.bg_stroke.color);
        for (usage, background) in [
            ("panel", color(style.visuals.panel_fill)),
            ("window", color(style.visuals.window_fill)),
            ("raised", color(style.visuals.faint_bg_color)),
            (
                "active control",
                color(style.visuals.widgets.active.bg_fill),
            ),
            ("selection", color(style.visuals.selection.bg_fill)),
        ] {
            assert_contrast(
                focus,
                background,
                if kind == ThemeKind::HighContrast {
                    7.0
                } else {
                    3.0
                },
                &format!("{} / focus on {usage}", kind.as_str()),
            );
        }
    }
}

#[test]
fn system_theme_and_manual_override_resolve_deterministically() {
    assert_eq!(
        PopupThemePreference::default(),
        PopupThemePreference::System
    );
    assert_eq!(PopupThemePreference::System.resolve(None), ThemeKind::Light);
    assert_eq!(
        PopupThemePreference::System.resolve(Some(Theme::Light)),
        ThemeKind::Light
    );
    assert_eq!(
        PopupThemePreference::System.resolve(Some(Theme::Dark)),
        ThemeKind::Dark
    );
    assert_eq!(
        PopupThemePreference::Light.resolve(Some(Theme::Dark)),
        ThemeKind::Light
    );
    assert_eq!(
        PopupThemePreference::Dark.resolve(Some(Theme::Light)),
        ThemeKind::Dark
    );
    assert_eq!(
        PopupThemePreference::HighContrast.resolve(None),
        ThemeKind::HighContrast
    );
}

#[test]
fn reduced_motion_zeroes_animation_and_disables_spinners() {
    let mapping = ThemeMapping::embedded(ThemeKind::Dark).unwrap();
    let mut normal = egui::Style::default();
    mapping.apply(&mut normal, false);
    assert_eq!(normal.animation_time, mapping.motion.normal_ms / 1000.0);
    assert_eq!(
        normal.scroll_animation.duration.min,
        mapping.motion.fast_ms / 1000.0
    );
    assert_eq!(
        normal.scroll_animation.duration.max,
        mapping.motion.slow_ms / 1000.0
    );
    assert!(normal.visuals.image_loading_spinners);

    let mut reduced = egui::Style::default();
    mapping.apply(&mut reduced, true);
    assert_eq!(reduced.animation_time, 0.0);
    assert_eq!(reduced.scroll_animation.duration.min, 0.0);
    assert_eq!(reduced.scroll_animation.duration.max, 0.0);
    assert!(!reduced.visuals.image_loading_spinners);

    assert!(!reduced_motion_from_system(None, None));
    assert!(!reduced_motion_from_system(Some(true), Some(true)));
    assert!(reduced_motion_from_system(Some(false), None));
    assert!(reduced_motion_from_system(None, Some(false)));
    assert!(reduced_motion_from_system(Some(true), Some(false)));
}

#[test]
fn popup_is_readable_at_100_150_and_200_percent_without_duplicate_font_scaling() {
    for kind in ThemeKind::ALL {
        let mapping = ThemeMapping::embedded(kind).unwrap();
        for scale in [1.0, 1.5, 2.0] {
            let metrics = DisplayMetrics::new(scale).unwrap();
            let window = metrics.fit_size(
                (700.0, 640.0),
                (480.0, 320.0),
                (1920.0 * scale, 1080.0 * scale),
            );
            assert_eq!(window, (700.0, 640.0));
            let report = metrics.readability(&mapping, window);
            assert!(report.is_readable(), "{} at {scale}", kind.as_str());
            assert_eq!(report.body_text_px, 16.0 * scale);
            assert_eq!(report.button_text_px, 16.0 * scale);
            assert_eq!(report.focus_ring_px, mapping.focus_width() * scale);
            assert_eq!(report.interact_size_px, 32.0 * scale);
        }
    }
}

#[test]
fn window_fitting_uses_physical_work_area_and_preserves_logical_minimums() {
    for scale in [1.0, 1.5, 2.0] {
        let metrics = DisplayMetrics::new(scale).unwrap();
        let fitted = metrics.fit_size(
            (700.0, 640.0),
            (480.0, 320.0),
            (600.0 * scale, 500.0 * scale),
        );
        assert_eq!(fitted, (540.0, 425.0));
        assert!(fitted.0 >= 480.0 && fitted.1 >= 320.0);

        let tiny = metrics.fit_size(
            (700.0, 640.0),
            (480.0, 320.0),
            (300.0 * scale, 250.0 * scale),
        );
        assert_eq!(tiny, (270.0, 212.5));
    }
    assert!(matches!(
        DisplayMetrics::new(0.0),
        Err(TokenError::InvalidValue(_))
    ));
    assert!(matches!(
        DisplayMetrics::new(f32::NAN),
        Err(TokenError::InvalidValue(_))
    ));
}

#[test]
fn invalid_token_references_and_colors_are_rejected() {
    assert!(matches!(
        TokenSet::from_json("not json"),
        Err(TokenError::Parse(_))
    ));
    let tokens = TokenSet::from_json(
        r##"{"color":{"value":"#FFFFFF"},"alias":{"value":"{color}"},"bad":{"value":"red"},"cycleA":{"value":"{cycleB}"},"cycleB":{"value":"{cycleA}"}}"##,
    )
    .unwrap();
    assert_eq!(
        tokens.color_at("alias").unwrap(),
        Rgb::from_hex("#FFFFFF").unwrap()
    );
    assert!(matches!(
        tokens.color_at("bad"),
        Err(TokenError::InvalidColor(_))
    ));
    assert!(matches!(
        tokens.resolve_str("{cycleA}"),
        Err(TokenError::InvalidReference(_))
    ));
    assert!(matches!(
        tokens.color_at("missing"),
        Err(TokenError::MissingPointer(_))
    ));
}
