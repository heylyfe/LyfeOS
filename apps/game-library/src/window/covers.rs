//! The pictures: read from the launchers' files beside the window, or drawn
//! here for a game that has none.

use super::WM_PICTURE;
use backgrounds_core::{photo, wallpaper::Com32};
use design_tokens::ui::win32::canvas::{palette, Canvas};
use design_tokens::ui::win32::smooth::mix;
use design_tokens::ui::win32::{self};
use design_tokens::ui::UiTheme;
use design_tokens::Rgb;
use game_library_core::system::{self, Pictures};
use game_library_core::{find, library, Cover, Game};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::DeleteObject;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Size {
    /// On the wall.
    Small,
    /// On the game's own page.
    Large,
    /// Behind the last game, at the top.
    Wide,
}

pub struct Picture {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
}

/// A picture to make. `round` goes up when all of them must be made again.
#[derive(Clone)]
pub struct Order {
    pub round: usize,
    pub size: Size,
    pub width: i32,
    pub height: i32,
    pub game: Game,
    /// The user's own cover.
    pub own: Option<String>,
}

pub struct Made {
    pub round: usize,
    pub size: Size,
    pub key: String,
    /// The files it was looked for in.
    pub cover: Cover,
    pub wide: Option<String>,
    pub picture: Picture,
}

/// Starts the threads that make pictures: one for the files on this PC, and
/// a few that wait for the shops.
pub fn start(window: HWND) -> Sender<Order> {
    let (orders, list) = channel::<Order>();
    let (slow, slow_list) = channel::<Order>();
    let window = window as isize;
    std::thread::spawn(move || from_this_pc(window, &list, &slow));
    let slow_list = Arc::new(Mutex::new(slow_list));
    let epic = Arc::new(OnceLock::new());
    for _ in 0..4 {
        let (list, epic) = (slow_list.clone(), epic.clone());
        std::thread::spawn(move || from_shops(window, &list, &epic));
    }
    orders
}

impl Order {
    /// Whether this picture could still be better.
    fn lacks(&self) -> bool {
        match self.size {
            Size::Wide => self.game.wide.is_none(),
            _ => self.own.is_none() && !matches!(self.game.cover, Cover::Tall(_)),
        }
    }

    /// The launcher's own files stay where there are any.
    fn add(&mut self, pictures: Pictures) {
        let game = &mut self.game;
        game.wide = game.wide.take().or(pictures.wide);
        if let Some(tall) = pictures.tall {
            if !matches!(game.cover, Cover::Tall(_)) {
                game.cover = Cover::Tall(tall);
            }
        } else if let (Cover::None, Some(square)) = (&game.cover, pictures.square) {
            game.cover = Cover::Square(square);
        }
    }
}

fn from_this_pc(window: isize, orders: &Receiver<Order>, slow: &Sender<Order>) {
    // Photos cannot be read without it, but covers can still be drawn.
    let _com = Com32::start();
    for mut order in orders {
        let mut look = false;
        if order.lacks() {
            match system::kept_pictures(&order.game.key) {
                Some(kept) => order.add(kept),
                None => look = true,
            }
        }
        // An empty place until the shops answer, and no drawing that changes.
        let has_file = order.own.is_some() || order.game.cover != Cover::None;
        if (!look || has_file) && !hand_over(window, &order, make(&order)) {
            return;
        }
        if look {
            let _ = slow.send(order);
        }
    }
}

fn from_shops(window: isize, orders: &Mutex<Receiver<Order>>, epic: &OnceLock<String>) {
    let _com = Com32::start();
    loop {
        // The lock is free again before the slow part.
        let order = orders.lock().map(|orders| orders.recv());
        let Ok(Ok(mut order)) = order else {
            return;
        };
        let epic = epic.get_or_init(|| find::epic_catalog().unwrap_or_default());
        order.add(system::find_pictures(&order.game, epic));
        if !hand_over(window, &order, make(&order)) {
            return;
        }
    }
}

