//! Semantic colors for every surface, in light, dark and high contrast.
//! Solid fills only. Values come from the approved palette.
use crate::palette::{self, Accent};
use crate::win32::{mix, rgb};

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub dark: bool,
    pub high_contrast: bool,
    /// Window chrome: tab strip and sidebar.
    pub chrome: u32,
    /// Content card, menus, active tab.
    pub panel: u32,
    /// Inset fields (breadcrumb, search) and tracks.
    pub field: u32,
    pub hover: u32,
    pub selected: u32,
    pub text: u32,
    pub muted: u32,
    /// Text and icons drawn on `selected` or `hover`.
    pub on_selected: u32,
    pub muted_selected: u32,
    pub on_hover: u32,
    pub muted_hover: u32,
    pub border: u32,
    /// Decorative hairlines.
    pub line: u32,
    pub accent: u32,
    pub danger: u32,
}

const WHITE: u32 = 0x00ff_ffff;

impl Theme {
    pub fn new(dark: bool, accent: usize) -> Theme {
        let accent = Accent::ALL[accent % Accent::ALL.len()];
        if dark {
            let p = palette::dark().with_accent(accent);
            let panel = rgb(31, 32, 43);
            let accent = match accent {
                // Deep cobalt is too dark on the dark surface.
                Accent::Cobalt => mix(palette::dark().accent, WHITE, 0.2),
                Accent::Slate => mix(p.accent, WHITE, 0.35),
                _ => p.accent,
            };
            let selected = mix(panel, accent, 0.28);
            let hover = mix(panel, accent, 0.14);
            Theme {
                dark: true,
                high_contrast: false,
                chrome: rgb(20, 20, 27),
                panel,
                field: rgb(23, 23, 32),
                hover,
                selected,
                text: p.text,
                muted: p.text_muted,
                on_selected: WHITE,
                muted_selected: p.text,
                on_hover: p.text,
                muted_hover: mix(p.text_muted, WHITE, 0.15),
                border: rgb(70, 72, 94),
                line: rgb(48, 49, 64),
                accent,
                danger: mix(p.danger, WHITE, 0.2),
            }
        } else {
            let p = palette::light();
            // Pastel accents are too faint for strokes on white: darken them.
            let accent = match accent {
                Accent::Rose => mix(accent.accent_color(), palette::INK, 0.35),
                Accent::Periwinkle => mix(accent.accent_color(), palette::INK, 0.5),
                Accent::Slate => mix(accent.accent_color(), palette::INK, 0.25),
                Accent::Cobalt => accent.accent_color(),
            };
            let muted = mix(palette::SLATE, palette::INK, 0.3);
            Theme {
                dark: false,
                high_contrast: false,
                chrome: mix(palette::PAPER, palette::LAVENDER, 0.22),
                panel: WHITE,
                field: mix(palette::PAPER, palette::LAVENDER, 0.08),
                hover: mix(WHITE, palette::SKY, 0.42),
                selected: mix(WHITE, palette::SKY, 0.9),
                text: p.text,
                muted,
                on_selected: p.text,
                muted_selected: mix(muted, p.text, 0.35),
                on_hover: p.text,
                muted_hover: muted,
                border: mix(WHITE, palette::SLATE, 0.32),
                line: mix(WHITE, palette::SLATE, 0.16),
                accent,
                danger: p.danger,
            }
        }
    }

    /// High contrast from system colors: window, text, highlight,
    /// highlight text, disabled text, hot light.
    pub fn contrast(c: [u32; 6]) -> Theme {
        let [window, text, highlight, on_highlight, gray, hot] = c;
        Theme {
            dark: false,
            high_contrast: true,
            chrome: window,
            panel: window,
            field: window,
            hover: highlight,
            selected: highlight,
            text,
            muted: text,
            on_selected: on_highlight,
            muted_selected: on_highlight,
            on_hover: on_highlight,
            muted_hover: on_highlight,
            border: text,
            line: gray,
            accent: hot,
            danger: text,
        }
    }

    /// The built-in high-contrast black set, for offscreen renders and tests.
    pub fn contrast_black() -> Theme {
        let p = palette::high_contrast();
        Theme::contrast([0, WHITE, p.accent, 0, rgb(160, 160, 160), p.accent])
    }

    /// An icon hue per favourite kind, readable on chrome and panel.
    pub fn hue(&self, i: usize) -> u32 {
        const HUES: [(u32, u32); 6] = [
            (rgb(0x18, 0x45, 0xF5), rgb(0xA6, 0xC9, 0xF5)), // cobalt / sky
            (rgb(0x1F, 0x7A, 0x56), rgb(0xC8, 0xE7, 0xD8)), // mint
            (rgb(0x5B, 0x4B, 0xB7), rgb(0xD8, 0xCE, 0xF4)), // lilac
            (rgb(0xA6, 0x45, 0x67), rgb(0xEB, 0xC9, 0xDD)), // sakura
            (rgb(0xA8, 0x55, 0x2A), rgb(0xF5, 0xD5, 0xC2)), // peach
            (rgb(0x8A, 0x6A, 0x0A), rgb(0xF6, 0xE8, 0xB4)), // butter
        ];
        if self.high_contrast {
            self.text
        } else if self.dark {
            HUES[i % 6].1
        } else {
            HUES[i % 6].0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::contrast_ratio;

    #[test]
    fn every_text_pair_meets_wcag() {
        let mut themes = vec![Theme::contrast_black()];
        for dark in [false, true] {
            for a in 0..Accent::ALL.len() {
                themes.push(Theme::new(dark, a));
            }
        }
        for t in themes {
            for (name, fg, bg, min) in [
                ("text/panel", t.text, t.panel, 4.5),
                ("text/chrome", t.text, t.chrome, 4.5),
                ("text/field", t.text, t.field, 4.5),
                ("muted/panel", t.muted, t.panel, 4.5),
                ("muted/chrome", t.muted, t.chrome, 4.5),
                ("muted/field", t.muted, t.field, 4.5),
                ("on_hover", t.on_hover, t.hover, 4.5),
                ("muted_hover", t.muted_hover, t.hover, 4.5),
                ("on_selected", t.on_selected, t.selected, 4.5),
                ("muted_selected", t.muted_selected, t.selected, 4.5),
                ("danger/panel", t.danger, t.panel, 4.5),
                ("accent/panel", t.accent, t.panel, 3.0),
                ("accent/chrome", t.accent, t.chrome, 3.0),
            ] {
                let r = contrast_ratio(fg, bg);
                assert!(
                    r >= min,
                    "{name} {r:.2} (dark={} hc={} accent={:06x})",
                    t.dark,
                    t.high_contrast,
                    t.accent
                );
            }
            for i in 0..6 {
                assert!(contrast_ratio(t.hue(i), t.chrome) >= 3.0, "hue {i}");
                assert!(contrast_ratio(t.hue(i), t.panel) >= 3.0, "hue {i}");
            }
        }
    }
}
