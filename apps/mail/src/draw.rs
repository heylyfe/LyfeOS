//! Mail's own painting: icons, the small postage stamp that marks each
//! account, tabs, and the rows of both lists.

use crate::picture::Picture;
use design_tokens::ui::win32::fill_rect;
use design_tokens::ui::win32::smooth::{
    arc, centered, dot, draw_shape, inset, line, path, round_box, PEN,
};
use design_tokens::ui::{colorref, shiori_layout, Metrics, Rect as UiRect, UiTheme};
use design_tokens::{Rgb, TokenSet};
use mail_core::sort::Tab;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::UI::Controls as controls;

/// Softer than the shared 12 and 8 px, like Control Centre.
const CARD_RADIUS: i32 = 20;
const RADIUS: i32 = 12;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Tray,
    Bell,
    Tag,
    People,
    Search,
    Refresh,
    Back,
    Plus,
    Pencil,
}

impl Icon {
    pub fn of(tab: Tab) -> Self {
        match tab {
            Tab::Inbox => Self::Tray,
            Tab::Updates => Self::Bell,
            Tab::Promotions => Self::Tag,
            Tab::Social => Self::People,
        }
    }

    fn distance(self, x: f32, y: f32) -> f32 {
        use std::f32::consts::FRAC_PI_2;
        let at = (x, y);
        let ring = |center, radius: f32| dot(at, center, radius).abs() - PEN;
        let up = (0.0, -1.0);
        match self {
            Self::Tray => path(
                at,
                &[
                    (4.0, 13.0),
                    (7.0, 5.0),
                    (17.0, 5.0),
                    (20.0, 13.0),
                    (20.0, 19.0),
                    (4.0, 19.0),
                    (4.0, 13.0),
                ],
            )
            .min(path(
                at,
                &[
                    (4.0, 13.0),
                    (8.5, 13.0),
                    (10.0, 15.5),
                    (14.0, 15.5),
                    (15.5, 13.0),
                    (20.0, 13.0),
                ],
            )),
            Self::Bell => arc(at, (12.0, 10.0), 5.5, up, FRAC_PI_2)
                .min(path(
                    at,
                    &[
                        (6.5, 10.0),
                        (6.5, 14.5),
                        (4.8, 17.2),
                        (19.2, 17.2),
                        (17.5, 14.5),
                        (17.5, 10.0),
                    ],
                ))
                .min(line(at, (11.0, 20.3), (13.0, 20.3), PEN)),
            Self::Tag => path(
                at,
                &[
                    (4.0, 4.5),
                    (11.5, 4.5),
                    (20.0, 13.0),
                    (13.0, 20.0),
                    (4.0, 11.5),
                    (4.0, 4.5),
                ],
            )
            .min(dot(at, (8.2, 8.7), 1.5)),
            Self::People => ring((9.0, 8.5), 3.2)
                .min(arc(at, (9.0, 19.0), 5.6, up, FRAC_PI_2))
                .min(arc(at, (15.5, 8.5), 3.2, (1.0, 0.0), 1.9))
                .min(arc(at, (15.0, 19.0), 5.6, (1.0, -1.0), 0.75)),
            Self::Search => ring((10.5, 10.5), 5.8).min(line(at, (15.0, 15.0), (20.0, 20.0), PEN)),
            Self::Refresh => arc(at, (12.0, 12.0), 7.0, (-1.0, 0.35), 2.45)
                .min(path(at, &[(19.0, 4.8), (18.6, 9.4), (14.0, 9.0)])),
            Self::Back => path(at, &[(20.0, 12.0), (4.5, 12.0)])
                .min(path(at, &[(11.0, 5.5), (4.5, 12.0), (11.0, 18.5)])),
            Self::Pencil => path(
                at,
                &[
                    (4.5, 19.5),
                    (5.5, 15.0),
                    (15.5, 5.0),
                    (19.0, 8.5),
                    (9.0, 18.5),
                    (4.5, 19.5),
                ],
            )
            .min(path(at, &[(13.0, 7.5), (16.5, 11.0)])),
            Self::Plus => {
                path(at, &[(12.0, 5.0), (12.0, 19.0)]).min(path(at, &[(5.0, 12.0), (19.0, 12.0)]))
            }
        }
    }
}

