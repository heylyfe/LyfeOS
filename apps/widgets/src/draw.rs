//! Draws the widgets.

pub mod bar;

use design_tokens::ui::art::{art_colors, CAT};
use design_tokens::ui::win32::canvas::{palette, Canvas, CENTER, LEFT};
use design_tokens::ui::win32::smooth::{inset, mix};
use design_tokens::ui::win32::wide;
use design_tokens::ui::{fonts, UiTheme};
use design_tokens::Rgb;
use weather_core::print;
use widgets_core::own::{art_line, Line, MARGIN};
use widgets_core::{CalendarFace, Face, Look, WeatherFace};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi as gdi;

const RADIUS: i32 = 20;
const EDGE: i32 = 20;
const INSIDE: i32 = 280;
/// Where the weather's link starts, in 96-DPI pixels from the top.
pub const CREDIT: i32 = 246;
/// A part this full wears rose.
const NEARLY_FULL: u32 = 90;

const BLACK: Rgb = Rgb { r: 0, g: 0, b: 0 };
const WHITE: Rgb = Rgb {
    r: 255,
    g: 255,
    b: 255,
};

struct Font(gdi::HFONT);

impl Drop for Font {
    fn drop(&mut self) {
        unsafe {
            gdi::DeleteObject(self.0);
        }
    }
}

/// `scale` is in screen pixels for each 96-DPI pixel; the picker goes below 1.
struct Painter {
    canvas: Canvas,
    theme: UiTheme,
    scale: f32,
    /// What is behind the words.
    behind: Rgb,
}

/// A finished picture for `UpdateLayeredWindow`: `0xAARRGGBB`, with the
/// colours already multiplied by the alpha.
pub struct Picture {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
}

pub fn scaled(size: (i32, i32), scale: f32) -> (i32, i32) {
    let px = |value: i32| (value as f32 * scale).round() as i32;
    (px(size.0), px(size.1))
}

