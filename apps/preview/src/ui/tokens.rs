use eframe::egui::style::WidgetVisuals;
use eframe::egui::{self, Color32, FontFamily, FontId, Stroke, TextStyle};
use serde_json::Value;

pub const CANONICAL_TOKENS: &str = include_str!("../../design-tokens.json");
pub const TOKEN_SOURCE_COMMIT: &str = "af1105cef96996c75ed9f2e6cdee05fbd063550f";
pub const TOKEN_SHA256: &str = "5c510a57f051a670a9eacaa64087fbf5397f18e25d6b8bf4898ce0a20afd2a36";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeChoice {
    System,
    Light,
    Dark,
    HighContrast,
}

impl ThemeChoice {
    pub const ALL: [Self; 4] = [Self::System, Self::Light, Self::Dark, Self::HighContrast];

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
            Self::HighContrast => "High contrast",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedTheme {
    Light,
    Dark,
    HighContrast,
}

impl ResolvedTheme {
    fn name(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::HighContrast => "high-contrast",
        }
    }

    fn dark_mode(self) -> bool {
        self != Self::Light
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemeColors {
    pub background: Color32,
    pub surface: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_strong: Color32,
    pub accent_text: Color32,
    pub focus_ring: Color32,
    pub border: Color32,
}

pub struct TokenSet {
    root: Value,
}

impl TokenSet {
    pub fn embedded() -> Result<Self, String> {
        let root = serde_json::from_str(CANONICAL_TOKENS).map_err(|error| error.to_string())?;
        Ok(Self { root })
    }

    pub fn colors(&self, theme: ResolvedTheme) -> Result<ThemeColors, String> {
        let name = theme.name();
        Ok(ThemeColors {
            background: self.color(&format!("themes.{name}.colors.background"))?,
            surface: self.color(&format!("themes.{name}.colors.surface"))?,
            text: self.color(&format!("themes.{name}.colors.text"))?,
            text_muted: self.color(&format!("themes.{name}.colors.textMuted"))?,
            accent: self.color(&format!("themes.{name}.colors.accent"))?,
            accent_strong: self
                .optional_color(&format!("themes.{name}.colors.accentStrong"))?
                .unwrap_or(self.color(&format!("themes.{name}.colors.accent"))?),
            accent_text: self.color(&format!("themes.{name}.colors.accentText"))?,
            focus_ring: self.color(&format!("themes.{name}.colors.focusRing"))?,
            border: self.color(&format!("themes.{name}.colors.border"))?,
        })
    }

    pub fn pixels(&self, pointer: &str) -> Result<f32, String> {
        let value = self.resolve(pointer)?;
        value
            .strip_suffix("px")
            .ok_or_else(|| format!("token {pointer} is not a px value"))?
            .parse::<f32>()
            .map_err(|error| format!("token {pointer}: {error}"))
    }

    pub fn line_height(&self) -> Result<f32, String> {
        self.root
            .pointer("/typography/lineHeight/normal")
            .and_then(Value::as_f64)
            .map(|value| value as f32)
            .ok_or_else(|| "typography.lineHeight.normal is missing".to_string())
    }

    fn optional_color(&self, pointer: &str) -> Result<Option<Color32>, String> {
        if self.value_at(pointer).is_none() {
            return Ok(None);
        }
        self.color(pointer).map(Some)
    }

    fn color(&self, pointer: &str) -> Result<Color32, String> {
        let hex = self.resolve(pointer)?;
        let digits = hex
            .strip_prefix('#')
            .ok_or_else(|| format!("token {pointer} is not a hex color"))?;
        if digits.len() != 6 {
            return Err(format!("token {pointer} is not a six-digit hex color"));
        }
        let channel = |range| {
            u8::from_str_radix(&digits[range], 16)
                .map_err(|error| format!("token {pointer}: {error}"))
        };
        Ok(Color32::from_rgb(
            channel(0..2)?,
            channel(2..4)?,
            channel(4..6)?,
        ))
    }

    fn resolve(&self, pointer: &str) -> Result<String, String> {
        let mut value = format!("{{{pointer}}}");
        for _ in 0..16 {
            let Some(inner) = value.strip_prefix('{').and_then(|v| v.strip_suffix('}')) else {
                return Ok(value);
            };
            let node = self
                .value_at(inner)
                .ok_or_else(|| format!("token pointer not found: {inner}"))?;
            value = match node {
                Value::String(next) => next.clone(),
                Value::Object(object) => object
                    .get("value")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("token reference is invalid: {value}"))?
                    .to_string(),
                _ => return Err(format!("token reference is invalid: {value}")),
            };
        }
        Err(format!("token reference cycle at {pointer}"))
    }

    fn value_at(&self, pointer: &str) -> Option<&Value> {
        let mut node = &self.root;
        for segment in pointer.split('.') {
            node = node.get(segment)?;
        }
        Some(node)
    }
}

pub fn apply_theme(
    ctx: &egui::Context,
    tokens: &TokenSet,
    choice: ThemeChoice,
) -> Result<ResolvedTheme, String> {
    let resolved = match choice {
        ThemeChoice::System => match ctx.system_theme() {
            Some(egui::Theme::Dark) => ResolvedTheme::Dark,
            _ => ResolvedTheme::Light,
        },
        ThemeChoice::Light => ResolvedTheme::Light,
        ThemeChoice::Dark => ResolvedTheme::Dark,
        ThemeChoice::HighContrast => ResolvedTheme::HighContrast,
    };
    ctx.set_theme(match choice {
        ThemeChoice::System => egui::ThemePreference::System,
        ThemeChoice::Light => egui::ThemePreference::Light,
        ThemeChoice::Dark | ThemeChoice::HighContrast => egui::ThemePreference::Dark,
    });
    let colors = tokens.colors(resolved)?;
    let body = tokens.pixels("typography.fontSize.md")?;
    let small = tokens.pixels("typography.fontSize.xs")?;
    let heading = tokens.pixels("typography.fontSize.lg")?;
    let mono = tokens.pixels("typography.fontSize.sm")?;
    let gap = tokens.pixels("spacing.scale.2")?;
    let margin = tokens.pixels("spacing.scale.4")?;
    let radius = tokens.pixels("radii.sm")? as u8;
    let _line_height = tokens.line_height()?;

    let mut style = egui::Style {
        animation_time: 0.0,
        ..Default::default()
    };
    style.spacing.item_spacing = egui::vec2(gap, gap);
    style.spacing.button_padding = egui::vec2(gap, gap / 2.0);
    style.spacing.window_margin = egui::Margin::same(margin as i8);
    style.spacing.menu_margin = egui::Margin::same(margin as i8);
    style.spacing.interact_size = egui::vec2(44.0, 32.0);
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(body, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(body, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(heading, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(small, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(mono, FontFamily::Monospace),
    );

    let visuals = &mut style.visuals;
    visuals.dark_mode = resolved.dark_mode();
    visuals.override_text_color = Some(colors.text);
    visuals.weak_text_color = Some(colors.text_muted);
    visuals.panel_fill = colors.background;
    visuals.window_fill = colors.surface;
    visuals.extreme_bg_color = colors.surface;
    visuals.faint_bg_color = colors.surface;
    visuals.code_bg_color = colors.surface;
    visuals.text_edit_bg_color = Some(colors.surface);
    visuals.hyperlink_color = colors.accent;
    visuals.warn_fg_color = colors.accent;
    visuals.error_fg_color = colors.accent;
    visuals.window_corner_radius = egui::CornerRadius::same(radius);
    visuals.window_shadow = egui::Shadow::NONE;
    visuals.selection.bg_fill = colors.accent;
    visuals.selection.stroke = Stroke::new(1.0, colors.accent_text);
    visuals.widgets.noninteractive = WidgetVisuals {
        bg_fill: colors.background,
        weak_bg_fill: colors.background,
        bg_stroke: Stroke::new(1.0, colors.border),
        fg_stroke: Stroke::new(1.0, colors.text),
        corner_radius: egui::CornerRadius::same(radius),
        expansion: 0.0,
    };
    let button = WidgetVisuals {
        bg_fill: colors.surface,
        weak_bg_fill: colors.surface,
        bg_stroke: Stroke::new(1.0, colors.border),
        fg_stroke: Stroke::new(1.0, colors.text),
        corner_radius: egui::CornerRadius::same(radius),
        expansion: 1.0,
    };
    visuals.widgets.inactive = button;
    visuals.widgets.open = button;
    visuals.widgets.hovered = WidgetVisuals {
        bg_fill: colors.accent_strong,
        fg_stroke: Stroke::new(1.0, colors.accent_text),
        bg_stroke: Stroke::new(2.0, colors.focus_ring),
        ..button
    };
    visuals.widgets.active = WidgetVisuals {
        bg_fill: colors.accent_strong,
        fg_stroke: Stroke::new(1.0, colors.accent_text),
        bg_stroke: Stroke::new(2.0, colors.focus_ring),
        ..button
    };
    ctx.set_global_style(style);
    Ok(resolved)
}

#[cfg(test)]
fn luminance(color: Color32) -> f64 {
    let channel = |value: u8| {
        let value = f64::from(value) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
}

#[cfg(test)]
fn contrast(left: Color32, right: Color32) -> f64 {
    let left = luminance(left);
    let right = luminance(right);
    (left.max(right) + 0.05) / (left.min(right) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn snapshot_matches_the_reviewed_pr18_commit() {
        assert_eq!(
            format!("{:x}", Sha256::digest(CANONICAL_TOKENS.as_bytes())),
            TOKEN_SHA256
        );
        assert_eq!(TOKEN_SOURCE_COMMIT.len(), 40);
    }

    #[test]
    fn every_theme_meets_its_declared_contrast_minimum() {
        let tokens = TokenSet::embedded().unwrap();
        for (theme, minimum) in [
            (ResolvedTheme::Light, 4.5),
            (ResolvedTheme::Dark, 4.5),
            (ResolvedTheme::HighContrast, 7.0),
        ] {
            let colors = tokens.colors(theme).unwrap();
            for (foreground, background) in [
                (colors.text, colors.background),
                (colors.text, colors.surface),
                (colors.text_muted, colors.background),
                (colors.accent, colors.background),
                (colors.accent_text, colors.accent_strong),
            ] {
                assert!(contrast(foreground, background) >= minimum, "{theme:?}");
            }
            let focus_minimum = if theme == ResolvedTheme::HighContrast {
                7.0
            } else {
                3.0
            };
            assert!(contrast(colors.focus_ring, colors.background) >= focus_minimum);
        }
    }

    #[test]
    fn egui_uses_token_colors_spacing_and_type() {
        let tokens = TokenSet::embedded().unwrap();
        let ctx = egui::Context::default();
        let resolved = apply_theme(&ctx, &tokens, ThemeChoice::HighContrast).unwrap();
        assert_eq!(resolved, ResolvedTheme::HighContrast);
        let style = ctx.global_style();
        assert_eq!(style.visuals.panel_fill, Color32::BLACK);
        assert_eq!(style.spacing.item_spacing, egui::vec2(8.0, 8.0));
        assert_eq!(style.text_styles[&TextStyle::Body].size, 16.0);
        assert_eq!(style.animation_time, 0.0);
    }
}
