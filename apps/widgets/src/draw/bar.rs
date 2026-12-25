//! Draws the islands of the bar: round, solid, and with everything in them on
//! one line.

use super::{with_alpha, Font, Painter, Picture};
use design_tokens::pets;
use design_tokens::ui::win32::canvas::{palette, Canvas, CENTER, LEFT};
use design_tokens::ui::win32::smooth::{inset, mix};
use design_tokens::ui::{logo, IconKind, UiTheme};
use design_tokens::Rgb;
use weather_core::Sky;
use widgets_core::bar::{App, Button, Content};
use windows_sys::Win32::Foundation::RECT;

/// In 96-DPI pixels.
pub const HIGH: i32 = 44;
/// An icon, and how large it gets under the mouse.
pub const ICON: i32 = 28;
pub const ICON_NEAR: i32 = 34;
const SLOT: i32 = 40;
/// How far an icon hops when it opens something.
const HOP: f32 = 5.0;
const PAD: i32 = 16;
const WORDS: i32 = 14;

/// Something in an island that has a click of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Launcher,
    App(usize),
    More,
    ControlCentre,
    Corner,
}

/// Where a part is, in pixels from the island's left.
pub type Span = (Part, i32, i32);

/// A square of premultiplied `0xAARRGGBB`, at both sizes an icon rests at.
pub struct Icon {
    pub small: (Vec<u32>, i32),
    pub large: (Vec<u32>, i32),
}

/// What moves in an island: how near the mouse is to each part, and how high
/// it hops, both from 0 to 1.
pub type Moves<'a> = &'a dyn Fn(Part) -> (f32, f32);
pub type Icons<'a> = &'a dyn Fn(&App) -> Option<&'a Icon>;

/// A logo as an [`Icon`] picture.
pub fn logo(kind: IconKind, side: i32) -> Vec<u32> {
    multiplied(&kind.bgra(side as u32))
}

/// Straight-alpha BGRA to premultiplied pixels.
fn multiplied(bgra: &[u8]) -> Vec<u32> {
    let pixel = |of: &[u8]| {
        let part = |at: usize| (u32::from(of[at]) * u32::from(of[3]) / 255) as u8;
        u32::from_le_bytes([part(0), part(1), part(2), of[3]])
    };
    bgra.chunks_exact(4).map(pixel).collect()
}

/// `picture` at another size, for the moment it grows.
fn resized(picture: &[u32], from: i32, to: i32) -> Vec<u32> {
    let last = (from - 1) as f32;
    let place = |at: i32| ((at as f32 + 0.5) * from as f32 / to as f32 - 0.5).clamp(0.0, last);
    let mut new = Vec::with_capacity((to * to) as usize);
    for y in 0..to {
        for x in 0..to {
            let (a, b) = (place(x), place(y));
            let (left, top) = (a as i32, b as i32);
            let look = |x: i32, y: i32| {
                let at = y.min(from - 1) * from + x.min(from - 1);
                picture[at as usize].to_le_bytes().map(f32::from)
            };
            let (across, down) = (a.fract(), b.fract());
            let corners = [
                (look(left, top), (1.0 - across) * (1.0 - down)),
                (look(left + 1, top), across * (1.0 - down)),
                (look(left, top + 1), (1.0 - across) * down),
                (look(left + 1, top + 1), across * down),
            ];
            let part = |at: usize| {
                let sum: f32 = corners.iter().map(|(color, share)| color[at] * share).sum();
                sum.round() as u8
            };
            new.push(u32::from_le_bytes([part(0), part(1), part(2), part(3)]));
        }
    }
    new
}

/// One island and where its parts are. `None` when Windows is out of memory
/// for pictures.
pub fn island(
    content: &Content,
    moves: Moves,
    icons: Icons,
    theme: UiTheme,
    scale: f32,
) -> Option<(Picture, Vec<Span>)> {
    let painter = |width: i32| {
        let high = (HIGH as f32 * scale).round() as i32;
        Some(Painter {
            canvas: Canvas::new(width, high, theme, 96)?,
            theme,
            scale,
            behind: theme.surface,
        })
    };
    // Once for the width alone, on a picture where nothing fits.
    let (width, _) = painter(1)?.inside(content, moves, icons);
    let mut painter = painter(width)?;
    painter.pill();
    let (_, spans) = painter.inside(content, moves, icons);
    Some((painter.rounded(), spans))
}

