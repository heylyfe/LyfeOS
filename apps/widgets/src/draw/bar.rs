//! Draws the islands of the bar: round, solid, and with everything in them on
//! one line. Their edges and shadows are blended here, per pixel, because GDI
//! has no smooth curves of its own.

use super::{Font, Painter, Picture, NEARLY_FULL};
use design_tokens::pets;
use design_tokens::ui::win32::canvas::{palette, Canvas, CENTER, LEFT};
use design_tokens::ui::win32::smooth::mix;
use design_tokens::ui::{logo, IconKind, UiTheme};
use design_tokens::Rgb;
use weather_core::Sky;
use widgets_core::bar::{App, Button, Content, Gauge};
use windows_sys::Win32::Foundation::RECT;

/// In 96-DPI pixels.
pub const HIGH: i32 = 40;
pub const ICON: i32 = 24;
/// The room of one app.
pub const SLOT: i32 = 36;
const RADIUS: i32 = 14;
/// How far an icon hops when it opens something.
const HOP: f32 = 5.0;
const PAD: i32 = 14;
const WORDS: i32 = 14;
/// From the island's top to the middle of an app's icon, and to its mark.
const ICON_MIDDLE: i32 = 18;
const MARK_TOP: i32 = 32;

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

/// A square of premultiplied `0xAARRGGBB` and its side.
pub type Icon = (Vec<u32>, i32);

