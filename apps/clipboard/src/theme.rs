use egui::style::{ScrollStyle, WidgetVisuals};
use egui::{
    Color32, CornerRadius, FontFamily, FontId, Margin, Rangef, Shadow, Stroke, Style, TextStyle,
    Theme, Vec2,
};
use serde_json::Value;
use std::error::Error;
use std::fmt::{Display, Formatter};
use std::sync::OnceLock;

pub const CANONICAL_JSON: &str = include_str!("../tokens/design-tokens.json");
pub const TOKEN_SOURCE_PR: u16 = 18;
pub const TOKEN_SOURCE_COMMIT: &str = "af1105cef96996c75ed9f2e6cdee05fbd063550f";
pub const TOKEN_SOURCE_BLOB_SHA: &str = "74f4cf38ce3eecea4aa35f3961a4a1ddc6debc82";
pub const TOKEN_SOURCE_SHA256: &str =
    "5c510a57f051a670a9eacaa64087fbf5397f18e25d6b8bf4898ce0a20afd2a36";
const MAX_RESOLUTION_DEPTH: usize = 16;

#[derive(Debug)]
pub enum TokenError {
    Parse(serde_json::Error),
    MissingPointer(String),
    InvalidReference(String),
    InvalidColor(String),
    InvalidValue(String),
}

impl Display for TokenError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Parse(error) => write!(formatter, "invalid token JSON: {error}"),
            Self::MissingPointer(pointer) => {
                write!(formatter, "token pointer not found: {pointer}")
            }
            Self::InvalidReference(reference) => {
                write!(formatter, "invalid token reference: {reference}")
            }
            Self::InvalidColor(color) => write!(formatter, "invalid token color: {color}"),
            Self::InvalidValue(value) => write!(formatter, "invalid token value: {value}"),
        }
    }
}

impl Error for TokenError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Parse(source) => Some(source),
            _ => None,
        }
    }
}

impl From<serde_json::Error> for TokenError {
    fn from(error: serde_json::Error) -> Self {
        Self::Parse(error)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub fn from_hex(value: &str) -> Result<Self, TokenError> {
        let trimmed = value.trim();
        let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
        if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(TokenError::InvalidColor(value.to_string()));
        }
        let channel = |index: usize| {
            u8::from_str_radix(&hex[index..index + 2], 16)
                .map_err(|_| TokenError::InvalidColor(value.to_string()))
        };
        Ok(Self {
            r: channel(0)?,
            g: channel(2)?,
            b: channel(4)?,
        })
    }

    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    pub fn to_color32(self) -> Color32 {
        Color32::from_rgb(self.r, self.g, self.b)
    }

    pub fn relative_luminance(self) -> f64 {
        fn channel(value: u8) -> f64 {
            let value = f64::from(value) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * channel(self.r) + 0.7152 * channel(self.g) + 0.0722 * channel(self.b)
    }

    pub fn contrast_ratio(self, other: Self) -> f64 {
        let first = self.relative_luminance();
        let second = other.relative_luminance();
        let (higher, lower) = if first >= second {
            (first, second)
        } else {
            (second, first)
        };
        (higher + 0.05) / (lower + 0.05)
    }
}

#[derive(Debug, Clone)]
pub struct ContrastPair {
    pub theme: Option<String>,
    pub usage: String,
    pub foreground: Rgb,
    pub background: Rgb,
    pub min_ratio: f64,
}

#[derive(Debug)]
pub struct TokenSet {
    root: Value,
}

impl TokenSet {
    pub fn from_json(json: &str) -> Result<Self, TokenError> {
        Ok(Self {
            root: serde_json::from_str(json)?,
        })
    }

    pub fn embedded() -> &'static Self {
        static TOKENS: OnceLock<TokenSet> = OnceLock::new();
        TOKENS.get_or_init(|| {
            Self::from_json(CANONICAL_JSON).expect("canonical design tokens must be valid")
        })
    }

    pub fn root(&self) -> &Value {
        &self.root
    }

    pub fn version(&self) -> Result<&str, TokenError> {
        self.root
            .get("version")
            .and_then(Value::as_str)
            .ok_or_else(|| TokenError::MissingPointer("version".to_string()))
    }

    pub fn theme_names(&self) -> Vec<&str> {
        self.root
            .get("themes")
            .and_then(Value::as_object)
            .map(|themes| themes.keys().map(String::as_str).collect())
            .unwrap_or_default()
    }