/// `false` when the window is gone.
fn hand_over(window: isize, order: &Order, picture: Option<Picture>) -> bool {
    let Some(picture) = picture else {
        return true;
    };
    let made = Made {
        round: order.round,
        size: order.size,
        key: order.game.key.clone(),
        cover: order.game.cover.clone(),
        wide: order.game.wide.clone(),
        picture,
    };
    super::post(window, WM_PICTURE, made)
}

fn make(order: &Order) -> Option<Picture> {
    let (width, height) = (order.width, order.height);
    let read = |file: &str, width: i32, height: i32| {
        photo::read(Path::new(file), width as u32, height as u32).ok()
    };
    let whole = |pixels| Picture {
        width,
        height,
        pixels,
    };
    if order.size == Size::Wide {
        let cover = match &order.game.cover {
            Cover::Tall(file) | Cover::Square(file) => Some(file),
            Cover::None => None,
        };
        // A strip of the cover is still the game's own picture.
        let files = [order.game.wide.as_ref(), order.own.as_ref(), cover];
        let mut files = files.into_iter().flatten();
        if let Some(pixels) = files.find_map(|file| read(file, width, height)) {
            return Some(whole(pixels));
        }
        return drawn(&order.game, width, height, false);
    }
    if let Some(pixels) = order
        .own
        .as_deref()
        .and_then(|file| read(file, width, height))
    {
        return Some(whole(pixels));
    }
    match &order.game.cover {
        Cover::Tall(file) => read(file, width, height).map(whole),
        Cover::Square(file) => {
            read(file, width, width).and_then(|top| under(&order.game.name, &top, width, height))
        }
        Cover::None => None,
    }
    .or_else(|| drawn(&order.game, width, height, true))
}

/// A square picture with the game's name on the picture's own colour below it.
fn under(name: &str, top: &[u32], width: i32, height: i32) -> Option<Picture> {
    let mut canvas = Canvas::new(width, height, UiTheme::light(), 96)?;
    let color = average(top);
    canvas.fill(canvas.all, color);
    let side = RECT {
        bottom: width,
        ..canvas.all
    };
    canvas.picture(side, top, width, width);
    title(&mut canvas, name, width + width / 14, on(color));
    Some(finished(canvas))
}

fn average(pixels: &[u32]) -> Rgb {
    let mut sum = [0_u64; 3];
    let mut count = 0;
    for pixel in pixels.iter().step_by(7) {
        let [_, r, g, b] = pixel.to_be_bytes();
        for (sum, part) in sum.iter_mut().zip([r, g, b]) {
            *sum += u64::from(part);
        }
        count += 1;
    }
    let [r, g, b] = sum.map(|sum| (sum / count.max(1)) as u8);
    Rgb { r, g, b }
}

/// Ink or paper, whichever reads better on `color`.
fn on(color: Rgb) -> Rgb {
    let light = u32::from(color.r) * 3 + u32::from(color.g) * 6 + u32::from(color.b);
    palette(if light > 1270 { "ink" } else { "paper" })
}

/// Our own cover: a pattern and two colours that always stay with this game.
fn drawn(game: &Game, width: i32, height: i32, named: bool) -> Option<Picture> {
    let mut canvas = Canvas::new(width, height, UiTheme::light(), 96)?;
    let hash = library::mark_of(&game.key);
    let ink = palette("ink");
    let deep = |name: &str| mix(palette(name), ink, 0.55);
    let (back, front) = match hash / 5 % 7 {
        0 => (palette("peach"), palette("rose")),
        1 => (palette("sky"), palette("cobalt")),
        2 => (palette("sakura"), palette("rose")),
        3 => (palette("butter"), palette("cobalt")),
        4 => (palette("mint"), deep("mint")),
        5 => (palette("lilac"), deep("lilac")),
        _ => (palette("periwinkle"), palette("cobalt")),
    };
    canvas.fill(canvas.all, back);
    let area = RECT {
        bottom: if named { height * 62 / 100 } else { height },
        ..canvas.all
    };
    pattern(&mut canvas, hash % 5, area, back, front);
    if named {
        title(&mut canvas, &game.name, height * 66 / 100, ink);
    }
    Some(finished(canvas))
}