/// What the mouse does to an island.
#[derive(Clone, Copy, Default)]
pub struct Touch {
    /// Over the island, and not over a part of its own.
    pub over: bool,
    /// Held down: on a part, or on the island itself.
    pub down: Option<Option<Part>>,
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

/// The colour of an island: paper or a dark sheet, never stark white.
fn fill_of(theme: UiTheme) -> Rgb {
    if theme.name == "light" {
        theme.background
    } else {
        theme.surface
    }
}

/// The hairline around an island, and its width in pixels.
fn edge_of(theme: UiTheme, scale: f32) -> (Rgb, f32) {
    if theme.name == "high-contrast" {
        (theme.border, (2.0 * scale).round())
    } else {
        (
            mix(fill_of(theme), theme.text, 0.13),
            scale.floor().max(1.0),
        )
    }
}

/// How far a point is from a box with round corners; negative inside.
fn distance((x, y): (f32, f32), (width, height): (f32, f32), radius: f32) -> f32 {
    let across = (x - width / 2.0).abs() - width / 2.0 + radius;
    let down = (y - height / 2.0).abs() - height / 2.0 + radius;
    across.max(0.0).hypot(down.max(0.0)) + across.max(down).min(0.0) - radius
}

/// The finished picture: what was drawn, cut to round corners with a hairline,
/// see-through outside them, and the colours multiplied by the alpha.
fn shaped(
    drawn: &[u32],
    (width, height): (i32, i32),
    radius: f32,
    (edge, line): (Rgb, f32),
) -> Picture {
    let size = (width as f32, height as f32);
    let pixel = |(index, pixel): (usize, &u32)| {
        let (x, y) = (index as i32 % width, index as i32 / width);
        let far = distance((x as f32 + 0.5, y as f32 + 0.5), size, radius);
        let cover = (0.5 - far).clamp(0.0, 1.0);
        let [b, g, r, _] = pixel.to_le_bytes();
        let color = mix(Rgb { r, g, b }, edge, (far + line + 0.5).clamp(0.0, 1.0));
        let part = |value: u8| (f32::from(value) * cover).round() as u8;
        let alpha = (255.0 * cover).round() as u8;
        u32::from_le_bytes([part(color.b), part(color.g), part(color.r), alpha])
    };
    Picture {
        width,
        height,
        pixels: drawn.iter().enumerate().map(pixel).collect(),
    }
}

/// Premultiplied `new` over `old`.
fn on_top(new: u32, old: u32) -> u32 {
    let (new, old) = (new.to_le_bytes(), old.to_le_bytes());
    let rest = 255 - u32::from(new[3]);
    if rest == 0 {
        return u32::from_le_bytes(new);
    }
    let part = |at: usize| (u32::from(new[at]) + u32::from(old[at]) * rest / 255).min(255) as u8;
    u32::from_le_bytes([part(0), part(1), part(2), part(3)])
}

/// The whole strip: every island at its `left`, all `top` pixels down, each on
/// a soft shadow. A later island lies on an earlier one.
pub fn compose(
    islands: &[(i32, &Picture)],
    (width, height): (i32, i32),
    top: i32,
    theme: UiTheme,
    scale: f32,
) -> Picture {
    let mut pixels = vec![0u32; (width.max(0) * height.max(0)) as usize];
    let strength = match theme.name {
        "high-contrast" => 0.0,
        "light" => 0.16,
        _ => 0.32,
    };
    let (soft, lower) = (6.0 * scale, 2.0 * scale);
    let reach = (soft + lower).ceil() as i32;
    let radius = RADIUS as f32 * scale;
    for (left, picture) in islands {
        let size = (picture.width as f32, picture.height as f32);
        for y in (top - reach).max(0)..(top + picture.height + reach).min(height) {
            for x in (left - reach).max(0)..(left + picture.width + reach).min(width) {
                let at = ((x - left) as f32 + 0.5, (y - top) as f32 + 0.5 - lower);
                let near = 1.0 - ((distance(at, size, radius) + soft / 3.0) / soft).clamp(0.0, 1.0);
                let alpha = (255.0 * strength * near * near).round() as u32;
                let pixel = &mut pixels[(y * width + x) as usize];
                *pixel = (*pixel).max(alpha << 24);
            }
        }
    }
    for (left, picture) in islands {
        // From an island to the edge of the screen is the island too: the edge
        // is where the mouse stops by itself. Windows gives a click on an
        // empty pixel to what is behind, so none of them is quite empty.
        for y in top.max(0)..height {
            for x in (*left).max(0)..(left + picture.width).min(width) {
                let row = y - top;
                let new = if row < picture.height {
                    picture.pixels[(row * picture.width + x - left) as usize]
                } else {
                    0
                };
                let pixel = &mut pixels[(y * width + x) as usize];
                *pixel = on_top(new, *pixel).max(0x0100_0000);
            }
        }
    }
    Picture {
        width,
        height,
        pixels,
    }
}

/// One island and where its parts are. `None` when Windows is out of memory
/// for pictures.
pub fn island(
    content: &Content,
    moves: Moves,
    icons: Icons,
    touch: Touch,
    theme: UiTheme,
    scale: f32,
) -> Option<(Picture, Vec<Span>)> {
    let own_parts = matches!(content, Content::Apps { .. } | Content::Controls);
    let light = match touch.down {
        _ if own_parts => 0.0,
        Some(_) => 0.10,
        None if touch.over => 0.05,
        None => 0.0,
    };
    let fill = mix(fill_of(theme), theme.text, light);
    let painter = |width: i32| {
        let high = (HIGH as f32 * scale).round() as i32;
        Some(Painter {
            canvas: Canvas::new(width, high, theme, 96)?,
            theme,
            scale,
            behind: fill,
        })
    };
    // Once for the width alone, on a picture where nothing fits.
    let (width, _) = painter(1)?.inside(content, moves, icons, touch.down);
    let mut painter = painter(width)?;
    painter.canvas.fill(painter.canvas.all, fill);
    let (_, spans) = painter.inside(content, moves, icons, touch.down);
    Some((painter.rounded(RADIUS), spans))
}

/// A few words above an icon.
pub fn bubble(words: &str, theme: UiTheme, scale: f32) -> Option<Picture> {
    let painter = |width: i32| {
        let high = (30.0 * scale).round() as i32;
        Some(Painter {
            canvas: Canvas::new(width, high, theme, 96)?,
            theme,
            scale,
            behind: fill_of(theme),
        })
    };
    let ruler = painter(1)?;
    let font = ruler.font(13, false);
    let width = ruler.canvas.text_width(words, font.0) + 2 * ruler.px(12);
    let mut painter = painter(width.min(ruler.px(420)))?;
    painter.canvas.fill(painter.canvas.all, painter.behind);
    let line = RECT {
        left: painter.px(12),
        // One more, or the last letter becomes dots.
        right: painter.canvas.all.right - painter.px(12) + 1,
        ..painter.canvas.all
    };
    painter.canvas.text(words, line, font.0, theme.text, LEFT);
    Some(painter.rounded(8))
}

impl Painter {
    fn rounded(mut self, radius: i32) -> Picture {
        let size = (self.canvas.all.right, self.canvas.all.bottom);
        let edge = edge_of(self.theme, self.scale);
        let radius = radius as f32 * self.scale;
        shaped(self.canvas.pixels(), size, radius, edge)
    }