/// A few words above an icon.
pub fn bubble(words: &str, theme: UiTheme, scale: f32) -> Option<Picture> {
    let painter = |width: i32| {
        let high = (34.0 * scale).round() as i32;
        Some(Painter {
            canvas: Canvas::new(width, high, theme, 96)?,
            theme,
            scale,
            behind: theme.surface,
        })
    };
    let ruler = painter(1)?;
    let font = ruler.font(13, false);
    let width = ruler.canvas.text_width(words, font.0) + 2 * ruler.px(14);
    let mut painter = painter(width.min(ruler.px(420)))?;
    painter.pill();
    let line = inset(painter.canvas.all, painter.px(2));
    let line = RECT {
        left: painter.px(14),
        // One more, or the last letter becomes dots.
        right: painter.canvas.all.right - painter.px(14) + 1,
        ..line
    };
    painter.canvas.text(words, line, font.0, theme.text, LEFT);
    Some(painter.rounded())
}

impl Painter {
    /// The island itself: its ends are half circles.
    fn pill(&mut self) {
        let (all, line) = (self.canvas.all, self.px(1).max(1));
        let (fill, edge) = (self.theme.surface, self.theme.border);
        self.canvas.fill(all, edge);
        self.canvas.boxed(all, all.bottom / 2, line, fill, edge);
    }

