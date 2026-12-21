//! The Bloom startup: a 3D rose drawn in ASCII. A dot grows into a bud,
//! the bud opens and turns, the petals blow away to the right while a
//! golden seed drifts after them, then "Welcome to LyfeOS" fades in and
//! slides up to become the top of the page. Original geometry and code.
//!
//! Everything is computed from the clock, so any frame can be drawn on its
//! own (tests, skip, reduced motion). 24 fps, one write per frame.

use std::f32::consts::PI;

/// Smallest canvas (a default 120x30 console fits it); larger consoles get
/// a larger, finer rose, up to `MAX`.
pub const MIN: (usize, usize) = (72, 28);
const MAX: (usize, usize) = (240, 64);
pub const FPS: u32 = 24;

/// Timeline, in seconds.
const DOT: f32 = 0.7; // a single point of light
const BUD: f32 = 2.6; // ...grows into a closed bud
const OPEN: f32 = 4.8; // ...opens
const HOLD: f32 = 6.4; // ...turns, fully open
const GONE: f32 = 8.3; // ...blown away to the right
const DARK: f32 = 8.6; // black
const TITLE: f32 = 9.2; // title faded in, centred
const STAY: f32 = 9.6; // title rests
pub const END: f32 = 10.1; // title has slid up to the top row

/// The title, as the page's first lines.
pub const TITLE_LINES: [&str; 2] = ["Welcome to LyfeOS", "Bienvenue"];

const PETALS: usize = 30;
const RAMP: &[u8] = b":=+*o%#&@";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cell {
    pub ch: char,
    pub rgb: [u8; 3],
}

const EMPTY: Cell = Cell {
    ch: ' ',
    rgb: [0, 0, 0],
};

/// A `w` x `h` grid of cells, row by row.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub w: usize,
    pub h: usize,
    pub cells: Vec<Cell>,
}

impl Frame {
    pub fn new(w: usize, h: usize) -> Frame {
        Frame {
            w,
            h,
            cells: vec![EMPTY; w * h],
        }
    }

    /// The canvas for a console of `cols` x `rows`, keeping two rows free.
    pub fn fit(cols: usize, rows: usize) -> Frame {
        let w = cols.saturating_sub(1).clamp(MIN.0, MAX.0);
        let h = rows.saturating_sub(2).clamp(MIN.1, MAX.1);
        Frame::new(w, h)
    }