    pub fn resolve_str(&self, value: &str) -> Result<String, TokenError> {
        self.resolve_str_depth(value, 0)
    }

    fn resolve_str_depth(&self, value: &str, depth: usize) -> Result<String, TokenError> {
        if depth > MAX_RESOLUTION_DEPTH {
            return Err(TokenError::InvalidReference(value.to_string()));
        }
        let Some(pointer) = value
            .strip_prefix('{')
            .and_then(|rest| rest.strip_suffix('}'))
        else {
            return Ok(value.to_string());
        };
        match self.pointer(pointer)? {
            Value::String(next) => self.resolve_str_depth(next, depth + 1),
            Value::Object(object) => match object.get("value") {
                Some(Value::String(next)) => self.resolve_str_depth(next, depth + 1),
                _ => Err(TokenError::InvalidReference(value.to_string())),
            },
            _ => Err(TokenError::InvalidReference(value.to_string())),
        }
    }

    fn pointer(&self, pointer: &str) -> Result<&Value, TokenError> {
        let mut node = &self.root;
        for segment in pointer.split('.') {
            node = node
                .get(segment)
                .ok_or_else(|| TokenError::MissingPointer(pointer.to_string()))?;
        }
        Ok(node)
    }

    pub fn string_at(&self, pointer: &str) -> Result<String, TokenError> {
        let value = self.pointer(pointer)?;
        match value {
            Value::String(value) => self.resolve_str(value),
            Value::Object(object) => match object.get("value") {
                Some(Value::String(value)) => self.resolve_str(value),
                _ => Err(TokenError::InvalidReference(pointer.to_string())),
            },
            _ => Err(TokenError::InvalidReference(pointer.to_string())),
        }
    }

    pub fn color_at(&self, pointer: &str) -> Result<Rgb, TokenError> {
        let value = if pointer.starts_with('{') {
            self.resolve_str(pointer)?
        } else {
            self.string_at(pointer)?
        };
        Rgb::from_hex(&value)
    }

    pub fn pixels_at(&self, pointer: &str) -> Result<f32, TokenError> {
        let value = self.string_at(pointer)?;
        let number = value
            .strip_suffix("px")
            .ok_or_else(|| TokenError::InvalidValue(value.clone()))?;
        let number = number
            .parse::<f32>()
            .map_err(|_| TokenError::InvalidValue(value.clone()))?;
        if !number.is_finite() || number < 0.0 {
            return Err(TokenError::InvalidValue(value));
        }
        Ok(number)
    }

    pub fn milliseconds_at(&self, pointer: &str) -> Result<f32, TokenError> {
        let value = self.string_at(pointer)?;
        let number = value
            .strip_suffix("ms")
            .ok_or_else(|| TokenError::InvalidValue(value.clone()))?;
        let number = number
            .parse::<f32>()
            .map_err(|_| TokenError::InvalidValue(value.clone()))?;
        if !number.is_finite() || number < 0.0 {
            return Err(TokenError::InvalidValue(value));
        }
        Ok(number)
    }

    pub fn number_at(&self, pointer: &str) -> Result<f64, TokenError> {
        self.pointer(pointer)?
            .as_f64()
            .ok_or_else(|| TokenError::InvalidValue(pointer.to_string()))
    }

    pub fn contrast_pairs(&self) -> Result<Vec<ContrastPair>, TokenError> {
        let mut pairs = Vec::new();
        if let Some(declared) = self.root.get("contrastPairs").and_then(Value::as_array) {
            for pair in declared {
                pairs.push(self.parse_pair(pair, None)?);
            }
        }
        if let Some(themes) = self.root.get("themes").and_then(Value::as_object) {
            for (theme, body) in themes {
                if let Some(declared) = body.get("contrastPairs").and_then(Value::as_array) {
                    for pair in declared {
                        pairs.push(self.parse_pair(pair, Some(theme.clone()))?);
                    }
                }
            }
        }
        Ok(pairs)
    }