    /// The finished picture, see-through outside its round ends.
    fn rounded(mut self) -> Picture {
        let (width, height) = (self.canvas.all.right, self.canvas.all.bottom);
        let radius = height as f32 / 2.0;
        let mut pixels = self.canvas.pixels().to_vec();
        for (index, pixel) in pixels.iter_mut().enumerate() {
            let (x, y) = (index as i32 % width, index as i32 / width);
            let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
            let off = (radius - x).max(x - (width as f32 - radius)).max(0.0);
            let cover = radius - off.hypot(y - radius) + 0.5;
            *pixel = with_alpha(*pixel, (cover.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
        Picture {
            width,
            height,
            pixels,
        }
    }

    fn high(&self) -> i32 {
        self.canvas.all.bottom
    }

    /// Words on the middle line. Gives where they end.
    fn say(&mut self, words: &str, left: i32, font: &Font, color: Rgb) -> i32 {
        if words.is_empty() {
            return left;
        }
        let right = left + self.canvas.text_width(words, font.0);
        let line = RECT {
            left,
            top: 0,
            right: right + 1,
            bottom: self.high(),
        };
        self.canvas.text(words, line, font.0, color, LEFT);
        right
    }

    /// Something strong and something quiet after it.
    fn pair(&mut self, strong: &str, quiet: &str, left: i32) -> i32 {
        let (bold, plain) = (self.font(WORDS, true), self.font(WORDS, false));
        let (text, muted) = (self.theme.text, self.theme.text_muted);
        let mut at = self.say(strong, left, &bold, text);
        if !strong.is_empty() && !quiet.is_empty() {
            at += self.px(6);
        }
        self.say(quiet, at, &plain, muted)
    }

    fn put(&mut self, picture: &[u32], side: i32, center: (i32, i32)) {
        let (left, top) = (center.0 - side / 2, center.1 - side / 2);
        self.canvas.see_through(left, top, picture, side);
    }

    fn inside(&mut self, content: &Content, moves: Moves, icons: Icons) -> (i32, Vec<Span>) {
        let pad = self.px(PAD);
        let middle = self.high() / 2;
        let mut spans = Vec::new();
        let end = match content {
            Content::Apps { buttons, more } => {
                return self.apps(buttons, *more, moves, icons);
            }
            Content::Controls => {
                let mut at = self.px(4);
                for part in [Part::ControlCentre, Part::Corner] {
                    let end = at + self.px(36);
                    self.control(part, (at + self.px(18), middle), moves(part).0);
                    spans.push((part, at, end));
                    at = end;
                }
                return (at + self.px(4), spans);
            }
            Content::Weather {
                sky,
                night,
                temperature,
            } => {
                let side = self.px(28);
                let drawn = multiplied(&logo::draw(&weather(*sky, *night), side as u32));
                self.put(&drawn, side, (self.px(12) + side / 2, middle));
                self.pair(temperature, "", self.px(46))
            }
            Content::Event(when, what) => {
                let font = self.font(13, true);
                let wide = self.canvas.text_width(when, font.0) + self.px(20);
                let left = self.px(9);
                let pill = RECT {
                    left,
                    top: middle - self.px(13),
                    right: left + wide,
                    bottom: middle + self.px(13),
                };
                let ink = if self.is_plain() {
                    self.theme.text
                } else {
                    self.canvas.round(pill, self.px(13), palette("lilac"));
                    palette("ink")
                };
                self.canvas.text(when, pill, font.0, ink, CENTER);
                self.pair("", what, pill.right + self.px(8))
            }
            Content::Jar {
                level,
                color,
                value,
                label,
            } => {
                let (left, side) = (self.px(10), self.px(26));
                let jar = RECT {
                    left,
                    top: middle - side / 2,
                    right: left + side,
                    bottom: middle - side / 2 + side,
                };
                let line = self.px(1).max(1);
                let (fill, edge) = (self.theme.surface_raised, self.theme.border);
                self.canvas.boxed(jar, side / 2, line, fill, edge);
                let color = if *level >= super::NEARLY_FULL {
                    "rose"
                } else {
                    color
                };
                let wave = 6.0 * self.scale;
                let radius = side / 2 - line;
                self.sea(inset(jar, line), radius, *level, palette(color), wave);
                self.pair(value, label, jar.right + self.px(8))
            }
            Content::Clock { date, time } => {
                let (bold, plain) = (self.font(WORDS, true), self.font(WORDS, false));
                let (text, muted) = (self.theme.text, self.theme.text_muted);
                let at = self.say(date, pad, &plain, muted) + self.px(8);
                self.say(time, at, &bold, text)
            }
            Content::Pet(id, moving) => {
                let left = self.px(10);
                let side = self.px(32);
                let cell = side / pets::SIZE as i32;
                self.pet(id, *moving, (left, middle - side / 2), cell);
                return (left + side + left, spans);
            }
            Content::Words(strong, quiet) => self.pair(strong, quiet, pad),
        };
        (end + pad, spans)
    }

    fn apps(
        &mut self,
        buttons: &[Button],
        more: usize,
        moves: Moves,
        icons: Icons,
    ) -> (i32, Vec<Span>) {
        let slot = self.px(SLOT);
        let mut spans = Vec::new();
        let mut left = self.px(6);
        let torii = [ICON, ICON_NEAR].map(|side| {
            let side = self.px(side);
            (logo(IconKind::Launcher, side), side)
        });
        let [small, large] = torii;
        self.icon(Some(&Icon { small, large }), left, moves(Part::Launcher));
        spans.push((Part::Launcher, left, left + slot));
        left += slot;
        if !buttons.is_empty() {
            let (x, line) = (left + self.px(3), self.px(1).max(1));
            let rule = RECT {
                left: x,
                top: self.px(13),
                right: x + line,
                bottom: self.high() - self.px(13),
            };
            self.canvas.fill(rule, self.theme.border);
            left += self.px(7);
        }
        for (index, button) in buttons.iter().enumerate() {
            let part = Part::App(index);
            self.icon(icons(&button.app), left, moves(part));
            self.mark(button, left + slot / 2);
            spans.push((part, left, left + slot));
            left += slot;
        }
        if more > 0 {
            let place = RECT {
                left,
                top: 0,
                right: left + slot,
                bottom: self.high(),
            };
            let font = self.font(13, true);
            let color = self.theme.text_muted;
            self.canvas
                .text(&format!("+{more}"), place, font.0, color, CENTER);
            spans.push((Part::More, left, left + slot));
            left += slot;
        }
        (left + self.px(6), spans)
    }

    fn icon(&mut self, icon: Option<&Icon>, left: i32, (near, hop): (f32, f32)) {
        let middle = left + self.px(SLOT) / 2;
        let up = (hop * HOP * self.scale).round() as i32;
        let center = (middle, self.high() / 2 - self.px(2) - up);
        let Some(Icon { small, large }) = icon else {
            // Until Windows has found it.
            let at = (center.0 as f32, center.1 as f32);
            let color = self.theme.surface_raised;
            return self.canvas.dot(at, 12.0 * self.scale, color);
        };
        let side = small.1 + ((large.1 - small.1) as f32 * near).round() as i32;
        if side == small.1 {
            self.put(&small.0, side, center);
        } else if side == large.1 {
            self.put(&large.0, side, center);
        } else {
            self.put(&resized(&large.0, large.1, side), side, center);
        }
    }

    /// Below an icon: a dot for an open app, a line for the one in front.
    fn mark(&mut self, button: &Button, middle: i32) {
        let (half, color) = match button {
            Button { calls: true, .. } => (6, self.rose()),
            Button { in_front: true, .. } => (6, self.theme.accent),
            Button { windows, .. } if !windows.is_empty() => (0, self.theme.text_muted),
            _ => return,
        };
        let down = self.high() as f32 - 4.5 * self.scale;
        let half = half as f32 * self.scale;
        let (from, to) = ((middle as f32 - half, down), (middle as f32 + half, down));
        self.canvas.stroke(from, to, 3.0 * self.scale, color);
    }

    /// Two sliders for Control Centre, an arrow for the corner of Windows.
    fn control(&mut self, part: Part, center: (i32, i32), near: f32) {
        let (x, y) = (center.0 as f32, center.1 as f32);
        let one = self.scale;
        let behind = mix(self.theme.surface, self.theme.text, 0.12 * near);
        self.canvas.dot((x, y), 17.0 * one, behind);
        let color = self.theme.text;
        let at = |(across, down): (f32, f32)| (x + across * one, y + down * one);
        let line = |canvas: &mut Canvas, a, b| canvas.stroke(at(a), at(b), 2.0 * one, color);
        if part == Part::Corner {
            line(&mut self.canvas, (-5.0, 2.5), (0.0, -2.5));
            line(&mut self.canvas, (0.0, -2.5), (5.0, 2.5));
            return;
        }
        for (down, knob) in [(-4.0, 3.0), (4.0, -3.0)] {
            line(&mut self.canvas, (-7.0, down), (7.0, down));
            let at = (x + knob * one, y + down * one);
            self.canvas.dot(at, 3.6 * one, color);
            self.canvas.dot(at, 1.7 * one, behind);
        }
    }

    fn pet(&mut self, id: &str, moving: bool, (left, top): (i32, i32), cell: i32) {
        let Some(pet) = pets::find(id).or_else(|| pets::find(pets::DEFAULT)) else {
            return;
        };
        for index in 0..pets::SIZE * pets::SIZE {
            let (x, y) = (index % pets::SIZE, index / pets::SIZE);
            if let Some(color) = pet.pixel(moving, x, y) {
                let (left, top) = (left + x as i32 * cell, top + y as i32 * cell);
                let (right, bottom) = (left + cell, top + cell);
                let place = RECT {
                    left,
                    top,
                    right,
                    bottom,
                };
                self.canvas.fill(place, color);
            }
        }
    }
}

/// A small picture of the sky, in the colours of Weather's logo.
fn weather(sky: Sky, night: bool) -> String {
    const SUN: &str = "#F3C64E";
    const MOON: &str = "#C4B5ED";
    let circle = |x: i32, y: i32, r: i32, fill: &str| {
        format!("<circle cx=\"{x}\" cy=\"{y}\" r=\"{r}\" fill=\"{fill}\"/>\n")
    };
    let line = |path: &str, color: &str| {
        format!(
            "<path d=\"{path}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"10\" \
             stroke-linecap=\"round\" stroke-linejoin=\"round\"/>\n"
        )
    };
    let cloud = |down: i32| {
        let one = |x: i32, y: i32, fill: &str| {
            let y = y + down;
            circle(40, y + 12, 22, fill)
                + &circle(x, y, 29, fill)
                + &circle(94, y + 15, 19, fill)
                + &format!(
                    "<rect x=\"40\" y=\"{}\" width=\"54\" height=\"20\" fill=\"{fill}\"/>\n",
                    y + 14
                )
        };
        one(68, 64, "#4F80D2") + &one(68, 57, "#C5DCFA")
    };
    match sky {
        Sky::Clear if night => {
            format!("<path d=\"M78 18C40 22 20 54 32 84C44 114 86 120 108 92C80 98 56 76 60 48C62 34 68 26 78 18Z\" fill=\"{MOON}\"/>\n")
        }
        Sky::Clear => {
            let rays = "M64 14L64 8M64 114L64 120M14 64L8 64M114 64L120 64\
                        M29 29L24 24M99 29L104 24M29 99L24 104M99 99L104 104";
            // The drawer knows one line in each path.
            let rays: String = rays
                .split('M')
                .skip(1)
                .map(|ray| line(&format!("M{ray}"), "#F0B23C"))
                .collect();
            rays + &circle(64, 64, 34, SUN)
        }
        Sky::Partly => {
            let light = if night { MOON } else { SUN };
            circle(44, 44, 30, light) + &cloud(14)
        }
        Sky::Cloudy => cloud(6),
        Sky::Fog => {
            line("M22 40L106 40", "#C2CDF2")
                + &line("M34 64L94 64", "#A6C9F5")
                + &line("M22 88L106 88", "#C2CDF2")
        }
        Sky::Rain => {
            let drop = |x: i32| line(&format!("M{x} 98L{} 116", x - 7), "#4F80D2");
            cloud(-10) + &drop(44) + &drop(70) + &drop(96)
        }
        Sky::Snow => {
            cloud(-10)
                + &circle(42, 108, 7, "#A6C9F5")
                + &circle(68, 114, 7, "#A6C9F5")
                + &circle(94, 108, 7, "#A6C9F5")
        }
        Sky::Thunder => {
            cloud(-10) + "<path d=\"M72 70L48 100L64 100L56 124L86 90L68 90Z\" fill=\"#F0B23C\"/>\n"
        }
    }
}