    fn title_row(&self) -> usize {
        self.h / 2 - 1
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Small deterministic noise in 0..1.
fn hash(i: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65535.0
}

/// Dark wine in the folds, rose in the body, near-white pink at the edges.
fn rose_colour(l: f32) -> [u8; 3] {
    const STOPS: [(f32, [f32; 3]); 4] = [
        (0.0, [46.0, 6.0, 22.0]),
        (0.35, [150.0, 40.0, 88.0]),
        (0.7, [226.0, 110.0, 160.0]),
        (1.0, [255.0, 222.0, 236.0]),
    ];
    let l = l.clamp(0.0, 1.0);
    let i = STOPS.iter().rposition(|s| s.0 <= l).unwrap_or(0).min(2);
    let (a, b) = (STOPS[i], STOPS[i + 1]);
    let t = (l - a.0) / (b.0 - a.0);
    [0, 1, 2].map(|c| lerp(a.1[c], b.1[c], t) as u8)
}

fn scale(rgb: [u8; 3], k: f32) -> [u8; 3] {
    rgb.map(|c| (c as f32 * k.clamp(0.0, 1.0)) as u8)
}

type V3 = [f32; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm(a: V3) -> V3 {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-6);
    [a[0] / l, a[1] / l, a[2] / l]
}

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// One petal as a grid of points (y up). `layer` 0 is the innermost petal,
/// 1 the outermost; `open` 0 is a closed bud, 1 a full bloom.
fn petal(k: usize, open: f32, nu: usize, nv: usize) -> (Vec<V3>, usize, usize) {
    let layer = k as f32 / (PETALS - 1) as f32;
    let theta = k as f32 * 2.399_963; // golden angle
                                      // Outer petals open first, the heart stays cupped.
    let o = smooth(0.0, 1.0, open * 1.5 - (1.0 - layer) * 0.5);
    let r0 = 0.05 + 0.15 * layer;
    let len = 0.5 + 0.45 * layer;
    let width = 1.6 + 1.4 * layer;
    let lean = 0.05 + o * (0.05 + 0.3 * layer);
    // Outer tips roll outwards as they open; the heart's tips stay tucked in.
    let curl = o * 0.9 * layer * layer - (1.0 - layer) * 0.5 * (1.0 - 0.6 * o);
    let base = -0.1 * layer;
    let cup = o * 1.0 * layer;

    // The petal's spine: lean grows towards the tip, which curls outwards.
    let mut spine = Vec::with_capacity(nv);
    let (mut r, mut y) = (r0, base);
    for j in 0..nv {
        let v = j as f32 / (nv - 1) as f32;
        spine.push((r, y));
        // Outer petals leave the base almost flat, cup upwards, then curl.
        let a = cup * (1.0 - v).powf(1.5) + lean * v.powf(0.8) + curl * smooth(0.55, 1.0, v);
        r += a.sin() * len / (nv - 1) as f32;
        y += 1.4 * a.cos() * len / (nv - 1) as f32; // a little taller than wide
    }

    let mut pts = Vec::with_capacity(nu * nv);
    for (j, &(r, y)) in spine.iter().enumerate() {
        let v = j as f32 / (nv - 1) as f32;
        let shape = (PI * (0.12 + 0.8 * v)).sin().powf(0.7);
        for i in 0..nu {
            let u = i as f32 / (nu - 1) as f32 - 0.5;
            let a = theta + u * width * shape;
            // Edges roll back a little on open petals.
            let rr = r + o * layer * 0.12 * (u * 2.0).powi(2) * v;
            pts.push([rr * a.cos(), y - 0.04 * (u * 2.0).powi(2) * v, rr * a.sin()]);
        }
    }
    (pts, nu, nv)
}

/// The rose at `size` (0..1) and `open` (0..1), turned by `yaw`.
fn rose(mut frame: Frame, size: f32, open: f32, yaw: f32) -> Frame {
    let (w, h) = (frame.w, frame.h);
    let mut depth = vec![f32::MAX; w * h];
    let mut lum = vec![0.0f32; w * h];
    let (cy, sy) = (yaw.cos(), yaw.sin());
    let pitch: f32 = 0.4; // seen from a little above
    let (cp, sp) = (pitch.cos(), pitch.sin());
    let light = norm([-0.5, 0.8, -0.6]);
    let view = |p: V3| -> V3 {
        let (x, z) = (p[0] * cy - p[2] * sy, p[0] * sy + p[2] * cy);
        let (y, z) = (p[1] * cp + z * sp, z * cp - p[1] * sp);
        [x, y, z]
    };
    let sy_ = 0.42 * h as f32 * size;
    let sx = 2.0 * sy_;
    let (ox, oy) = (w as f32 / 2.0, h as f32 / 2.0 + 0.5);
    // Enough points that no cell between them is missed.
    let nu = ((w as f32 * 1.3 * size) as usize).max(8);
    let nv = ((h as f32 * 1.3 * size) as usize).max(6);

    if size < 0.12 {
        // Too small to have petals: a dot.
        let b = smooth(0.0, 0.12, size);
        frame.cells[(h / 2) * w + w / 2] = Cell {
            ch: if size < 0.05 { '.' } else { 'o' },
            rgb: rose_colour(0.6 + 0.4 * b),
        };
        return frame;
    }

    for k in 0..PETALS {
        let (pts, nu, nv) = petal(k, open, nu, nv);
        for j in 0..nv {
            for i in 0..nu {
                let p = view(pts[j * nu + i]);
                let x = (ox + p[0] * sx).round();
                let y = (oy - (p[1] - 0.5) * sy_).round();
                if x < 0.0 || y < 0.0 || x >= w as f32 || y >= h as f32 {
                    continue;
                }
                let at = y as usize * w + x as usize;
                if p[2] >= depth[at] {
                    continue;
                }
                depth[at] = p[2];
                let du = sub(
                    pts[j * nu + (i + 1).min(nu - 1)],
                    pts[j * nu + i.saturating_sub(1)],
                );
                let dv = sub(
                    pts[(j + 1).min(nv - 1) * nu + i],
                    pts[j.saturating_sub(1) * nu + i],
                );
                let mut n = view(norm(cross(du, dv)));
                if n[2] > 0.0 {
                    n = n.map(|c| -c); // two-sided: face the viewer
                }
                let v = j as f32 / (nv - 1) as f32;
                let u = (i as f32 / (nu - 1) as f32 - 0.5).abs() * 2.0;
                let diffuse = dot(n, view(light)).max(0.0);
                let rim = 0.12 * smooth(0.8, 1.0, v.max(u));
                // Petal lips catch the light, their bases sink into shadow:
                // that is what makes rings of petals read at this size.
                lum[at] = (0.3 + 0.6 * v.powf(1.4)) * (0.4 + 0.6 * diffuse) + rim;
            }
        }
    }
    // Where a nearer petal overlaps a farther one, shade the far side so
    // each petal reads on its own; open air around the flower lights edges.
    for y in 0..h {
        for x in 0..w {
            let at = y * w + x;
            if depth[at] == f32::MAX {
                continue;
            }
            let mut l = lum[at];
            for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                    continue;
                }
                let d = depth[ny as usize * w + nx as usize];
                if d < depth[at] - 0.08 * size.max(0.3) {
                    l *= 0.25;
                    break;
                }
            }
            // The darkest folds stay black: gaps between petals.
            if l < 0.09 {
                continue;
            }
            let c = ((l * RAMP.len() as f32) as usize).min(RAMP.len() - 1);
            frame.cells[at] = Cell {
                ch: RAMP[c] as char,
                rgb: rose_colour(l.powf(1.3)),
            };
        }
    }
    frame
}