/// A square with small bites out of its edges.
fn stamp_shape(x: f32, y: f32) -> f32 {
    let square = (x - 12.0).abs().max((y - 12.0).abs()) - 11.0;
    let nearest = |value: f32| 1.0 + ((value - 1.0) / 4.4).round().clamp(0.0, 5.0) * 4.4;
    let bite = |cx: f32, cy: f32| dot((x, y), (cx, cy), 1.35);
    let bites = bite(nearest(x), 1.0)
        .min(bite(nearest(x), 23.0))
        .min(bite(1.0, nearest(y)))
        .min(bite(23.0, nearest(y)));
    square.max(-bites)
}

pub struct Fonts {
    pub body: gdi::HFONT,
    pub bold: gdi::HFONT,
    pub small: gdi::HFONT,
    pub title: gdi::HFONT,
}

pub struct Painter<'a> {
    pub theme: UiTheme,
    pub dpi: u32,
    pub fonts: &'a Fonts,
}

pub const LEFT: u32 = gdi::DT_LEFT;
pub const RIGHT: u32 = gdi::DT_RIGHT;
pub const CENTER: u32 = gdi::DT_CENTER;

/// What is on an account's stamp.
#[derive(Clone, Copy)]
pub struct Mark<'a> {
    /// The account's place, which picks the colour.
    pub index: usize,
    pub letter: char,
    /// The user's own picture takes the place of the letter.
    pub picture: Option<&'a Picture>,
}

/// What a row of the letter list shows.
pub struct Row<'a> {
    pub from: &'a str,
    pub subject: &'a str,
    pub snippet: &'a str,
    pub date: &'a str,
    pub unread: bool,
    /// The account's place and letter, when several are mixed.
    pub stamp: Option<Mark<'a>>,
}