    /// Quiet words, a little stronger than in a window: what is around the bar
    /// is not known.
    fn quiet(&self) -> Rgb {
        mix(self.theme.text_muted, self.theme.text, 0.35)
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
        let (text, muted) = (self.theme.text, self.quiet());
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

    fn inside(
        &mut self,
        content: &Content,
        moves: Moves,
        icons: Icons,
        down: Option<Option<Part>>,
    ) -> (i32, Vec<Span>) {
        let pad = self.px(PAD);
        let middle = self.high() / 2;
        let mut spans = Vec::new();
        let end = match content {
            Content::Apps { buttons, more } => {
                return self.apps(buttons, *more, moves, icons, down);
            }
            Content::Controls => {
                let slot = self.px(32);
                let mut at = self.px(4);
                for part in [Part::ControlCentre, Part::Corner] {
                    let pressed = down == Some(Some(part));
                    let tile = RECT {
                        left: at,
                        top: self.px(4),
                        right: at + slot,
                        bottom: self.high() - self.px(4),
                    };
                    self.tile(tile, self.behind, moves(part).0, pressed);
                    self.control(part, (at + slot / 2, middle));
                    spans.push((part, at, at + slot));
                    at += slot;
                }
                return (at + self.px(4), spans);
            }
            Content::Weather {
                sky,
                night,
                temperature,
            } => {
                let side = self.px(ICON);
                let drawn = multiplied(&logo::draw(&weather(*sky, *night), side as u32));
                let left = self.px(12);
                self.put(&drawn, side, (left + side / 2, middle));
                self.pair(temperature, "", left + side + self.px(8))
            }
            Content::Event(when, what) => {
                let font = self.font(13, true);
                let wide = self.canvas.text_width(when, font.0) + self.px(16);
                let left = self.px(8);
                let pill = RECT {
                    left,
                    top: middle - self.px(12),
                    right: left + wide,
                    bottom: middle + self.px(12),
                };
                let ink = if self.is_plain() {
                    self.theme.text
                } else {
                    self.canvas.round(pill, self.px(8), palette("lilac"));
                    palette("ink")
                };
                self.canvas.text(when, pill, font.0, ink, CENTER);
                self.pair("", what, pill.right + self.px(8))
            }
            Content::Jar {
                level,
                gauge,
                value,
                label,
            } => {
                let (left, side) = (self.px(12), self.px(20));
                self.gauge(*gauge, *level, (left, middle - side / 2));
                self.pair(value, label, left + side + self.px(8))
            }
            Content::Clock { date, time } => {
                let (bold, plain) = (self.font(WORDS, true), self.font(WORDS, false));
                let (text, muted) = (self.theme.text, self.quiet());
                let at = self.say(date, pad, &plain, muted) + self.px(8);
                self.say(time, at, &bold, text)
            }
            Content::Pet(id, moving) => {
                let left = self.px(8);
                let side = self.px(32);
                let cell = side / pets::SIZE as i32;
                self.pet(id, *moving, (left, middle - side / 2), cell);
                return (left + side + left, spans);
            }
            Content::Words(strong, quiet) => self.pair(strong, quiet, pad),
        };
        (end + pad, spans)
    }

    /// The face behind a part: nothing at rest, a tint under the mouse, a
    /// stronger one while it is held.
    fn tile(&mut self, rect: RECT, base: Rgb, near: f32, pressed: bool) {
        let amount = if pressed { 0.16 } else { 0.09 * near };
        if base == self.behind && amount <= 0.0 {
            return;
        }
        let color = mix(base, self.theme.text, amount);
        let radius = self.px(10);
        if self.is_plain() && (pressed || near > 0.5) {
            let line = self.px(2);
            let ring = self.theme.focus_ring;
            self.canvas.boxed(rect, radius, line, color, ring);
        } else {
            self.canvas.round(rect, radius, color);
        }
    }

    fn apps(
        &mut self,
        buttons: &[Button],
        more: usize,
        moves: Moves,
        icons: Icons,
        down: Option<Option<Part>>,
    ) -> (i32, Vec<Span>) {
        let slot = self.px(SLOT);
        let mut spans = Vec::new();
        let mut left = self.px(4);
        let side = self.px(ICON);
        let torii = (logo(IconKind::Launcher, side), side);
        self.app(Part::Launcher, None, Some(&torii), left, moves, down);
        spans.push((Part::Launcher, left, left + slot));
        left += slot;
        if !buttons.is_empty() {
            let (x, line) = (left + self.px(4), self.px(1).max(1));
            let rule = RECT {
                left: x,
                top: self.px(11),
                right: x + line,
                bottom: self.high() - self.px(11),
            };
            let color = edge_of(self.theme, self.scale).0;
            self.canvas.fill(rule, color);
            left += self.px(9);
        }
        for (index, button) in buttons.iter().enumerate() {
            let part = Part::App(index);
            let icon = icons(&button.app);
            self.app(part, Some(button), icon, left, moves, down);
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
            let pressed = down == Some(Some(Part::More));
            let tile = self.tile_of(left);
            self.tile(tile, self.behind, moves(Part::More).0, pressed);
            let font = self.font(13, true);
            let color = self.quiet();
            self.canvas
                .text(&format!("+{more}"), place, font.0, color, CENTER);
            spans.push((Part::More, left, left + slot));
            left += slot;
        }
        (left + self.px(4), spans)
    }

    fn tile_of(&self, left: i32) -> RECT {
        RECT {
            left: left + self.px(1),
            top: self.px(3),
            right: left + self.px(SLOT - 1),
            bottom: self.high() - self.px(3),
        }
    }

    /// One app: its face, its icon and the mark below it.
    fn app(
        &mut self,
        part: Part,
        button: Option<&Button>,
        icon: Option<&Icon>,
        left: i32,
        moves: Moves,
        down: Option<Option<Part>>,
    ) {
        let (near, hop) = moves(part);
        let pressed = down == Some(Some(part));
        let base = match button {
            _ if self.is_plain() => self.behind,
            Some(Button { calls: true, .. }) => mix(self.behind, self.rose(), 0.24),
            Some(Button { in_front: true, .. }) => mix(self.behind, self.theme.accent, 0.13),
            _ => self.behind,
        };
        let tile = self.tile_of(left);
        self.tile(tile, base, near, pressed);
        let up = (hop * HOP * self.scale).round() as i32 - i32::from(pressed) * self.px(1);
        let center = (left + self.px(SLOT) / 2, self.px(ICON_MIDDLE) - up);
        match icon {
            Some((picture, side)) => self.put(picture, *side, center),
            // Until Windows has found it.
            None => {
                let at = (center.0 as f32, center.1 as f32);
                let color = edge_of(self.theme, self.scale).0;
                self.canvas.dot(at, 10.0 * self.scale, color);
            }
        }
        if let Some(button) = button {
            self.mark(button, center.0);
        }
    }

    /// Below an icon: a short line for an open app, a long one in colour for
    /// the one in front or one that calls.
    fn mark(&mut self, button: &Button, middle: i32) {
        let (width, color) = match button {
            Button { calls: true, .. } => (16, self.rose()),
            Button { in_front: true, .. } => (16, self.theme.accent),
            Button { windows, .. } if !windows.is_empty() => (6, self.quiet()),
            _ => return,
        };
        let (width, high, top) = (self.px(width), self.px(3).max(3), self.px(MARK_TOP));
        let left = middle - width / 2;
        let line = RECT {
            left,
            top,
            right: left + width,
            bottom: top + high,
        };
        self.canvas.round(line, high / 2 + 1, color);
    }

    /// Two sliders for Control Centre, an arrow for the corner of Windows.
    fn control(&mut self, part: Part, center: (i32, i32)) {
        let (x, y) = (center.0 as f32, center.1 as f32);
        let one = self.scale;
        let color = self.theme.text;
        let at = |(across, down): (f32, f32)| (x + across * one, y + down * one);
        let line = |canvas: &mut Canvas, a, b| canvas.stroke(at(a), at(b), 1.7 * one, color);
        if part == Part::Corner {
            line(&mut self.canvas, (-4.5, 2.0), (0.0, -2.5));
            line(&mut self.canvas, (0.0, -2.5), (4.5, 2.0));
            return;
        }
        for (down, knob) in [(-3.5, 2.5), (3.5, -2.5)] {
            line(&mut self.canvas, (-7.0, down), (7.0, down));
            let at = (x + knob * one, y + down * one);
            self.canvas.dot(at, 3.0 * one, color);
        }
    }

    /// A small picture on a 20 by 20 grid of what is measured: a memory
    /// module, a processor, a drive, or a ring as full as the number says.
    fn gauge(&mut self, gauge: Gauge, level: u32, (left, top): (i32, i32)) {
        let color = if level >= NEARLY_FULL {
            self.rose()
        } else {
            self.theme.accent
        };
        let one = self.scale;
        let behind = self.behind;
        let area = |from: (f32, f32), to: (f32, f32)| RECT {
            left: left + (from.0 * one).round() as i32,
            top: top + (from.1 * one).round() as i32,
            right: left + (to.0 * one).round() as i32,
            bottom: top + (to.1 * one).round() as i32,
        };
        let at = |(x, y): (f32, f32)| (left as f32 + x * one, top as f32 + y * one);
        let line = (1.6 * one).round().max(1.0) as i32;
        let radius = (2.5 * one).round() as i32;
        let pin = |canvas: &mut Canvas, from, to| canvas.stroke(at(from), at(to), 1.6 * one, color);
        match gauge {
            Gauge::Memory => {
                let board = area((1.0, 4.0), (19.0, 14.0));
                self.canvas.boxed(board, radius, line, behind, color);
                for x in [4.0, 8.5, 13.0] {
                    self.canvas.fill(area((x, 7.0), (x + 3.0, 11.0)), color);
                }
                for x in [4.0, 8.0, 12.0, 16.0] {
                    pin(&mut self.canvas, (x, 14.0), (x, 16.5));
                }
            }
            Gauge::Processor => {
                let chip = area((4.0, 4.0), (16.0, 16.0));
                self.canvas.boxed(chip, radius, line, behind, color);
                self.canvas.fill(area((8.0, 8.0), (12.0, 12.0)), color);
                for along in [7.5, 12.5] {
                    pin(&mut self.canvas, (along, 1.5), (along, 4.0));
                    pin(&mut self.canvas, (along, 16.0), (along, 18.5));
                    pin(&mut self.canvas, (1.5, along), (4.0, along));
                    pin(&mut self.canvas, (16.0, along), (18.5, along));
                }
            }
            Gauge::Disk => {
                let case = area((3.0, 2.0), (17.0, 18.0));
                self.canvas.boxed(case, radius, line, behind, color);
                pin(&mut self.canvas, (6.5, 13.5), (9.5, 13.5));
                self.canvas.dot(at((13.5, 13.5)), 1.3 * one, color);
            }
            Gauge::Own => {
                let (x, y) = at((10.0, 10.0));
                let (ring, half) = (7.5 * one, 1.5 * one);
                let track = edge_of(self.theme, one).0;
                let bounds = area((0.0, 0.0), (20.0, 20.0));
                let far = |a: f32, b: f32| ((a - x).hypot(b - y) - ring).abs() - half;
                self.canvas.shape(bounds, track, far);
                let full = level.min(100) as f32 / 100.0 * std::f32::consts::TAU;
                self.canvas.shape(bounds, color, |a, b| {
                    // Clockwise from the top.
                    let turn = (a - x).atan2(y - b).rem_euclid(std::f32::consts::TAU);
                    if turn <= full {
                        far(a, b)
                    } else {
                        1.0
                    }
                });
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows takes colours already multiplied by the alpha; a colour above
    /// its alpha shows as a bright, jagged fringe.
    #[test]
    fn a_round_edge_is_smooth_and_never_brighter_than_it_is_solid() {
        let theme = UiTheme::light();
        let white = vec![0x00FF_FFFF; 60 * 40];
        let island = shaped(&white, (60, 40), 14.0, edge_of(theme, 1.0));
        let part_way = |pixel: &u32| !matches!(pixel >> 24, 0 | 255);
        assert!(island.pixels.iter().any(part_way));
        assert_eq!(island.pixels[0], 0);
        assert!(island.pixels.iter().all(|pixel| {
            let [b, g, r, a] = pixel.to_le_bytes();
            b.max(g).max(r) <= a
        }));
        // Every pixel of the strip under an island can be clicked, and the
        // shadow beside it is soft.
        let strip = compose(&[(8, &island)], (76, 56), 8, theme, 1.0);
        let alpha = |x: usize, y: usize| strip.pixels[y * 76 + x] >> 24;
        assert_eq!(alpha(38, 55), 1);
        assert_eq!(alpha(38, 28), 255);
        assert!((1..64).contains(&alpha(38, 49)));
    }
}