/// The golden seed left where the heart was.
fn seed(frame: &mut Frame, cx: f32, cy: f32, glow: f32) {
    let radius = 1.6 * frame.h as f32 / MIN.1 as f32;
    for y in 0..frame.h {
        for x in 0..frame.w {
            let (dx, dy) = ((x as f32 - cx) / 2.0, y as f32 - cy);
            let d = (dx * dx + dy * dy).sqrt();
            if d > radius {
                continue;
            }
            let l = (1.0 - d / radius) * glow;
            if l <= 0.05 {
                continue;
            }
            frame.cells[y * frame.w + x] = Cell {
                ch: if l > 0.6 {
                    '@'
                } else if l > 0.3 {
                    '%'
                } else {
                    '*'
                },
                rgb: scale([255, 176, 58], 0.4 + 0.6 * l),
            };
        }
    }
}

/// Petals leave right to left on a wind from the left, rising a little,
/// fading and thinning as they go.
fn blow(from: &Frame, t: f32) -> Frame {
    let (w, h) = (from.w, from.h);
    let mut frame = Frame::new(w, h);
    let k = w as f32 / MIN.0 as f32; // speeds in canvas widths
    for (n, cell) in from.cells.iter().enumerate() {
        if cell.ch == ' ' {
            continue;
        }
        let (x0, y0) = ((n % w) as f32, (n / w) as f32);
        let delay = 0.75 * (1.0 - x0 / w as f32) + 0.25 * hash(n as u32);
        let a = t - delay;
        if a <= 0.0 {
            frame.cells[n] = *cell;
            continue;
        }
        let life = 1.0 - a / 0.9;
        if life <= 0.0 {
            continue;
        }
        let speed = 18.0 + 22.0 * hash(n as u32 ^ 0xA5A5);
        let x = x0 + k * (speed * a + 14.0 * a * a);
        let y = y0 + k * (hash(n as u32 ^ 0x5A5A) - 0.62) * 9.0 * a;
        let (x, y) = (x.round(), y.round());
        if x < 0.0 || y < 0.0 || x >= w as f32 || y >= h as f32 {
            continue;
        }
        let at = y as usize * w + x as usize;
        frame.cells[at] = Cell {
            ch: if life > 0.6 {
                cell.ch
            } else if life > 0.3 {
                ':'
            } else {
                '.'
            },
            rgb: scale(cell.rgb, life),
        };
    }
    frame
}

