//! Renderer seam and a dependency-free software painter.
//!
//! No UI framework is picked yet, so the pill is drawn here into a
//! premultiplied BGRA buffer (what `UpdateLayeredWindow` wants). A future
//! framework implements [`PillRenderer`] itself and can ignore [`paint`].

use design_tokens::{Rgb, TokenSet};

use crate::{PillFrame, PillState, Shape};

/// Anything that can put a frame on screen.
pub trait PillRenderer {
    type Error;
    fn show(&mut self, frame: &PillFrame) -> Result<(), Self::Error>;
    fn hide(&mut self) -> Result<(), Self::Error>;
}

/// Gap between the top of the work area and the pill, in DIPs.
pub const TOP_MARGIN: f32 = 8.0;
const SIDE: f32 = 8.0;

/// Premultiplied BGRA, top-down rows, `width * 4` bytes per row.
#[derive(Clone, Debug)]
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Canvas size in physical pixels for a DPI scale (1.0 = 96 DPI).
pub fn canvas_size(scale: f32) -> (u32, u32) {
    let w = ((Shape::MAX.width + 2.0 * SIDE) * scale).ceil() as u32;
    let h = ((Shape::MAX.height + TOP_MARGIN + SIDE) * scale).ceil() as u32;
    (w, h)
}

/// Solid colours from design-tokens: ink surface, rose mark, paper glyphs.
#[derive(Clone, Copy, Debug)]
pub struct Colors {
    pub surface: Rgb,
    pub border: Rgb,
    pub glyph: Rgb,
    pub mark: Rgb,
    pub done: Rgb,
    pub error: Rgb,
}

impl Colors {
    pub fn from_tokens() -> Colors {
        let t = TokenSet::embedded();
        let c = |r: Result<Rgb, _>| r.expect("design token present");
        Colors {
            surface: c(t.palette_color("ink")),
            border: c(t.theme_color("dark", "border")),
            glyph: c(t.palette_color("paper")),
            mark: c(t.palette_color("rose")),
            done: c(t.syntax_color("dark", "success")),
            error: c(t.syntax_color("dark", "error")),
        }
    }
}