/// `None` when Windows is out of memory for pictures.
pub fn picture(face: &Face, look: Look, theme: UiTheme, scale: f32) -> Option<Picture> {
    // Windows' high contrast wins: words need a plain colour behind them.
    let look = if theme.name == "high-contrast" {
        Look::Card
    } else {
        look
    };
    let theme = match look {
        Look::Card => theme,
        Look::White => UiTheme::dark(),
        Look::Dark => UiTheme::light(),
    };
    let (width, height) = scaled(face.size(), scale);
    let on = |backdrop: Rgb| {
        let mut canvas = Canvas::new(width, height, theme, 96)?;
        canvas.fill(canvas.all, backdrop);
        let mut painter = Painter {
            canvas,
            theme,
            scale,
            behind: backdrop,
        };
        if look == Look::Card {
            let (all, line) = (painter.canvas.all, painter.px(1).max(1));
            let (radius, edge) = (painter.px(RADIUS), theme.border);
            painter.canvas.boxed(all, radius, line, theme.surface, edge);
            painter.behind = theme.surface;
        }
        painter.face(face);
        Some(painter.canvas.pixels().to_vec())
    };
    let mut pixels = on(BLACK)?;
    if look == Look::Card {
        // Solid but for the corners.
        let radius = (RADIUS as f32 * scale).round();
        for (index, pixel) in pixels.iter_mut().enumerate() {
            let (x, y) = (index as i32 % width, index as i32 / width);
            let far = |at: i32, size: i32| {
                let from_edge = at.min(size - 1 - at) as f32 + 0.5;
                (radius - from_edge).max(0.0)
            };
            let cover = radius - far(x, width).hypot(far(y, height)) + 0.5;
            *pixel = with_alpha(*pixel, (cover.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    } else {
        // What differs between a black and a white backdrop is see-through.
        for (pixel, light) in pixels.iter_mut().zip(on(WHITE)?) {
            let [_, dark_green, _, _] = pixel.to_le_bytes();
            let [_, light_green, _, _] = light.to_le_bytes();
            // Never quite nothing: Windows sends a click on an empty pixel to
            // the desktop, and then only the letters could be dragged.
            let alpha = (255 - light_green.saturating_sub(dark_green)).max(1);
            *pixel = with_alpha(*pixel, alpha);
        }
    }
    Some(Picture {
        width,
        height,
        pixels,
    })
}

fn with_alpha(pixel: u32, alpha: u8) -> u32 {
    let [b, g, r, _] = pixel.to_le_bytes();
    u32::from_le_bytes([b.min(alpha), g.min(alpha), r.min(alpha), alpha])
}

impl Painter {
    fn px(&self, value: i32) -> i32 {
        (value as f32 * self.scale).round() as i32
    }

    fn part(&self, left: i32, top: i32, width: i32, height: i32) -> RECT {
        RECT {
            left: self.px(left),
            top: self.px(top),
            right: self.px(left + width),
            bottom: self.px(top + height),
        }
    }

    fn font_of(&self, family: &str, pixels: i32, bold: bool) -> Font {
        let weight = if bold {
            gdi::FW_SEMIBOLD
        } else {
            gdi::FW_NORMAL
        };
        // Grey edges, not coloured ones: what is behind can be anything.
        Font(unsafe {
            gdi::CreateFontW(
                -pixels.max(1),
                0,
                0,
                0,
                weight as i32,
                0,
                0,
                0,
                gdi::DEFAULT_CHARSET as u32,
                gdi::OUT_DEFAULT_PRECIS as u32,
                gdi::CLIP_DEFAULT_PRECIS as u32,
                gdi::ANTIALIASED_QUALITY as u32,
                0,
                wide(family).as_ptr(),
            )
        })
    }

    fn font(&self, size: i32, bold: bool) -> Font {
        self.font_of(fonts::UI, self.px(size), bold)
    }

    fn text(&mut self, text: &str, rect: RECT, size: i32, bold: bool, color: Rgb, align: u32) {
        let font = self.font(size, bold);
        self.canvas.text(text, rect, font.0, color, align);
    }

    fn is_plain(&self) -> bool {
        self.theme.name == "high-contrast"
    }

    fn rose(&self) -> Rgb {
        if self.is_plain() {
            self.theme.accent
        } else {
            palette("rose")
        }
    }

    fn face(&mut self, face: &Face) {
        match face {
            Face::Clock { hour, minute, date } => self.clock(*hour, *minute, date),
            Face::Weather(face) => self.weather(face),
            Face::Calendar(face) => self.calendar(face),
            Face::Pc(parts) => self.pc(*parts),
            Face::Cat(step) => self.cat(*step),
            Face::Own(Ok(lines)) => self.own(lines),
            Face::Own(Err(what)) => self.mistake(what),
        }
    }

    /// Two rose suns stand between the hours and the minutes.
    fn clock(&mut self, hour: u32, minute: u32, date: &str) {
        let font = self.font(88, true);
        let text = self.theme.text;
        let digit = (0..=9)
            .map(|digit| self.canvas.text_width(&digit.to_string(), font.0))
            .max()
            .unwrap_or(0);
        let (top, bottom, gap) = (self.px(8), self.px(102), self.px(30));
        let mut left = self.px(EDGE - 2);
        for (index, number) in [hour, minute].into_iter().enumerate() {
            let rect = RECT {
                left,
                top,
                right: left + 2 * digit,
                bottom,
            };
            let number = format!("{number:02}");
            self.canvas.figures(&number, rect, font.0, text);
            left = rect.right + gap;
            if index == 0 {
                let across = rect.right as f32 + gap as f32 / 2.0;
                for down in [40, 70] {
                    let center = (across, self.px(down) as f32);
                    self.canvas.dot(center, 5.5 * self.scale, self.rose());
                }
            }
        }
        let muted = self.theme.text_muted;
        self.text(
            date,
            self.part(EDGE, 104, INSIDE, 26),
            17,
            false,
            muted,
            LEFT,
        );
    }

    fn weather(&mut self, face: &WeatherFace) {
        let theme = self.theme;
        let (sky, night) = match face {
            WeatherFace::Known { sky, night, .. } => (*sky, *night),
            _ => (weather_core::Sky::Clear, theme.name != "light"),
        };
        self.print(self.part(10, 10, 300, 142), sky, night);
        let line = self.part(EDGE, 220, INSIDE, 24);
        let (title, below) = match face {
            WeatherFace::Known {
                temperature,
                words,
                advice,
                ..
            } => {
                let font = self.font(46, false);
                let wide = self.canvas.text_width(temperature, font.0) + self.px(14);
                let place = self.part(EDGE, 158, INSIDE, 58);
                self.canvas
                    .text(temperature, place, font.0, theme.text, LEFT);
                let beside = RECT {
                    left: place.left + wide,
                    ..place
                };
                // On two lines when the city has a long name.
                let words_font = self.font(17, true);
                let room = beside.right - beside.left;
                if self.canvas.text_width(words, words_font.0) <= room {
                    self.canvas
                        .text(words, beside, words_font.0, theme.text, LEFT);
                } else {
                    let (city, kind) = words.rsplit_once(", ").unwrap_or((words, ""));
                    let half = (beside.top + beside.bottom) / 2;
                    let (over, under) = (self.px(24), self.px(24));
                    let first = RECT {
                        top: half - over,
                        bottom: half,
                        ..beside
                    };
                    let second = RECT {
                        top: half,
                        bottom: half + under,
                        ..beside
                    };
                    self.canvas
                        .text(city, first, words_font.0, theme.text, LEFT);
                    self.text(kind, second, 15, false, theme.text, LEFT);
                }
                self.text(advice, line, 14, false, theme.text, LEFT);
                let credit = self.part(EDGE, CREDIT, INSIDE, 20);
                let words = "Weather data by Open-Meteo.com";
                self.text(words, credit, 12, false, theme.text_muted, LEFT);
                return;
            }
            WeatherFace::NoCity => ("Which city?", "Click here to pick one in Weather."),
            WeatherFace::Asking => ("Getting the forecast", ""),
            WeatherFace::Failed(error) => ("No forecast yet", error.as_str()),
        };
        let place = self.part(EDGE, 170, INSIDE, 40);
        self.text(title, place, 20, true, theme.text, LEFT);
        self.text(below, line, 14, false, theme.text_muted, LEFT);
    }

    /// The middle of Weather's woodblock print, with round corners.
    fn print(&mut self, rect: RECT, sky: weather_core::Sky, night: bool) {
        let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
        let whole = (width as f32 * print::HEIGHT / print::WIDTH).round() as i32;
        let ink = print::paint(width as usize, whole as usize, sky, night);
        // Less of the sky's top than of the sea: the mountain stays in the middle.
        let cut = (whole - height) * 2 / 5;
        let (radius, across) = ((RADIUS - 8) as f32 * self.scale, self.canvas.all.right);
        let pixels = self.canvas.pixels();
        for y in 0..height {
            for x in 0..width {
                let far = |at: i32, size: i32| {
                    let from_edge = at.min(size - 1 - at) as f32 + 0.5;
                    (radius - from_edge).max(0.0)
                };
                let cover = radius - far(x, width).hypot(far(y, height)) + 0.5;
                let new = ink[((y + cut) * width + x) as usize];
                let pixel = &mut pixels[((rect.top + y) * across + rect.left + x) as usize];
                let rgb = |value: u32| {
                    let [b, g, r, _] = value.to_le_bytes();
                    Rgb { r, g, b }
                };
                let color = mix(rgb(*pixel), rgb(new), cover.clamp(0.0, 1.0));
                *pixel = u32::from_le_bytes([color.b, color.g, color.r, 0]);
            }
        }
    }

    fn calendar(&mut self, face: &CalendarFace) {
        let theme = self.theme;
        let title = self.part(EDGE, 12, INSIDE, 32);
        self.text(&face.month, title, 20, true, theme.text, LEFT);
        const COLUMN: i32 = INSIDE / 7;
        for (column, day) in (0..).zip(["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]) {
            let place = self.part(EDGE + column * COLUMN, 46, COLUMN, 20);
            self.text(day, place, 12, false, theme.text_muted, CENTER);
        }
        let weeks = (face.skip + face.days).div_ceil(7) as i32;
        let high = 186 / weeks;
        let (plain, bold) = (self.font(14, false), self.font(14, true));
        for day in 1..=face.days {
            let place = (face.skip + day - 1) as i32;
            let (column, week) = (place % 7, place / 7);
            let top = 68 + week * high;
            let cell = self.part(EDGE + column * COLUMN, top, COLUMN, high);
            let today = day == face.today;
            let mut color = if column >= 5 {
                theme.text_muted
            } else {
                theme.text
            };
            let middle = (
                (cell.left + cell.right) as f32 / 2.0,
                (cell.top + cell.bottom) as f32 / 2.0,
            );
            if today {
                self.canvas.dot(middle, 14.5 * self.scale, self.rose());
                color = if self.is_plain() {
                    theme.background
                } else {
                    palette("ink")
                };
            }
            let font = if today { &bold } else { &plain };
            self.canvas
                .text(&day.to_string(), cell, font.0, color, CENTER);
            if face.marked.contains(&day) {
                let mark = if today { color } else { theme.accent };
                let down = 10.5 * self.scale;
                let under = (middle.0, middle.1 + down);
                self.canvas.dot(under, 1.8 * self.scale, mark);
            }
        }
        let next = face.next.as_deref();
        if next.is_none_or(<[_]>::is_empty) {
            let line = self.part(EDGE, 266, INSIDE, 28);
            let words = match next {
                Some(_) => "Nothing planned",
                None => "Your events could not be read",
            };
            self.text(words, line, 14, false, theme.text_muted, LEFT);
        }
        let small = self.font(12, true);
        for (row, (when, what)) in (0..).zip(next.unwrap_or_default()) {
            let top = 264 + row * 34;
            let wide = self.canvas.text_width(when, small.0) + self.px(20);
            let mut pill = self.part(EDGE, top, 0, 26);
            pill.right = pill.left + wide;
            let radius = (pill.bottom - pill.top) / 2;
            let ink = if self.is_plain() {
                let (line, edge) = (self.px(1).max(1), theme.border);
                self.canvas.boxed(pill, radius, line, self.behind, edge);
                theme.text
            } else {
                let color = palette(["lilac", "mint"][row as usize % 2]);
                self.canvas.round(pill, radius, color);
                palette("ink")
            };
            self.canvas.text(when, pill, small.0, ink, CENTER);
            let title = RECT {
                left: pill.right + self.px(10),
                right: self.px(EDGE + INSIDE),
                ..pill
            };
            self.text(what, title, 14, false, theme.text, LEFT);
        }
    }

    /// Three jars, each as full as its part of the PC is.
    fn pc(&mut self, parts: [u32; 3]) {
        let theme = self.theme;
        let names = [("Processor", "sky"), ("Memory", "lilac"), ("Disk", "mint")];
        for (index, (part, (name, color))) in (0..).zip(parts.into_iter().zip(names)) {
            let left = EDGE + index * 96;
            let jar = self.part(left, 20, 88, 88);
            let line = self.px(1).max(1);
            let (radius, edge) = (self.px(RADIUS - 4), theme.border);
            self.canvas
                .boxed(jar, radius, line, theme.surface_raised, edge);
            let color = if part >= NEARLY_FULL { "rose" } else { color };
            let wave = 11.0 * self.scale;
            self.sea(inset(jar, line), radius - line, part, palette(color), wave);
            let below = self.part(left, 112, 88, 28);
            let words = format!("{part}%");
            self.text(&words, below, 20, true, theme.text, CENTER);
            let below = self.part(left, 138, 88, 20);
            self.text(name, below, 12, false, theme.text_muted, CENTER);
        }
    }

    fn own(&mut self, lines: &[Line]) {
        let theme = self.theme;
        let mut top = MARGIN;
        for (index, line) in lines.iter().enumerate() {
            let high = line.height();
            let row = self.part(EDGE, top, INSIDE, high);
            match line {
                Line::Title(words) => self.text(words, row, 20, true, theme.text, LEFT),
                Line::Text(words) => self.text(words, row, 15, false, theme.text, LEFT),
                Line::Small(words) => self.text(words, row, 12, false, theme.text_muted, LEFT),
                Line::Big(words) => {
                    // Smaller where it would not fit.
                    let wide = self.canvas.text_width(words, self.font(60, true).0);
                    let room = row.right - row.left;
                    let size = 60 * room / wide.max(room);
                    self.text(words, row, size, true, theme.text, LEFT);
                }
                Line::Bar(name, level) => {
                    let words = self.part(EDGE, top, INSIDE, 26);
                    self.text(name, words, 14, false, theme.text, LEFT);
                    let share = format!("{level}%");
                    self.text(&share, words, 14, true, theme.text, gdi::DT_RIGHT);
                    let color = ["sky", "lilac", "mint", "butter"][index % 4];
                    self.bar(self.part(EDGE, top + 26, INSIDE, 18), *level, color);
                }
                Line::Art(rows) => {
                    let line = self.px(art_line(rows)).max(1);
                    let font = self.font_of(fonts::MONO, line, false);
                    for (index, text) in (0..).zip(rows) {
                        let at = (row.left, row.top + index * line);
                        let cell = (line * 3 + 2) / 5;
                        self.canvas.letters(text, at, cell, font.0, theme.text);
                    }
                }
            }
            top += high;
        }
    }

    /// What is wrong with a widget's file.
    fn mistake(&mut self, what: &str) {
        let theme = self.theme;
        let title = self.part(EDGE, 14, INSIDE, 30);
        self.text("Not quite right yet", title, 18, true, theme.text, LEFT);
        let font = self.font(14, false);
        let lines = self.part(EDGE, 48, INSIDE, 60);
        self.canvas.lines(what, lines, font.0, theme.text_muted);
    }

    /// Waves from the left, as far as `level` percent.
    fn bar(&mut self, bar: RECT, level: u32, color: &str) {
        let theme = self.theme;
        let line = self.px(1).max(1);
        let radius = (bar.bottom - bar.top) / 2;
        self.canvas
            .boxed(bar, radius, line, theme.surface_raised, theme.border);
        let mut full = inset(bar, line);
        // At its smallest it is still a round drop.
        let (wide, drop) = (full.right - full.left, full.bottom - full.top);
        full.right = full.left + (wide * level as i32 / 100).max(drop);
        if level > 0 {
            self.sea(full, drop / 2, 100, palette(color), 11.0 * self.scale);
        }
    }

    /// Seigaiha waves up to `level` percent, like the sea in Weather's print.
    fn sea(&mut self, jar: RECT, radius: i32, level: u32, color: Rgb, wave: f32) {
        let high = (jar.bottom - jar.top) as f32;
        let surface = jar.bottom as f32 - high * level.min(100) as f32 / 100.0;
        let line = mix(color, palette("ink"), 0.42);
        let plain = self.is_plain();
        let ink = |x: f32, y: f32| -> Option<Rgb> {
            let rows = ((y - surface) / (wave / 2.0)).floor() as i32;
            // The nearest row is the one in front.
            for row in (0..=rows).rev() {
                let shift = if row % 2 == 0 { 0.0 } else { wave };
                let across = x - jar.left as f32 - shift;
                let off = across - (across / (2.0 * wave)).round() * 2.0 * wave;
                let down = y - surface - (row + 2) as f32 * wave / 2.0;
                let far = off.hypot(down) / wave;
                if far < 1.0 && down <= 0.0 {
                    let on_line = far > 0.88 || (0.52..0.64).contains(&far) || far < 0.24;
                    return Some(if on_line && !plain { line } else { color });
                }
            }
            None
        };
        let across = self.canvas.all.right;
        let radius = radius as f32;
        let pixels = self.canvas.pixels();
        for y in jar.top..jar.bottom {
            // Outside the picture while only its width is measured.
            for x in jar.left..jar.right.min(across) {
                let from = |at: i32, start: i32, end: i32| {
                    let from_edge = (at - start).min(end - 1 - at) as f32 + 0.5;
                    (radius - from_edge).max(0.0)
                };
                let far = from(x, jar.left, jar.right).hypot(from(y, jar.top, jar.bottom));
                let cover = (radius - far + 0.5).clamp(0.0, 1.0);
                let pixel = &mut pixels[(y * across + x) as usize];
                let [b, g, r, _] = pixel.to_le_bytes();
                let behind = Rgb { r, g, b };
                // Four looks at every pixel give smooth lines.
                let mut sum = [0.0; 3];
                for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                    let seen = ink(x as f32 + dx, y as f32 + dy).unwrap_or(behind);
                    for (sum, part) in sum.iter_mut().zip([seen.r, seen.g, seen.b]) {
                        *sum += f32::from(part) / 4.0;
                    }
                }
                let [r, g, b] = sum.map(|part| part.round() as u8);
                let mixed = mix(behind, Rgb { r, g, b }, cover);
                *pixel = u32::from_le_bytes([mixed.b, mixed.g, mixed.r, 0]);
            }
        }
    }

    fn cat(&mut self, step: Option<usize>) {
        let (columns, rows) = CAT.size();
        let all = self.canvas.all;
        let edge = 2 * self.px(12);
        let cell = |line: i32| (line * 3 + 2) / 5;
        let fits = |line: &i32| {
            cell(*line) * columns <= all.right - edge && line * rows <= all.bottom - edge
        };
        let line = (1..=64).rev().find(fits).unwrap_or(1);
        let left = (all.right - cell(line) * columns) / 2;
        let top = (all.bottom - line * rows) / 2;
        let font = self.font_of(fonts::MONO, line, false);
        let (_, rose) = art_colors(self.theme);
        let (ink_layer, rose_layer) = CAT.layers(step);
        for (layer, color) in [(ink_layer, self.theme.text), (rose_layer, rose)] {
            for (row, text) in (0..).zip(layer.lines()) {
                let at = (left, top + row * line);
                self.canvas.letters(text, at, cell(line), font.0, color);
            }
        }
    }
}
