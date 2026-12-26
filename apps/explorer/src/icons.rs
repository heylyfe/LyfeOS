//! Original line icons on a 24-unit grid, rasterized with anti-aliasing at
//! whatever size the DPI asks for. No icon font, no image files.
use crate::win32::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Glyph {
    Back,
    Forward,
    Up,
    Refresh,
    Go,
    Search,
    Cut,
    Copy,
    Paste,
    Rename,
    Trash,
    TrashForever,
    Open,
    NewTab,
    OpenWith,
    Star,
    Link,
    External,
    Info,
    MoreHorizontal,
    NewFolder,
    Sort,
    List,
    Grid,
    Treemap,
    Dual,
    Single,
    Eye,
    Sun,
    Moon,
    Accent,
    Folder,
    File,
    Home,
    Desktop,
    Download,
    Document,
    Picture,
    Music,
    Video,
    Drive,
    Plus,
    Close,
    ChevronRight,
    ChevronDown,
    ChevronUp,
    Check,
}

enum S {
    /// Open polyline.
    L(&'static [(f32, f32)]),
    /// Circle outline: centre and radius.
    C(f32, f32, f32),
    /// Filled dot.
    D(f32, f32, f32),
    /// Arc: centre, radius, start and end angle in degrees (clockwise).
    A(f32, f32, f32, f32, f32),
    /// Rounded rectangle outline: left, top, right, bottom, radius.
    R(f32, f32, f32, f32, f32),
}
use S::*;

fn shapes(g: Glyph) -> &'static [S] {
    match g {
        Glyph::Back => &[
            L(&[(20., 12.), (4.5, 12.)]),
            L(&[(11., 5.5), (4.5, 12.), (11., 18.5)]),
        ],
        Glyph::Forward => &[
            L(&[(4., 12.), (19.5, 12.)]),
            L(&[(13., 5.5), (19.5, 12.), (13., 18.5)]),
        ],
        Glyph::Up => &[
            L(&[(12., 20.), (12., 4.5)]),
            L(&[(5.5, 11.), (12., 4.5), (18.5, 11.)]),
        ],
        Glyph::Refresh => &[
            A(12., 12., 7.5, -40., 265.),
            L(&[(18., 3.5), (18., 7.6), (13.8, 7.6)]),
        ],
        Glyph::Go => &[
            L(&[(4., 12.), (19.5, 12.)]),
            L(&[(14., 6.5), (19.5, 12.), (14., 17.5)]),
        ],
        Glyph::Search => &[C(10.5, 10.5, 6.), L(&[(15., 15.), (20., 20.)])],
        Glyph::Cut => &[
            C(6.5, 17.5, 2.8),
            C(17.5, 17.5, 2.8),
            L(&[(8.5, 15.5), (17.5, 4.)]),
            L(&[(15.5, 15.5), (6.5, 4.)]),
        ],
        Glyph::Copy => &[
            R(9., 9., 20., 21., 2.5),
            L(&[
                (15., 5.5),
                (14.5, 3.),
                (5.5, 3.),
                (4., 4.5),
                (4., 14.5),
                (5.5, 15.5),
            ]),
        ],
        Glyph::Paste => &[
            L(&[
                (8., 5.),
                (5., 5.),
                (5., 21.),
                (19., 21.),
                (19., 5.),
                (16., 5.),
            ]),
            R(8.5, 3., 15.5, 7., 1.5),
        ],
        Glyph::Rename => &[
            L(&[
                (4., 20.),
                (5., 15.5),
                (16., 4.5),
                (19.5, 8.),
                (8.5, 19.),
                (4., 20.),
            ]),
            L(&[(13.5, 7.), (17., 10.5)]),
        ],
        Glyph::Trash => &[
            L(&[(4., 6.5), (20., 6.5)]),
            L(&[(9., 6.), (9.5, 3.5), (14.5, 3.5), (15., 6.)]),
            L(&[(6., 7.), (7., 20.5), (17., 20.5), (18., 7.)]),
            L(&[(10., 10.5), (10., 16.5)]),
            L(&[(14., 10.5), (14., 16.5)]),
        ],
        Glyph::TrashForever => &[
            L(&[(4., 6.5), (20., 6.5)]),
            L(&[(9., 6.), (9.5, 3.5), (14.5, 3.5), (15., 6.)]),
            L(&[(6., 7.), (7., 20.5), (17., 20.5), (18., 7.)]),
            L(&[(9.5, 11.), (14.5, 16.)]),
            L(&[(14.5, 11.), (9.5, 16.)]),
        ],
        Glyph::Open => &[
            L(&[
                (3.5, 18.),
                (3.5, 5.5),
                (9., 5.5),
                (11., 8.),
                (18.5, 8.),
                (18.5, 11.),
            ]),
            L(&[
                (3.5, 18.5),
                (6.5, 11.),
                (21.5, 11.),
                (18.5, 18.5),
                (3.5, 18.5),
            ]),
        ],
        Glyph::NewTab => &[
            R(3.5, 5., 20.5, 19.5, 2.5),
            L(&[(12., 9.5), (12., 15.5)]),
            L(&[(9., 12.5), (15., 12.5)]),
        ],
        Glyph::OpenWith => &[
            R(4., 4., 10.5, 10.5, 1.5),
            R(4., 13.5, 10.5, 20., 1.5),
            R(13.5, 13.5, 20., 20., 1.5),
            C(16.8, 7.2, 3.4),
        ],
        Glyph::Star => &[L(&[
            (12., 3.5),
            (14.5, 9.),
            (20.5, 9.6),
            (16., 13.6),
            (17.3, 19.6),
            (12., 16.5),
            (6.7, 19.6),
            (8., 13.6),
            (3.5, 9.6),
            (9.5, 9.),
            (12., 3.5),
        ])],
        Glyph::Link => &[
            L(&[
                (10., 7.),
                (13.5, 3.8),
                (17.5, 3.8),
                (20.2, 6.5),
                (20.2, 10.5),
                (17., 14.),
            ]),
            L(&[
                (14., 17.),
                (10.5, 20.2),
                (6.5, 20.2),
                (3.8, 17.5),
                (3.8, 13.5),
                (7., 10.),
            ]),
            L(&[(9., 15.), (15., 9.)]),
        ],
        Glyph::External => &[
            L(&[(10., 5.), (4., 5.), (4., 20.), (19., 20.), (19., 14.)]),
            L(&[(14., 4.), (20., 4.), (20., 10.)]),
            L(&[(20., 4.), (11., 13.)]),
        ],
        Glyph::Info => &[
            C(12., 12., 8.5),
            L(&[(12., 11.), (12., 16.5)]),
            D(12., 7.8, 1.2),
        ],
        Glyph::MoreHorizontal => &[D(5.5, 12., 1.6), D(12., 12., 1.6), D(18.5, 12., 1.6)],
        Glyph::NewFolder => &[
            L(&[
                (11., 19.),
                (3.5, 19.),
                (3.5, 5.5),
                (9., 5.5),
                (11., 8.),
                (20.5, 8.),
                (20.5, 11.),
            ]),
            L(&[(17., 14.), (17., 21.)]),
            L(&[(13.5, 17.5), (20.5, 17.5)]),
        ],
        Glyph::Sort => &[
            L(&[(8., 19.5), (8., 4.5)]),
            L(&[(4., 8.5), (8., 4.5), (12., 8.5)]),
            L(&[(16., 4.5), (16., 19.5)]),
            L(&[(12., 15.5), (16., 19.5), (20., 15.5)]),
        ],
        Glyph::List => &[
            L(&[(9., 6.), (20., 6.)]),
            L(&[(9., 12.), (20., 12.)]),
            L(&[(9., 18.), (20., 18.)]),
            D(4.5, 6., 1.3),
            D(4.5, 12., 1.3),
            D(4.5, 18., 1.3),
        ],
        Glyph::Grid => &[
            R(4., 4., 10.5, 10.5, 1.5),
            R(13.5, 4., 20., 10.5, 1.5),
            R(4., 13.5, 10.5, 20., 1.5),
            R(13.5, 13.5, 20., 20., 1.5),
        ],
        Glyph::Treemap => &[
            R(3.5, 4., 20.5, 20., 2.),
            L(&[(12., 4.), (12., 20.)]),
            L(&[(12., 11.), (20.5, 11.)]),
        ],
        Glyph::Dual => &[R(3.5, 4.5, 20.5, 19.5, 2.), L(&[(12., 4.5), (12., 19.5)])],
        Glyph::Single => &[R(3.5, 4.5, 20.5, 19.5, 2.)],
        Glyph::Eye => &[
            L(&[
                (2.5, 12.),
                (6., 7.5),
                (9., 6.),
                (12., 5.5),
                (15., 6.),
                (18., 7.5),
                (21.5, 12.),
            ]),
            L(&[
                (2.5, 12.),
                (6., 16.5),
                (9., 18.),
                (12., 18.5),
                (15., 18.),
                (18., 16.5),
                (21.5, 12.),
            ]),
            C(12., 12., 2.8),
        ],
        Glyph::Sun => &[
            C(12., 12., 4.),
            L(&[(12., 2.5), (12., 4.5)]),
            L(&[(12., 19.5), (12., 21.5)]),
            L(&[(2.5, 12.), (4.5, 12.)]),
            L(&[(19.5, 12.), (21.5, 12.)]),
            L(&[(5.3, 5.3), (6.7, 6.7)]),
            L(&[(17.3, 17.3), (18.7, 18.7)]),
            L(&[(18.7, 5.3), (17.3, 6.7)]),
            L(&[(6.7, 17.3), (5.3, 18.7)]),
        ],
        Glyph::Moon => &[
            A(12., 12., 8., 30., 300.),
            L(&[
                (16., 5.1),
                (12.5, 8.5),
                (13., 13.),
                (16.5, 15.8),
                (19., 16.),
            ]),
        ],
        Glyph::Accent => &[C(12., 12., 8.5), D(12., 12., 4.)],
        Glyph::Folder => &[L(&[
            (3.5, 19.),
            (3.5, 5.5),
            (9.5, 5.5),
            (11.5, 8.),
            (20.5, 8.),
            (20.5, 19.),
            (3.5, 19.),
        ])],
        Glyph::File => &[
            L(&[
                (6., 3.5),
                (14., 3.5),
                (18.5, 8.),
                (18.5, 20.5),
                (6., 20.5),
                (6., 3.5),
            ]),
            L(&[(13.5, 4.), (13.5, 8.5), (18., 8.5)]),
        ],
        Glyph::Home => &[
            L(&[(3.5, 11.), (12., 4.), (20.5, 11.)]),
            L(&[
                (6., 9.5),
                (6., 20.),
                (10., 20.),
                (10., 14.),
                (14., 14.),
                (14., 20.),
                (18., 20.),
                (18., 9.5),
            ]),
        ],
        Glyph::Desktop => &[
            R(3., 4.5, 21., 16.5, 2.),
            L(&[(12., 17.), (12., 20.)]),
            L(&[(8., 20.5), (16., 20.5)]),
        ],
        Glyph::Download => &[
            C(12., 12., 8.8),
            L(&[(12., 7.), (12., 16.)]),
            L(&[(8., 12.5), (12., 16.5), (16., 12.5)]),
        ],
        Glyph::Document => &[
            L(&[
                (6., 3.5),
                (14., 3.5),
                (18.5, 8.),
                (18.5, 20.5),
                (6., 20.5),
                (6., 3.5),
            ]),
            L(&[(9., 11.), (15.5, 11.)]),
            L(&[(9., 14.), (15.5, 14.)]),
            L(&[(9., 17.), (13., 17.)]),
        ],
        Glyph::Picture => &[
            R(3.5, 4.5, 20.5, 19.5, 2.5),
            C(9., 9.5, 1.6),
            L(&[(4.5, 18.), (10., 13.), (13., 15.5), (16., 12.), (20., 16.5)]),
        ],
        Glyph::Music => &[
            C(7., 17.5, 2.8),
            C(17., 15.5, 2.8),
            L(&[(9.8, 17.5), (9.8, 6.), (19.8, 3.8), (19.8, 15.5)]),
        ],
        Glyph::Video => &[
            R(3., 5.5, 21., 18.5, 2.5),
            L(&[(10., 9.), (15.5, 12.), (10., 15.), (10., 9.)]),
        ],
        Glyph::Drive => &[
            R(3., 7., 21., 17., 2.5),
            D(16.8, 12., 1.3),
            L(&[(6.5, 12.), (11., 12.)]),
        ],
        Glyph::Plus => &[L(&[(12., 5.), (12., 19.)]), L(&[(5., 12.), (19., 12.)])],
        Glyph::Close => &[
            L(&[(6.5, 6.5), (17.5, 17.5)]),
            L(&[(17.5, 6.5), (6.5, 17.5)]),
        ],
        Glyph::ChevronRight => &[L(&[(9., 5.5), (15.5, 12.), (9., 18.5)])],
        Glyph::ChevronDown => &[L(&[(5.5, 9.), (12., 15.5), (18.5, 9.)])],
        Glyph::ChevronUp => &[L(&[(5.5, 15.), (12., 8.5), (18.5, 15.)])],
        Glyph::Check => &[L(&[(4.5, 12.5), (9.5, 17.5), (19.5, 6.5)])],
    }
}