fn finished(mut canvas: Canvas) -> Picture {
    Picture {
        width: canvas.all.right,
        height: canvas.all.bottom,
        pixels: canvas.pixels().to_vec(),
    }
}

fn pattern(canvas: &mut Canvas, kind: u32, area: RECT, back: Rgb, front: Rgb) {
    let (wide, high) = (area.right as f32, area.bottom as f32);
    // One step of the pattern, the same on a tall and on a wide picture.
    let step = high / 5.0;
    match kind {
        // The sun over two mountains.
        0 => {
            let ink = palette("ink");
            canvas.dot((wide * 0.68, high * 0.42), high * 0.2, front);
            let mut mountain = |left: f32, top: (f32, f32), right: f32, color: Rgb| {
                let slope = |x: f32| {
                    if x < top.0 {
                        high - (high - top.1) * (x - left) / (top.0 - left)
                    } else {
                        high - (high - top.1) * (right - x) / (right - top.0)
                    }
                };
                canvas.shape(area, color, |x, y| (slope(x) - y) * 0.7);
            };
            mountain(wide * 0.25, (wide * 0.8, high * 0.72), wide * 1.4, front);
            mountain(-wide * 0.2, (wide * 0.33, high * 0.52), wide * 0.8, ink);
        }
        // Dots that grow towards one corner.
        1 => {
            let columns = (wide / step).ceil() as i32;
            for row in 0..5 {
                for column in 0..=columns {
                    let far = column as f32 / columns as f32 + (4 - row) as f32 / 4.0;
                    let at = ((column as f32 + 0.5) * step, (row as f32 + 0.5) * step);
                    canvas.dot(at, step * (0.06 + 0.2 * far), front);
                }
            }
        }
        // Waves, the seigaiha pattern.
        2 => {
            let radius = step * 0.95;
            for row in 0..8 {
                for column in 0..=(wide / radius / 2.0) as i32 + 1 {
                    let aside = if row % 2 == 0 { 0.0 } else { radius };
                    let at = (
                        column as f32 * 2.0 * radius + aside,
                        (row as f32 + 1.2) * radius * 0.75,
                    );
                    for (part, color) in [(1.0, front), (0.76, back), (0.5, front), (0.22, back)] {
                        canvas.dot(at, radius * part, color);
                    }
                }
            }
            let rest = RECT {
                top: area.bottom,
                ..canvas.all
            };
            canvas.fill(rest, back);
        }
        // Slanted stripes, each wider than the last.
        3 => {
            let count = (wide / step).ceil() as i32 + 3;
            for index in 0..count {
                let half = step * (0.08 + 0.26 * index as f32 / count as f32);
                let start = (index as f32 - 2.0) * step;
                canvas.shape(area, front, |x, y| {
                    let middle = start + (high - y) * 0.5;
                    ((x - middle).abs() - half) * 0.9
                });
            }
        }
        // Checks, the ichimatsu pattern.
        _ => {
            let side = (high / 4.0).ceil() as i32;
            for row in 0..4 {
                for column in 0..=(area.right / side) {
                    if (row + column) % 2 == 1 {
                        let square = RECT {
                            left: column * side,
                            top: row * side,
                            right: (column + 1) * side,
                            bottom: ((row + 1) * side).min(area.bottom),
                        };
                        canvas.fill(square, front);
                    }
                }
            }
        }
    }
}

/// The name on a cover, as large as its longest word allows.
fn title(canvas: &mut Canvas, name: &str, top: i32, color: Rgb) {
    let (width, height) = (canvas.all.right, canvas.all.bottom);
    let side = width * 9 / 100;
    let room = width - 2 * side;
    let mut size = width * 14 / 100;
    let font = loop {
        let font = win32::create_font(96, size, true);
        let widest = name
            .split_whitespace()
            .map(|word| canvas.text_width(word, font));
        if size <= width * 7 / 100 || widest.max().unwrap_or(0) <= room {
            break font;
        }
        unsafe { DeleteObject(font) };
        size -= 1;
    };
    let area = RECT {
        left: side,
        top,
        right: width - side,
        bottom: height - side / 2,
    };
    canvas.lines(name, area, font, color);
    unsafe { DeleteObject(font) };
}