fn write_text(frame: &mut Frame, row: usize, text: &str, rgb: [u8; 3]) {
    let start = frame.w.saturating_sub(text.chars().count()) / 2;
    for (i, ch) in text.chars().enumerate() {
        if let Some(c) = frame.cells.get_mut(row * frame.w + start + i) {
            *c = Cell { ch, rgb };
        }
    }
}

const TITLE_RGB: [u8; 3] = [255, 222, 236];
const SUB_RGB: [u8; 3] = [196, 120, 156];

/// Where the title's first row is at `t`: centred, then sliding to row 0.
fn title_row(frame: &Frame, t: f32) -> usize {
    let k = smooth(STAY, END, t);
    (frame.title_row() as f32 * (1.0 - k)).round() as usize
}

/// The picture at `t` seconds, on a blank canvas the size of `canvas`.
pub fn at(canvas: &Frame, t: f32) -> Frame {
    let blank = Frame::new(canvas.w, canvas.h);
    let yaw = 0.9 + 0.32 * t.min(HOLD);
    if t < GONE {
        let size = if t < DOT {
            lerp(0.02, 0.11, smooth(0.0, DOT, t))
        } else if t < BUD {
            lerp(0.12, 0.55, smooth(DOT, BUD, t))
        } else {
            lerp(0.55, 1.0, smooth(BUD, OPEN, t))
        };
        let open = lerp(0.0, 0.12, smooth(DOT, BUD, t)) + 0.88 * smooth(BUD, OPEN, t);
        let open_rose = rose(blank, size, open, yaw);
        if t < HOLD {
            return open_rose;
        }
        let a = t - HOLD;
        let mut frame = blow(&open_rose, a);
        // The seed shows as the petals clear, then drifts after them.
        let glow = smooth(0.3, 0.8, a) * (1.0 - smooth(1.3, GONE - HOLD, a));
        let k = frame.h as f32 / MIN.1 as f32;
        let (cx, cy) = (frame.w as f32 / 2.0, frame.h as f32 / 2.0);
        seed(
            &mut frame,
            cx + k * 6.0 * a * a,
            cy + k * (1.0 + 0.8 * a),
            glow,
        );
        return frame;
    }
    let mut frame = blank;
    let fade = smooth(DARK, TITLE, t);
    let row = title_row(&frame, t);
    write_text(&mut frame, row, TITLE_LINES[0], scale(TITLE_RGB, fade));
    write_text(&mut frame, row + 1, TITLE_LINES[1], scale(SUB_RGB, fade));
    frame
}

/// The rose fully open, for reduced motion and plain consoles.
pub fn still(canvas: &Frame) -> Frame {
    rose(Frame::new(canvas.w, canvas.h), 1.0, 1.0, 0.9 + 0.32 * HOLD)
}