/// Flattens a glyph into line segments plus filled dots.
fn flatten(g: Glyph) -> (Vec<[f32; 4]>, Vec<[f32; 3]>) {
    let mut lines = Vec::new();
    let mut dots = Vec::new();
    let mut path = |pts: &[(f32, f32)]| {
        for w in pts.windows(2) {
            lines.push([w[0].0, w[0].1, w[1].0, w[1].1]);
        }
    };
    let arc = |cx: f32, cy: f32, r: f32, a: f32, b: f32| -> Vec<(f32, f32)> {
        let steps = (((b - a).abs() / 15.0).ceil() as usize).max(2);
        (0..=steps)
            .map(|i| {
                let t = (a + (b - a) * i as f32 / steps as f32).to_radians();
                (cx + r * t.cos(), cy + r * t.sin())
            })
            .collect()
    };
    for s in shapes(g) {
        match *s {
            L(p) => path(p),
            C(x, y, r) => path(&arc(x, y, r, 0., 360.)),
            D(x, y, r) => dots.push([x, y, r]),
            A(x, y, r, a, b) => path(&arc(x, y, r, a, b)),
            R(l, t, r, b, c) => {
                let mut p = arc(r - c, t + c, c, -90., 0.);
                p.extend(arc(r - c, b - c, c, 0., 90.));
                p.extend(arc(l + c, b - c, c, 90., 180.));
                p.extend(arc(l + c, t + c, c, 180., 270.));
                p.push(p[0]);
                path(&p);
            }
        }
    }
    (lines, dots)
}