    fn parse_pair(&self, pair: &Value, theme: Option<String>) -> Result<ContrastPair, TokenError> {
        let foreground = pair
            .get("foreground")
            .and_then(Value::as_str)
            .ok_or_else(|| TokenError::InvalidValue(pair.to_string()))?;
        let background = pair
            .get("background")
            .and_then(Value::as_str)
            .ok_or_else(|| TokenError::InvalidValue(pair.to_string()))?;
        let min_ratio = pair
            .get("minRatio")
            .and_then(Value::as_f64)
            .ok_or_else(|| TokenError::InvalidValue(pair.to_string()))?;
        let usage = pair
            .get("usage")
            .and_then(Value::as_str)
            .unwrap_or("unspecified")
            .to_string();
        Ok(ContrastPair {
            theme,
            usage,
            foreground: self.color_at(foreground)?,
            background: self.color_at(background)?,
            min_ratio,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeKind {
    Light,
    Dark,
    HighContrast,
}

impl ThemeKind {
    pub const ALL: [Self; 3] = [Self::Light, Self::Dark, Self::HighContrast];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::HighContrast => "high-contrast",
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum PopupThemePreference {
    #[default]
    System,
    Light,
    Dark,
    HighContrast,
}

impl PopupThemePreference {
    pub fn resolve(self, system: Option<Theme>) -> ThemeKind {
        match self {
            Self::System => match system.unwrap_or(Theme::Light) {
                Theme::Light => ThemeKind::Light,
                Theme::Dark => ThemeKind::Dark,
            },
            Self::Light => ThemeKind::Light,
            Self::Dark => ThemeKind::Dark,
            Self::HighContrast => ThemeKind::HighContrast,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
            Self::HighContrast => "High contrast",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ThemeColors {
    pub background: Rgb,
    pub surface: Rgb,
    pub surface_raised: Rgb,
    pub text: Rgb,
    pub text_muted: Rgb,
    pub accent: Rgb,
    pub accent_strong: Rgb,
    pub accent_text: Rgb,
    pub focus_ring: Rgb,
    pub border: Rgb,
}

#[derive(Debug, Clone)]
pub struct SpacingTokens {
    pub base: f32,
    pub item: f32,
    pub window: f32,
    pub button_x: f32,
    pub button_y: f32,
    pub interact: f32,
    pub indent: f32,
    pub control: f32,
    pub container: f32,
}

#[derive(Debug, Clone)]
pub struct RadiiTokens {
    pub none: f32,
    pub sm: f32,
    pub md: f32,
    pub lg: f32,
    pub full: f32,
}

#[derive(Debug, Clone)]
pub struct TypographyTokens {
    pub xs: f32,
    pub sm: f32,
    pub md: f32,
    pub lg: f32,
    pub xl: f32,
    pub xxl: f32,
    pub line_tight: f32,
    pub line_normal: f32,
    pub line_relaxed: f32,
}

#[derive(Debug, Clone)]
pub struct MotionTokens {
    pub fast_ms: f32,
    pub normal_ms: f32,
    pub slow_ms: f32,
    pub reduced_fast_ms: f32,
    pub reduced_normal_ms: f32,
    pub reduced_slow_ms: f32,
}

impl MotionTokens {
    pub fn animation_seconds(&self, reduced: bool) -> f32 {
        if reduced {
            self.reduced_normal_ms / 1000.0
        } else {
            self.normal_ms / 1000.0
        }
    }

    pub fn scroll_range(&self, reduced: bool) -> Rangef {
        if reduced {
            Rangef::new(self.reduced_fast_ms / 1000.0, self.reduced_slow_ms / 1000.0)
        } else {
            Rangef::new(self.fast_ms / 1000.0, self.slow_ms / 1000.0)
        }
    }
}

#[derive(Debug, Clone)]
pub struct ThemeMapping {
    pub kind: ThemeKind,
    pub colors: ThemeColors,
    pub spacing: SpacingTokens,
    pub radii: RadiiTokens,
    pub typography: TypographyTokens,
    pub motion: MotionTokens,
    pub contrast_pairs: Vec<ContrastPair>,
}

impl ThemeMapping {
    pub fn embedded(kind: ThemeKind) -> Result<Self, TokenError> {
        Self::from_tokens(TokenSet::embedded(), kind)
    }

    pub fn from_tokens(tokens: &TokenSet, kind: ThemeKind) -> Result<Self, TokenError> {
        let theme = kind.as_str();
        let color = |role: &str| tokens.color_at(&format!("themes.{theme}.colors.{role}"));
        let optional_color = |role: &str, fallback: Rgb| {
            if tokens
                .pointer(&format!("themes.{theme}.colors.{role}"))
                .is_ok()
            {
                color(role)
            } else {
                Ok(fallback)
            }
        };
        let background = color("background")?;
        let surface = color("surface")?;
        let accent = color("accent")?;
        let colors = ThemeColors {
            background,
            surface,
            surface_raised: optional_color("surfaceRaised", surface)?,
            text: color("text")?,
            text_muted: color("textMuted")?,
            accent,
            accent_strong: optional_color("accentStrong", accent)?,
            accent_text: color("accentText")?,
            focus_ring: color("focusRing")?,
            border: color("border")?,
        };
        let spacing = SpacingTokens {
            base: tokens.pixels_at("spacing.base")?,
            item: tokens.pixels_at("spacing.scale.2")?,
            window: tokens.pixels_at("spacing.scale.4")?,
            button_x: tokens.pixels_at("spacing.scale.3")?,
            button_y: tokens.pixels_at("spacing.scale.2")?,
            interact: tokens.pixels_at("spacing.scale.8")?,
            indent: tokens.pixels_at("spacing.scale.4")?,
            control: tokens.pixels_at("spacing.scale.4")?,
            container: tokens.pixels_at("spacing.scale.16")?,
        };
        let radii = RadiiTokens {
            none: tokens.pixels_at("radii.none")?,
            sm: tokens.pixels_at("radii.sm")?,
            md: tokens.pixels_at("radii.md")?,
            lg: tokens.pixels_at("radii.lg")?,
            full: tokens.pixels_at("radii.full")?,
        };
        let typography = TypographyTokens {
            xs: tokens.pixels_at("typography.fontSize.xs")?,
            sm: tokens.pixels_at("typography.fontSize.sm")?,
            md: tokens.pixels_at("typography.fontSize.md")?,
            lg: tokens.pixels_at("typography.fontSize.lg")?,
            xl: tokens.pixels_at("typography.fontSize.xl")?,
            xxl: tokens.pixels_at("typography.fontSize.2xl")?,
            line_tight: tokens.number_at("typography.lineHeight.tight")? as f32,
            line_normal: tokens.number_at("typography.lineHeight.normal")? as f32,
            line_relaxed: tokens.number_at("typography.lineHeight.relaxed")? as f32,
        };
        let motion = MotionTokens {
            fast_ms: tokens.milliseconds_at("motion.duration.fast")?,
            normal_ms: tokens.milliseconds_at("motion.duration.normal")?,
            slow_ms: tokens.milliseconds_at("motion.duration.slow")?,
            reduced_fast_ms: tokens.milliseconds_at("motion.reducedMotion.duration.fast")?,
            reduced_normal_ms: tokens.milliseconds_at("motion.reducedMotion.duration.normal")?,
            reduced_slow_ms: tokens.milliseconds_at("motion.reducedMotion.duration.slow")?,
        };
        let declared = tokens.contrast_pairs()?;
        let normal_minimum = if kind == ThemeKind::HighContrast {
            7.0
        } else {
            4.5
        };
        let focus_minimum = if kind == ThemeKind::HighContrast {
            7.0
        } else {
            3.0
        };
        let mut contrast_pairs = Vec::new();
        for (usage, foreground, background, default_minimum) in [
            ("body text", colors.text, colors.background, normal_minimum),
            (
                "body text on surface",
                colors.text,
                colors.surface,
                normal_minimum,
            ),
            (
                "body text on raised surface",
                colors.text,
                colors.surface_raised,
                normal_minimum,
            ),
            (
                "muted text",
                colors.text_muted,
                colors.background,
                normal_minimum,
            ),
            (
                "muted text on surface",
                colors.text_muted,
                colors.surface,
                normal_minimum,
            ),
            (
                "muted text on raised surface",
                colors.text_muted,
                colors.surface_raised,
                normal_minimum,
            ),
            (
                "accent text",
                colors.accent,
                colors.background,
                normal_minimum,
            ),
            (
                "selection text",
                colors.accent,
                colors.surface_raised,
                normal_minimum,
            ),
            (
                "focus ring",
                colors.focus_ring,
                colors.background,
                focus_minimum,
            ),
            (
                "focus ring on surface",
                colors.focus_ring,
                colors.surface,
                focus_minimum,
            ),
            (
                "focus ring on raised surface",
                colors.focus_ring,
                colors.surface_raised,
                focus_minimum,
            ),
        ] {
            let min_ratio = declared_minimum(&declared, theme, foreground, background)
                .unwrap_or(default_minimum);
            contrast_pairs.push(ContrastPair {
                theme: Some(theme.to_string()),
                usage: usage.to_string(),
                foreground,
                background,
                min_ratio,
            });
        }
        Ok(Self {
            kind,
            colors,
            spacing,
            radii,
            typography,
            motion,
            contrast_pairs,
        })
    }

    pub fn focus_width(&self) -> f32 {
        if self.kind == ThemeKind::HighContrast {
            3.0
        } else {
            2.0
        }
    }

    pub fn apply(&self, style: &mut Style, reduced_motion: bool) {
        let colors = &self.colors;
        let spacing = &self.spacing;
        let radii = &self.radii;
        let typography = &self.typography;
        style.visuals.dark_mode = self.kind != ThemeKind::Light;
        style.visuals.panel_fill = colors.background.to_color32();
        style.visuals.window_fill = colors.surface.to_color32();
        style.visuals.extreme_bg_color = colors.background.to_color32();
        style.visuals.faint_bg_color = colors.surface_raised.to_color32();
        style.visuals.code_bg_color = colors.surface_raised.to_color32();
        style.visuals.text_edit_bg_color = Some(colors.surface.to_color32());
        style.visuals.weak_text_color = Some(colors.text_muted.to_color32());
        style.visuals.hyperlink_color = colors.accent.to_color32();
        style.visuals.warn_fg_color = colors.accent.to_color32();
        style.visuals.error_fg_color = colors.text.to_color32();
        style.visuals.window_stroke = Stroke::new(1.0_f32, colors.border.to_color32());
        style.visuals.window_shadow = Shadow::NONE;
        style.visuals.popup_shadow = Shadow::NONE;
        style.visuals.window_corner_radius = CornerRadius::same(radius_u8(radii.lg));
        style.visuals.menu_corner_radius = CornerRadius::same(radius_u8(radii.md));
        style.visuals.window_highlight_topmost = false;
        style.visuals.button_frame = true;
        style.visuals.striped = false;
        style.visuals.image_loading_spinners = !reduced_motion;
        style.visuals.clip_rect_margin = self.focus_width() + 2.0;
        style.visuals.resize_corner_size = spacing.control;

        apply_widget(
            &mut style.visuals.widgets.noninteractive,
            colors.surface,
            colors.text,
            colors.border,
            1.0,
            radii.md,
        );
        apply_widget(
            &mut style.visuals.widgets.inactive,
            colors.surface,
            colors.text,
            colors.border,
            1.0,
            radii.md,
        );
        apply_widget(
            &mut style.visuals.widgets.hovered,
            colors.surface_raised,
            colors.text,
            colors.focus_ring,
            self.focus_width(),
            radii.md,
        );
        apply_widget(
            &mut style.visuals.widgets.active,
            colors.surface_raised,
            colors.text,
            colors.focus_ring,
            self.focus_width(),
            radii.md,
        );
        apply_widget(
            &mut style.visuals.widgets.open,
            colors.surface_raised,
            colors.text,
            colors.focus_ring,
            self.focus_width(),
            radii.md,
        );
        style.visuals.selection.bg_fill = colors.surface_raised.to_color32();
        style.visuals.selection.stroke = Stroke::new(1.0_f32, colors.accent.to_color32());

        style.spacing.item_spacing = Vec2::splat(spacing.item);
        style.spacing.window_margin = Margin::same(spacing.window as i8);
        style.spacing.menu_margin = Margin::same(spacing.item as i8);
        style.spacing.button_padding = Vec2::new(spacing.button_x, spacing.button_y);
        style.spacing.interact_size =
            Vec2::splat(spacing.interact.max(typography.md * typography.line_normal));
        style.spacing.indent = spacing.indent;
        style.spacing.slider_width = spacing.container * 2.0;
        style.spacing.combo_width = spacing.container * 2.0;
        style.spacing.text_edit_width = spacing.container * 4.0;
        style.spacing.combo_height = spacing.container * 4.0;
        style.spacing.scroll = ScrollStyle::solid();
        style.spacing.scroll.bar_width = spacing.item;
        style.spacing.scroll.handle_min_length = spacing.window;
        style.spacing.scroll.bar_inner_margin = spacing.base;
        style.spacing.scroll.foreground_color = true;

        style.text_styles.insert(
            TextStyle::Small,
            FontId::new(typography.xs, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Body,
            FontId::new(typography.md, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Button,
            FontId::new(typography.md, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Heading,
            FontId::new(typography.xl, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Monospace,
            FontId::new(typography.sm, FontFamily::Monospace),
        );
        style.text_styles.insert(
            TextStyle::Name("PopupTitle".into()),
            FontId::new(typography.xxl, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Name("PopupSubtitle".into()),
            FontId::new(typography.lg, FontFamily::Proportional),
        );
        style.animation_time = self.motion.animation_seconds(reduced_motion);
        style.scroll_animation.duration = self.motion.scroll_range(reduced_motion);
    }
}

fn apply_widget(
    widget: &mut WidgetVisuals,
    background: Rgb,
    foreground: Rgb,
    stroke: Rgb,
    stroke_width: f32,
    radius: f32,
) {
    widget.bg_fill = background.to_color32();
    widget.weak_bg_fill = background.to_color32();
    widget.fg_stroke = Stroke::new(1.0_f32, foreground.to_color32());
    widget.bg_stroke = Stroke::new(stroke_width, stroke.to_color32());
    widget.corner_radius = CornerRadius::same(radius_u8(radius));
    widget.expansion = 0.0;
}

fn radius_u8(value: f32) -> u8 {
    value.clamp(0.0, 255.0) as u8
}

fn declared_minimum(
    pairs: &[ContrastPair],
    theme: &str,
    foreground: Rgb,
    background: Rgb,
) -> Option<f64> {
    pairs
        .iter()
        .filter(|pair| {
            pair.theme.as_deref() == Some(theme)
                && pair.foreground == foreground
                && pair.background == background
        })
        .map(|pair| pair.min_ratio)
        .reduce(f64::max)
}

#[derive(Debug, Clone, Copy)]
pub struct DisplayMetrics {
    pub scale: f32,
}

impl DisplayMetrics {
    pub fn new(scale: f32) -> Result<Self, TokenError> {
        if !scale.is_finite() || scale <= 0.0 {
            return Err(TokenError::InvalidValue(format!("DPI scale {scale}")));
        }
        Ok(Self { scale })
    }

    pub fn fit_size(
        self,
        preferred: (f32, f32),
        minimum: (f32, f32),
        work_area: (f32, f32),
    ) -> (f32, f32) {
        let maximum_width = (work_area.0 / self.scale * 0.90).max(1.0);
        let maximum_height = (work_area.1 / self.scale * 0.85).max(1.0);
        (
            fit_dimension(preferred.0, minimum.0, maximum_width),
            fit_dimension(preferred.1, minimum.1, maximum_height),
        )
    }

    pub fn readability(self, mapping: &ThemeMapping, window: (f32, f32)) -> ReadabilityReport {
        ReadabilityReport {
            body_text_px: mapping.typography.md * self.scale,
            button_text_px: mapping.typography.md * self.scale,
            focus_ring_px: mapping.focus_width() * self.scale,
            interact_size_px: mapping.spacing.interact * self.scale,
            window_width_px: window.0 * self.scale,
            window_height_px: window.1 * self.scale,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ReadabilityReport {
    pub body_text_px: f32,
    pub button_text_px: f32,
    pub focus_ring_px: f32,
    pub interact_size_px: f32,
    pub window_width_px: f32,
    pub window_height_px: f32,
}

impl ReadabilityReport {
    pub fn is_readable(self) -> bool {
        self.body_text_px >= 16.0
            && self.button_text_px >= 14.0
            && self.focus_ring_px >= 2.0
            && self.interact_size_px >= 32.0
            && self.window_width_px > 0.0
            && self.window_height_px > 0.0
    }
}

fn fit_dimension(preferred: f32, minimum: f32, maximum: f32) -> f32 {
    preferred.min(maximum).max(minimum.min(maximum))
}

pub fn reduced_motion_from_system(
    animation_enabled: Option<bool>,
    client_animation_enabled: Option<bool>,
) -> bool {
    animation_enabled == Some(false) || client_animation_enabled == Some(false)
}
