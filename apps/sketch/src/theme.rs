use design_tokens::{Rgb, TokenSet};
use settings::ResolvedTheme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SketchColors {
    pub background: Rgb,
    pub surface: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
    pub accent: Rgb,
    pub accent_text: Rgb,
    pub border: Rgb,
    pub focus: Rgb,
}

impl SketchColors {
    pub fn from_tokens(theme: ResolvedTheme) -> Self {
        let tokens = TokenSet::embedded();
        let name = theme.as_str();
        let color = |role| {
            tokens
                .theme_color(name, role)
                .unwrap_or_else(|error| panic!("missing Sketch theme token {name}.{role}: {error}"))
        };
        Self {
            background: color("background"),
            surface: color("surface"),
            text: color("text"),
            muted: color("textMuted"),
            accent: color("accent"),
            accent_text: color("accentText"),
            border: color("border"),
            focus: color("focusRing"),
        }
    }
}

impl Default for SketchColors {
    fn default() -> Self {
        Self::from_tokens(ResolvedTheme::Light)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_has_readable_solid_surface_colours() {
        for theme in [
            ResolvedTheme::Light,
            ResolvedTheme::Dark,
            ResolvedTheme::HighContrast,
        ] {
            let colours = SketchColors::from_tokens(theme);
            assert!(colours.text.contrast_ratio(&colours.background) >= 4.5);
            assert!(colours.text.contrast_ratio(&colours.surface) >= 4.5);
            assert!(colours.focus.contrast_ratio(&colours.background) >= 3.0);
        }
        assert_eq!(
            SketchColors::default().background,
            Rgb {
                r: 245,
                g: 245,
                b: 242
            }
        );
        assert_eq!(
            SketchColors::default().accent,
            Rgb {
                r: 24,
                g: 69,
                b: 245
            }
        );
    }
}