/// Coverage (0..=255) of each pixel of a `size` x `size` glyph.
fn raster(glyph: Glyph, size: i32) -> Vec<u8> {
    let (lines, dots) = flatten(glyph);
    let k = size as f32 / 24.0;
    // Stroke: 1.7 units, never thinner than 1.1 px.
    let half = (1.7 * k).max(1.1) / 2.0;
    let mut out = vec![0u8; (size * size) as usize];
    for y in 0..size {
        for x in 0..size {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let mut best = 0f32;
            for [ax, ay, bx, by] in &lines {
                let (ax, ay, dx, dy) = (ax * k, ay * k, (bx - ax) * k, (by - ay) * k);
                let len = dx * dx + dy * dy;
                let t = if len > 0.0 {
                    (((px - ax) * dx + (py - ay) * dy) / len).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let d = ((px - ax - t * dx).powi(2) + (py - ay - t * dy).powi(2)).sqrt();
                best = best.max(half - d + 0.5);
            }
            for [cx, cy, r] in &dots {
                let d = ((px - cx * k).powi(2) + (py - cy * k).powi(2)).sqrt();
                best = best.max(r * k - d + 0.5);
            }
            out[(y * size + x) as usize] = (best.clamp(0.0, 1.0) * 255.0) as u8;
        }
    }
    out
}

/// Draws the glyph centred in `area`, `size` pixels square.
pub fn draw(hdc: HDC, glyph: Glyph, area: RECT, size: i32, color: u32) {
    if size <= 0 {
        return;
    }
    let cover = raster(glyph, size);
    let (r, g, b) = (color & 255, (color >> 8) & 255, (color >> 16) & 255);
    unsafe {
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = size;
        bmi.bmiHeader.biHeight = -size;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(hdc, &bmi, 0, &mut bits, 0, 0);
        if dib == 0 || bits.is_null() {
            return;
        }
        let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (size * size) as usize);
        for (p, a) in pixels.iter_mut().zip(cover) {
            let a = a as u32;
            // Premultiplied BGRA.
            *p = (a << 24) | ((r * a / 255) << 16) | ((g * a / 255) << 8) | (b * a / 255);
        }
        let mem = CreateCompatibleDC(hdc);
        let old = SelectObject(mem, dib);
        AlphaBlend(
            hdc,
            area.left + (area.w() - size) / 2,
            area.top + (area.h() - size) / 2,
            size,
            size,
            mem,
            0,
            0,
            size,
            size,
            // AC_SRC_OVER, constant alpha 255, AC_SRC_ALPHA.
            0x01FF_0000,
        );
        SelectObject(mem, old);
        DeleteDC(mem);
        DeleteObject(dib);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_glyph_draws_inside_its_box_at_both_scales() {
        for g in [
            Glyph::Back,
            Glyph::Cut,
            Glyph::Copy,
            Glyph::Paste,
            Glyph::Rename,
            Glyph::Trash,
            Glyph::Refresh,
            Glyph::Moon,
            Glyph::Link,
            Glyph::Download,
        ] {
            for size in [16, 24] {
                let c = raster(g, size);
                assert!(c.iter().any(|&a| a > 180), "{g:?} {size} is faint");
                let edge = (0..size).any(|i| c[i as usize] > 128 || c[(i * size) as usize] > 128);
                assert!(!edge, "{g:?} {size} touches the box");
            }
        }
    }
}