/// A frame as text, trailing blanks trimmed. `ansi` adds 24-bit colour and
/// clears each line before drawing it.
pub fn render(frame: &Frame, ansi: bool) -> String {
    let mut out = String::with_capacity(frame.cells.len() * 4);
    for row in frame.cells.chunks(frame.w) {
        let end = row.iter().rposition(|c| c.ch != ' ').map_or(0, |i| i + 1);
        if ansi {
            out.push_str("\x1b[2K");
        }
        let mut last = None;
        for c in &row[..end] {
            if ansi && c.ch != ' ' && last != Some(c.rgb) {
                let [r, g, b] = c.rgb;
                out.push_str(&format!("\x1b[38;2;{r};{g};{b}m"));
                last = Some(c.rgb);
            }
            out.push(c.ch);
        }
        if ansi && last.is_some() {
            out.push_str("\x1b[0m");
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ink(f: &Frame) -> usize {
        f.cells.iter().filter(|c| c.ch != ' ').count()
    }

    #[test]
    fn dot_bud_bloom_blow_away_title() {
        let c = Frame::fit(120, 30);
        assert_eq!((c.w, c.h), (119, 28));
        assert_eq!(ink(&at(&c, 0.2)), 1, "starts as a dot");
        let (bud, open) = (ink(&at(&c, BUD)), ink(&at(&c, HOLD - 0.1)));
        assert!(bud > 20 && open > bud * 3, "{bud} {open}");
        // The open rose fills a good part of the screen.
        assert!(open > c.h * c.h / 3, "{open}");
        // Blowing away: less rose, most of it on the right.
        let mid = at(&c, HOLD + 0.8);
        let right = mid
            .cells
            .chunks(c.w)
            .flat_map(|r| &r[c.w / 2..])
            .filter(|c| c.ch != ' ')
            .count();
        assert!(ink(&mid) < open && right * 2 > ink(&mid));
        // Then nothing, then the title, which ends on the top row.
        assert!(at(&c, DARK).cells.iter().all(|c| c.rgb == [0; 3]));
        let row = |t| {
            render(&at(&c, t), false)
                .lines()
                .position(|l| l.contains("LyfeOS"))
        };
        assert_eq!(row(TITLE), Some(c.h / 2 - 1));
        assert_eq!(row(END), Some(0));
    }

    #[test]
    fn canvas_follows_the_console() {
        let big = Frame::fit(240, 70);
        assert_eq!((big.w, big.h), (239, 64));
        let tiny = Frame::fit(40, 10);
        assert_eq!((tiny.w, tiny.h), MIN);
        // A bigger console gets more detail, same picture.
        assert!(ink(&still(&big)) > 3 * ink(&still(&tiny)));
    }

    #[test]
    fn plain_render_is_ascii_without_escapes() {
        let c = Frame::fit(0, 0);
        let text = render(&still(&c), false);
        assert!(text.is_ascii() && !text.contains('\x1b'));
        assert_eq!(text.lines().count(), c.h);
        assert!(text.lines().all(|l| l.len() <= c.w));
        assert!(render(&still(&c), true).contains("\x1b[38;2;"));
    }

    #[test]
    fn a_frame_is_cheap() {
        // 24 fps leaves ~41 ms a frame, even on the largest canvas.
        let c = Frame::fit(1000, 1000);
        let t = std::time::Instant::now();
        for i in 0..24 {
            let _ = render(&at(&c, HOLD + i as f32 / 24.0), true);
        }
        let per = t.elapsed() / 24;
        let limit = if cfg!(debug_assertions) { 400 } else { 41 };
        assert!(per.as_millis() < limit, "{per:?}");
    }

    /// `LYFEOS_BLOOM_DUMP=dir [LYFEOS_BLOOM_SIZE=COLSxROWS] cargo test --
    /// --ignored dump` writes every frame as `char r g b` rows, for previews.
    #[test]
    #[ignore]
    fn dump() {
        let dir = std::path::PathBuf::from(std::env::var("LYFEOS_BLOOM_DUMP").unwrap());
        let size = std::env::var("LYFEOS_BLOOM_SIZE").unwrap_or("120x30".into());
        let (cols, rows) = size.split_once('x').unwrap();
        let c = Frame::fit(cols.parse().unwrap(), rows.parse().unwrap());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("size"), format!("{} {}", c.w, c.h)).unwrap();
        let n = (END * FPS as f32).ceil() as usize + FPS as usize;
        for i in 0..=n {
            let f = at(&c, i as f32 / FPS as f32);
            let s: String = f
                .cells
                .iter()
                .map(|c| format!("{} {} {} {}\n", c.ch as u32, c.rgb[0], c.rgb[1], c.rgb[2]))
                .collect();
            std::fs::write(dir.join(format!("{i:04}.txt")), s).unwrap();
        }
    }
}