impl Painter<'_> {
    pub fn px(&self, value: i32) -> i32 {
        Metrics::scale(value, self.dpi)
    }

    pub fn text(
        &self,
        hdc: gdi::HDC,
        text: &str,
        mut rect: RECT,
        font: gdi::HFONT,
        color: Rgb,
        align: u32,
    ) {
        if text.is_empty() {
            return;
        }
        let text: Vec<u16> = text.encode_utf16().collect();
        let how =
            align | gdi::DT_VCENTER | gdi::DT_SINGLELINE | gdi::DT_NOPREFIX | gdi::DT_END_ELLIPSIS;
        unsafe {
            let old = gdi::SelectObject(hdc, font);
            gdi::SetBkMode(hdc, gdi::TRANSPARENT as i32);
            gdi::SetTextColor(hdc, colorref(color));
            gdi::DrawTextW(hdc, text.as_ptr(), text.len() as i32, &mut rect, how);
            gdi::SelectObject(hdc, old);
        }
    }

    pub fn width(&self, hdc: gdi::HDC, text: &str, font: gdi::HFONT) -> i32 {
        if text.is_empty() {
            return 0;
        }
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut size = Default::default();
        unsafe {
            let old = gdi::SelectObject(hdc, font);
            gdi::GetTextExtentPoint32W(hdc, text.as_ptr(), text.len() as i32, &mut size);
            gdi::SelectObject(hdc, old);
        }
        size.cx
    }

    pub fn card(&self, hdc: gdi::HDC, rect: RECT) {
        let theme = &self.theme;
        round_box(
            hdc,
            rect,
            self.px(CARD_RADIUS),
            self.px(1),
            theme.surface,
            theme.border,
            theme.background,
        );
    }

    /// The box around something to type in.
    pub fn field(&self, hdc: gdi::HDC, rect: RECT, focused: bool, radius: i32, behind: Rgb) {
        let theme = &self.theme;
        let (edge, width) = if focused {
            (theme.focus_ring, 2)
        } else {
            (theme.border, 1)
        };
        round_box(
            hdc,
            rect,
            self.px(radius),
            self.px(width),
            theme.surface_raised,
            edge,
            behind,
        );
    }

    pub fn icon(&self, hdc: gdi::HDC, rect: RECT, icon: Icon, color: Rgb, behind: Rgb) {
        draw_shape(hdc, rect, color, behind, |x, y| icon.distance(x, y));
    }

    /// The account's mark: its own colour and first letter, never colour alone.
    pub fn stamp(&self, hdc: gdi::HDC, rect: RECT, mark: Mark, behind: Rgb) {
        let tokens = TokenSet::embedded();
        let names = ["sky", "sakura", "mint", "butter", "lilac", "peach"];
        let (fill, ink) = if self.theme.name == "high-contrast" {
            (self.theme.text, self.theme.background)
        } else {
            let color = |name| tokens.palette_color(name).unwrap_or(self.theme.accent);
            (color(names[mark.index % names.len()]), color("ink"))
        };
        draw_shape(hdc, rect, fill, behind, stamp_shape);
        if let Some(picture) = mark.picture {
            // Inside the perforated edge, which keeps the account's colour.
            let edge = ((rect.right - rect.left) * 3 / 28).max(2);
            return picture.draw(hdc, inset(rect, edge));
        }
        let small = rect.right - rect.left < self.px(26);
        let font = if small {
            self.fonts.small
        } else {
            self.fonts.bold
        };
        self.text(
            hdc,
            &mark.letter.to_uppercase().to_string(),
            rect,
            font,
            ink,
            CENTER,
        );
    }

    fn state(item: &controls::DRAWITEMSTRUCT) -> (bool, bool) {
        (
            item.itemState & controls::ODS_SELECTED != 0,
            item.itemState & controls::ODS_FOCUS != 0,
        )
    }

    pub fn button(&self, item: &controls::DRAWITEMSTRUCT, label: &str, primary: bool, behind: Rgb) {
        let theme = &self.theme;
        let (pressed, focused) = Self::state(item);
        let disabled = item.itemState & controls::ODS_DISABLED != 0;
        let (fill, color) = match (primary && !disabled, pressed) {
            (true, _) => (theme.accent_fill, theme.accent_text),
            (_, true) => (theme.surface, theme.text),
            _ => (
                theme.surface_raised,
                if disabled {
                    theme.text_muted
                } else {
                    theme.text
                },
            ),
        };
        let (hdc, rect) = (item.hDC, item.rcItem);
        fill_rect(hdc, &rect, behind);
        let edge = if primary && !disabled {
            fill
        } else {
            theme.border
        };
        self.ringed(hdc, rect, RADIUS, focused, fill, edge, behind);
        let font = if primary {
            self.fonts.bold
        } else {
            self.fonts.body
        };
        self.text(hdc, label, rect, font, color, CENTER);
    }

    /// A box that shows the keyboard focus as a ring with a gap.
    #[allow(clippy::too_many_arguments)]
    fn ringed(
        &self,
        hdc: gdi::HDC,
        rect: RECT,
        radius: i32,
        focused: bool,
        fill: Rgb,
        edge: Rgb,
        behind: Rgb,
    ) {
        if focused {
            round_box(
                hdc,
                rect,
                self.px(radius),
                self.px(2),
                behind,
                self.theme.focus_ring,
                behind,
            );
            let inner = inset(rect, self.px(3));
            round_box(
                hdc,
                inner,
                self.px(radius - 3),
                self.px(1),
                fill,
                edge,
                behind,
            );
        } else {
            round_box(hdc, rect, self.px(radius), self.px(1), fill, edge, behind);
        }
    }

    pub fn round_button(&self, item: &controls::DRAWITEMSTRUCT, icon: Icon, behind: Rgb) {
        let (pressed, focused) = Self::state(item);
        let theme = &self.theme;
        let (hdc, rect) = (item.hDC, item.rcItem);
        fill_rect(hdc, &rect, behind);
        let fill = if pressed {
            theme.surface
        } else {
            theme.surface_raised
        };
        self.ringed(hdc, rect, 20, focused, fill, theme.border, behind);
        self.icon(hdc, centered(rect, self.px(20)), icon, theme.text, fill);
    }

    /// Words only, for quiet actions.
    pub fn link(&self, item: &controls::DRAWITEMSTRUCT, label: &str, behind: Rgb) {
        fill_rect(item.hDC, &item.rcItem, behind);
        if Self::state(item).1 {
            let ring = self.theme.focus_ring;
            round_box(
                item.hDC,
                item.rcItem,
                self.px(6),
                self.px(2),
                behind,
                ring,
                behind,
            );
        }
        self.text(
            item.hDC,
            label,
            item.rcItem,
            self.fonts.body,
            self.theme.accent,
            CENTER,
        );
    }

    pub fn tab(
        &self,
        item: &controls::DRAWITEMSTRUCT,
        icon: Icon,
        name: &str,
        unread: usize,
        active: bool,
    ) {
        let theme = &self.theme;
        let (hdc, rect) = (item.hDC, item.rcItem);
        let color = if active {
            theme.accent
        } else {
            theme.text_muted
        };
        fill_rect(hdc, &rect, theme.surface);
        if Self::state(item).1 {
            let (ring, behind) = (theme.focus_ring, theme.surface);
            round_box(hdc, rect, self.px(RADIUS), self.px(2), behind, ring, behind);
        }
        let font = if active {
            self.fonts.bold
        } else {
            self.fonts.body
        };
        let place = UiRect {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        };
        if active {
            // One ribbon in the window, clear of the icon and the name.
            let ribbon = shiori_layout(place, self.px(1), self.px(1), self.dpi).ribbon;
            if let Some(ribbon) = ribbon {
                let rose = TokenSet::embedded()
                    .palette_color("rose")
                    .unwrap_or(theme.accent);
                let (left, right) = (ribbon.left, ribbon.right);
                fill_rect(
                    hdc,
                    &RECT {
                        left,
                        top: ribbon.top,
                        right,
                        bottom: ribbon.bottom,
                    },
                    rose,
                );
            }
            let line = RECT {
                top: rect.bottom - self.px(3),
                left: rect.left + self.px(12),
                right: rect.right - self.px(12),
                bottom: rect.bottom,
            };
            fill_rect(hdc, &line, theme.accent);
        }
        let size = self.px(20);
        let left = rect.left + self.px(24);
        let top = (rect.top + rect.bottom - size) / 2;
        self.icon(
            hdc,
            RECT {
                left,
                top,
                right: left + size,
                bottom: top + size,
            },
            icon,
            color,
            theme.surface,
        );
        let text = RECT {
            left: left + size + self.px(8),
            ..rect
        };
        self.text(
            hdc,
            name,
            text,
            font,
            if active { theme.accent } else { theme.text },
            LEFT,
        );
        if unread > 0 {
            let start = text.left + self.width(hdc, name, font) + self.px(8);
            let count = unread.to_string();
            let wide = (self.width(hdc, &count, self.fonts.small) + self.px(12)).max(self.px(20));
            let middle = (rect.top + rect.bottom) / 2;
            let pill = RECT {
                left: start,
                top: middle - self.px(10),
                right: start + wide,
                bottom: middle + self.px(10),
            };
            if pill.right <= rect.right {
                round_box(
                    hdc,
                    pill,
                    self.px(10),
                    0,
                    theme.accent_fill,
                    theme.accent_fill,
                    theme.surface,
                );
                self.text(
                    hdc,
                    &count,
                    pill,
                    self.fonts.small,
                    theme.accent_text,
                    CENTER,
                );
            }
        }
    }

    /// The highlighted box of a list row; returns the colour behind the words.
    fn row_back(&self, item: &controls::DRAWITEMSTRUCT, behind: Rgb) -> Rgb {
        let (selected, focused) = Self::state(item);
        fill_rect(item.hDC, &item.rcItem, behind);
        if !selected {
            return behind;
        }
        let theme = &self.theme;
        let (edge, width) = if focused {
            (theme.focus_ring, 2)
        } else {
            (theme.border, 1)
        };
        let rect = inset(item.rcItem, self.px(1));
        round_box(
            item.hDC,
            rect,
            self.px(RADIUS),
            self.px(width),
            theme.surface_raised,
            edge,
            behind,
        );
        theme.surface_raised
    }

    /// A row of the accounts; `stamp` is `None` for All inboxes.
    pub fn account(
        &self,
        item: &controls::DRAWITEMSTRUCT,
        name: &str,
        unread: usize,
        stamp: Option<Mark>,
        trouble: bool,
    ) {
        let theme = &self.theme;
        let back = self.row_back(item, theme.background);
        let (hdc, rect) = (item.hDC, item.rcItem);
        let mark = RECT {
            left: rect.left + self.px(10),
            right: rect.left + self.px(38),
            ..rect
        };
        match stamp {
            Some(stamp) => self.stamp(hdc, centered(mark, self.px(28)), stamp, back),
            None => self.icon(
                hdc,
                centered(mark, self.px(22)),
                Icon::Tray,
                theme.text,
                back,
            ),
        }
        let (side, color) = if trouble {
            ("Sign in".to_owned(), theme.danger)
        } else if unread > 0 {
            (unread.to_string(), theme.text)
        } else {
            (String::new(), theme.text)
        };
        let wide = self.width(hdc, &side, self.fonts.small);
        let end = rect.right - self.px(12);
        self.text(
            hdc,
            &side,
            RECT {
                left: end - wide,
                right: end,
                ..rect
            },
            self.fonts.small,
            color,
            RIGHT,
        );
        let font = if Self::state(item).0 {
            self.fonts.bold
        } else {
            self.fonts.body
        };
        let words = RECT {
            left: rect.left + self.px(48),
            right: end - wide - self.px(6),
            ..rect
        };
        let Some((person, company)) = name.split_once('@') else {
            return self.text(hdc, name, words, font, theme.text, LEFT);
        };
        let middle = (rect.top + rect.bottom) / 2;
        let above = RECT {
            top: middle - self.px(19),
            bottom: middle + self.px(1),
            ..words
        };
        let below = RECT {
            top: middle,
            bottom: middle + self.px(17),
            ..words
        };
        self.text(hdc, person, above, font, theme.text, LEFT);
        let small = self.fonts.small;
        self.text(hdc, company, below, small, theme.text_muted, LEFT);
    }

    pub fn letter(&self, item: &controls::DRAWITEMSTRUCT, row: &Row) {
        let theme = &self.theme;
        let back = self.row_back(item, theme.surface);
        let (hdc, rect) = (item.hDC, item.rcItem);
        let (font, color) = if row.unread {
            (self.fonts.bold, theme.text)
        } else {
            (self.fonts.body, theme.text_muted)
        };
        if row.unread {
            let left = rect.left + self.px(8);
            let mark = RECT {
                left,
                right: left + self.px(8),
                ..rect
            };
            let mark = centered(mark, self.px(8));
            round_box(hdc, mark, self.px(4), 0, theme.accent, theme.accent, back);
        }
        let mut left = rect.left + self.px(24);
        if let Some(stamp) = row.stamp {
            let mark = RECT {
                left,
                right: left + self.px(22),
                ..rect
            };
            self.stamp(hdc, centered(mark, self.px(22)), stamp, back);
            left = mark.right + self.px(12);
        }
        let end = rect.right - self.px(16);
        let date = RECT {
            left: end - self.px(76),
            right: end,
            ..rect
        };
        self.text(
            hdc,
            row.date,
            date,
            if row.unread {
                self.fonts.bold
            } else {
                self.fonts.small
            },
            color,
            RIGHT,
        );
        let from = RECT {
            left,
            right: left + ((rect.right - rect.left) / 5).clamp(self.px(110), self.px(200)),
            ..rect
        };
        self.text(hdc, row.from, from, font, theme.text, LEFT);
        let room = RECT {
            left: from.right + self.px(16),
            right: date.left - self.px(12),
            ..rect
        };
        self.text(hdc, row.subject, room, font, theme.text, LEFT);
        let snippet = RECT {
            left: room.left + self.width(hdc, row.subject, font) + self.px(10),
            ..room
        };
        if snippet.right - snippet.left > self.px(60) {
            self.text(
                hdc,
                row.snippet,
                snippet,
                self.fonts.body,
                theme.text_muted,
                LEFT,
            );
        }
        if item.itemState & controls::ODS_SELECTED == 0 {
            let line = RECT {
                left: rect.left + self.px(24),
                right: end,
                top: rect.bottom - self.px(1),
                bottom: rect.bottom,
            };
            fill_rect(hdc, &line, theme.border);
        }
    }

    /// "Show older mail", the last row.
    pub fn more(&self, item: &controls::DRAWITEMSTRUCT, label: &str) {
        self.row_back(item, self.theme.surface);
        self.text(
            item.hDC,
            label,
            item.rcItem,
            self.fonts.body,
            self.theme.accent,
            CENTER,
        );
    }
}