/// Draw one frame at `scale`. Everything outside the pill stays transparent.
pub fn paint(frame: &PillFrame, scale: f32, colors: &Colors) -> Canvas {
    let (width, height) = canvas_size(scale);
    let mut c = Canvas {
        width,
        height,
        pixels: vec![0; (width * height * 4) as usize],
    };
    let s = frame.shape;
    let alpha = s.opacity.clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return c;
    }
    let cx = width as f32 / 2.0;
    let cy = (TOP_MARGIN + s.height / 2.0) * scale;
    let (hw, hh) = (s.width * scale / 2.0, s.height * scale / 2.0);

    // Outline: 1 DIP border, then the solid surface inside it.
    c.fill(colors.border, alpha, |x, y| {
        rounded_box(x - cx, y - cy, hw, hh)
    });
    let b = scale;
    c.fill(colors.surface, alpha, |x, y| {
        rounded_box(x - cx, y - cy, hw - b, hh - b)
    });

    let a = alpha * frame.content_opacity.clamp(0.0, 1.0);
    if a <= 0.0 || (frame.state == PillState::Hidden && !frame.full_access) {
        return c;
    }
    let left = cx - hw;
    let right = cx + hw;
    let u = |dip: f32| dip * scale;

    // Mark: a small rose dot, JARVIS's presence. Error tints it.
    if frame.state != PillState::Hidden {
        let mark = if frame.state == PillState::Error {
            colors.error
        } else {
            colors.mark
        };
        let (mx, r) = (left + u(20.0), u(5.0));
        c.fill(mark, a, |x, y| circle(x - mx, y - cy, r));
    }

    // Content area right of the mark.
    let (x0, x1) = (left + u(36.0), right - u(16.0));
    let mid = (x0 + x1) / 2.0;
    match frame.state {
        PillState::Listening => {
            // Five bars shaped like a soft hill; height follows the mic level.
            let profile = [0.55, 0.8, 1.0, 0.8, 0.55];
            for (i, p) in profile.iter().enumerate() {
                let bx = mid + u((i as f32 - 2.0) * 10.0);
                let half = u(3.0 + frame.level.clamp(0.0, 1.0) * p * 9.0);
                let w = u(2.0);
                c.fill(colors.glyph, a, |x, y| {
                    capsule(x, y, bx, cy - half + w, bx, cy + half - w, w)
                });
            }
        }
        PillState::Thinking => {
            for i in 0..3u8 {
                let dx = mid + u((i as f32 - 1.0) * 14.0);
                let lit = if i < frame.dots { 1.0 } else { 0.3 };
                c.fill(colors.glyph, a * lit, |x, y| circle(x - dx, y - cy, u(3.5)));
            }
        }
        PillState::Acting => {
            for i in 0..3 {
                let line_y = cy + u((i as f32 - 1.0) * 7.0);
                let half = if i == 1 { 12.0 } else { 8.0 };
                c.fill(colors.mark, a, |x, y| {
                    capsule(x, y, mid - u(half), line_y, mid + u(half), line_y, u(1.8))
                });
            }
        }
        PillState::Speaking => {
            let w = u(2.0);
            c.fill(colors.glyph, a * 0.3, |x, y| {
                capsule(x, y, x0 + w, cy, x1 - w, cy, w)
            });
            if let Some(p) = frame.progress {
                let end = x0 + w + (x1 - x0 - 2.0 * w) * p.clamp(0.0, 1.0);
                c.fill(colors.mark, a, |x, y| capsule(x, y, x0 + w, cy, end, cy, w));
            }
        }
        PillState::Done => {
            let w = u(1.4);
            let (p0, p1, p2) = (
                (mid - u(6.0), cy),
                (mid - u(2.0), cy + u(4.0)),
                (mid + u(6.0), cy - u(5.0)),
            );
            c.fill(colors.done, a, |x, y| {
                capsule(x, y, p0.0, p0.1, p1.0, p1.1, w)
                    .min(capsule(x, y, p1.0, p1.1, p2.0, p2.1, w))
            });
        }
        PillState::Error => {
            let w = u(1.5);
            c.fill(colors.error, a, |x, y| {
                capsule(x, y, mid, cy - u(7.0), mid, cy + u(2.0), w).min(circle(
                    x - mid,
                    y - cy - u(7.0),
                    u(1.7),
                ))
            });
        }
        PillState::Hidden => {}
    }
    if frame.full_access {
        let (mx, my, radius) = if frame.state == PillState::Hidden {
            (cx, cy, u(9.0))
        } else {
            (right - u(8.0), cy - u(11.0), u(5.0))
        };
        c.fill(colors.error, a, |x, y| circle(x - mx, y - my, radius));
        let width = if frame.state == PillState::Hidden {
            u(1.8)
        } else {
            u(1.2)
        };
        c.fill(colors.glyph, a, |x, y| {
            capsule(x, y, mx, my - radius * 0.55, mx, my + radius * 0.1, width).min(circle(
                x - mx,
                y - (my + radius * 0.55),
                width * 0.85,
            ))
        });
    }
    c
}

impl Canvas {
    /// Source-over a solid colour with signed-distance coverage (anti-aliased).
    fn fill(&mut self, color: Rgb, alpha: f32, sdf: impl Fn(f32, f32) -> f32) {
        for y in 0..self.height {
            for x in 0..self.width {
                let d = sdf(x as f32 + 0.5, y as f32 + 0.5);
                let cov = (0.5 - d).clamp(0.0, 1.0) * alpha;
                if cov <= 0.0 {
                    continue;
                }
                let i = ((y * self.width + x) * 4) as usize;
                let px = &mut self.pixels[i..i + 4];
                let keep = 1.0 - cov;
                for (k, ch) in [color.b, color.g, color.r, 255].into_iter().enumerate() {
                    px[k] = (ch as f32 * cov + px[k] as f32 * keep).round() as u8;
                }
            }
        }
    }
}

/// Stadium (fully rounded box) with half extents `hw`, `hh`.
fn rounded_box(px: f32, py: f32, hw: f32, hh: f32) -> f32 {
    let r = hw.min(hh).max(0.0);
    let qx = px.abs() - (hw - r);
    let qy = py.abs() - (hh - r);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - r
}

fn circle(px: f32, py: f32, r: f32) -> f32 {
    (px * px + py * py).sqrt() - r
}

/// Line from (ax, ay) to (bx, by) with round caps, half-thickness `r`.
fn capsule(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32, r: f32) -> f32 {
    let (pax, pay, bax, bay) = (px - ax, py - ay, bx - ax, by - ay);
    let len2 = bax * bax + bay * bay;
    let h = if len2 == 0.0 {
        0.0
    } else {
        ((pax * bax + pay * bay) / len2).clamp(0.0, 1.0)
    };
    let (dx, dy) = (pax - bax * h, pay - bay * h);
    (dx * dx + dy * dy).sqrt() - r
}
