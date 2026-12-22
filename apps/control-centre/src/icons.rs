//! Original line icons on a 24 by 24 grid. Each is the distance from a point
//! to its lines (negative inside), which gives smooth edges at any size.

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Microphone,
    DoNotDisturb,
    NightLight,
    WiFi,
    Bluetooth,
    Screenshot,
    Speaker,
    Arrow,
}

type Point = (f32, f32);

const PEN: f32 = 0.9;

fn dot(at: Point, center: Point, radius: f32) -> f32 {
    (at.0 - center.0).hypot(at.1 - center.1) - radius
}

fn line(at: Point, from: Point, to: Point, radius: f32) -> f32 {
    let (x, y) = (to.0 - from.0, to.1 - from.1);
    let along = ((at.0 - from.0) * x + (at.1 - from.1) * y) / (x * x + y * y);
    let along = along.clamp(0.0, 1.0);
    dot(at, (from.0 + x * along, from.1 + y * along), radius)
}

/// Lines from point to point.
fn path(at: Point, points: &[Point]) -> f32 {
    points
        .windows(2)
        .map(|pair| line(at, pair[0], pair[1], PEN))
        .fold(f32::MAX, f32::min)
}

/// Part of a circle, `half` radians to each side of the direction `toward`.
fn arc(at: Point, center: Point, radius: f32, toward: Point, half: f32) -> f32 {
    let (x, y) = (at.0 - center.0, at.1 - center.1);
    let angle = toward.1.atan2(toward.0);
    let mut off = y.atan2(x) - angle;
    off -= (off / std::f32::consts::TAU).round() * std::f32::consts::TAU;
    let nearest = angle + off.clamp(-half, half);
    let end = (
        center.0 + radius * nearest.cos(),
        center.1 + radius * nearest.sin(),
    );
    dot(at, end, PEN)
}

pub fn distance(icon: Icon, crossed: bool, x: f32, y: f32) -> f32 {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};
    let at = (x, y);
    let (up, down, right) = ((0.0, -1.0), (0.0, 1.0), (1.0, 0.0));
    let shape = match icon {
        Icon::Microphone => line(at, (12.0, 6.0), (12.0, 11.0), 3.2)
            .min(arc(at, (12.0, 11.0), 6.3, down, FRAC_PI_2))
            .min(path(at, &[(12.0, 17.3), (12.0, 20.8)]))
            .min(path(at, &[(8.8, 20.8), (15.2, 20.8)])),
        Icon::DoNotDisturb => {
            (dot(at, (12.0, 12.0), 8.5).abs() - PEN).min(path(at, &[(8.2, 12.0), (15.8, 12.0)]))
        }
        Icon::NightLight => dot(at, (11.5, 12.5), 8.5).max(-dot(at, (15.8, 8.6), 7.2)),
        Icon::WiFi => [5.0, 9.5, 14.0]
            .into_iter()
            .map(|radius| arc(at, (12.0, 18.5), radius, up, FRAC_PI_4))
            .fold(dot(at, (12.0, 18.5), 1.6), f32::min),
        Icon::Bluetooth => path(
            at,
            &[
                (7.2, 7.8),
                (16.6, 16.4),
                (12.0, 20.8),
                (12.0, 3.2),
                (16.6, 7.6),
                (7.2, 16.2),
            ],
        ),
        Icon::Screenshot => [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)]
            .into_iter()
            .map(|(x, y)| {
                let corner = |a: f32, b: f32| (12.0 + a * x, 12.0 + b * y);
                path(at, &[corner(8.0, 4.0), corner(8.0, 8.0), corner(4.0, 8.0)])
            })
            .fold(dot(at, (12.0, 12.0), 3.0), f32::min),
        Icon::Arrow => path(at, &[(7.0, 17.0), (17.0, 7.0)])
            .min(path(at, &[(9.0, 7.0), (17.0, 7.0), (17.0, 15.0)])),
        Icon::Speaker => {
            let box_part = line(at, (5.0, 10.8), (5.0, 13.2), 1.6);
            // A cone: between two slanted edges, from x = 5 to x = 11.
            let slant = 0.8 * (y - 12.0).abs() - 0.6 * (x - 5.0) - 2.2;
            let cone = slant.max(5.0 - x).max(x - 11.0);
            [3.2, 7.0]
                .into_iter()
                .map(|radius| arc(at, (12.0, 12.0), radius, right, 0.85))
                .fold(box_part.min(cone), f32::min)
        }
    };
    if !crossed {
        return shape;
    }
    // A clear gap beside the stroke keeps it readable.
    let stroke = |radius| line(at, (4.0, 4.0), (20.0, 20.0), radius);
    shape.max(-stroke(2.4)).min(stroke(PEN))
}
